//! AutoSplit: without arguments (or started by LiveSplit) the window, otherwise commands that
//! split from a capture device without a window, check split image folders, compare images,
//! replay recorded frames through the split state machine, and benchmark comparisons.

// On Windows, a GUI program, so opening the window shows no console. Commands attach to the
// console of the terminal they were started from.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use autosplit::gui::{self, Options};
use autosplit::replay_frames::{ReplayFrames, frame_paths};
use autosplit::{device, hotkeys, platform, profile, run};
use autosplit_core::commands::{Moment, Output, TimerLink, outputs_for};
use autosplit_core::compare::{CompareScratch, ComparisonMethod};
use autosplit_core::image::BgraImage;
use autosplit_core::profile::{Region, UserProfile};
use autosplit_core::runner::{Captured, Effect, Runner, RunnerSettings, Showing};
use autosplit_core::split_folder::{FolderLoad, SplitSet, load_profile_folder, load_profile_folder_to_start};
use autosplit_core::split_image::{ImageType, SplitContent, SplitDefaults, SplitImage};
use autosplit_core::text::{Compared, decimal, decimal_or_dash, hex_color};
use clap::{Parser, Subcommand};

/// Ticks at one timestamp after which `replay` gives up: the run is splitting in a loop.
const MAX_TICKS_WITHOUT_TIME_PASSING: u32 = 10_000;

/// AutoSplit: splits from a capture card, webcam or OBS Virtual Camera. Without a command, opens
/// the window.
#[derive(Parser)]
#[command(
    version = autosplit::VERSION,
    about,
    args_conflicts_with_subcommands = true,
    after_help = "Start with `autosplit devices`, then `autosplit check <profile.toml>`, then `autosplit run \
                  <profile.toml>`. MANUAL.md's Command line section explains each command: \
                  https://github.com/TorjeAmundsen/AutoSplit-rs/blob/main/MANUAL.md#command-line"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<CliCommand>,
    /// Only for LiveSplit's AutoSplit Integration component, which starts autosplit with it. Not
    /// for starting by hand.
    #[arg(long)]
    auto_controlled: bool,
    /// Sent by LiveSplit along with --auto-controlled: starts with the window minimized.
    #[arg(long, requires = "auto_controlled", hide = true)]
    minimized: bool,
}

#[derive(Subcommand)]
enum CliCommand {
    /// Split from the profile's capture device. Press Ctrl+C to stop.
    Run {
        /// The settings profile (.toml) saved with AutoSplit.
        profile: PathBuf,
        /// Use this split image folder instead of the profile's.
        #[arg(long)]
        split_dir: Option<PathBuf>,
    },
    /// List capture devices with their numbers. Use the name with `grab --device` or as
    /// capture_device_name in a profile.
    Devices,
    /// Save a frame from a capture device as PNG, to check what it sends.
    Grab {
        /// The device's name or number, as `autosplit devices` lists them.
        #[arg(long)]
        device: String,
        /// PNG file to write.
        output: PathBuf,
        /// Save only this profile's capture region, which is what gets compared.
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Frames to skip first, while the device settles.
        #[arg(long, default_value_t = 30)]
        skip: u64,
    },
    /// Validate a profile's split image folder and show how each image is read.
    Check {
        /// The settings profile (.toml) saved with AutoSplit.
        profile: PathBuf,
        /// Use this split image folder instead of the profile's.
        #[arg(long)]
        split_dir: Option<PathBuf>,
    },
    /// Compare a split image with a captured frame (PNG) using every comparison method. With a
    /// folder of frames, print each frame's similarities as CSV.
    Compare {
        /// Split image (PNG).
        split_image: PathBuf,
        /// Captured frame (PNG), for example from `grab --profile`, or a folder of PNG frames,
        /// played in file name order.
        capture: PathBuf,
        /// Take the default threshold, method and fade color tolerance from this profile.
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Frame rate a folder of frames was recorded at, for the CSV's seconds column.
        #[arg(long, default_value_t = 60.0, value_parser = parse_fps)]
        fps: f64,
    },
    /// Run the split state machine over recorded frames and print what would be sent.
    Replay {
        /// The settings profile (.toml) saved with AutoSplit.
        profile: PathBuf,
        /// A video file, which needs ffmpeg and ffprobe on PATH, or a folder of PNG frames, played
        /// in file name order.
        frames: PathBuf,
        /// Frame rate a folder of PNG frames was recorded at [default: 60]. A video uses its own
        /// frame rate
        #[arg(long, value_parser = parse_fps)]
        fps: Option<f64>,
        /// Use this split image folder instead of the profile's.
        #[arg(long)]
        split_dir: Option<PathBuf>,
        /// Crop each frame to X,Y,WIDTH,HEIGHT. Without it, a video's frames are cropped to the
        /// profile's capture region, like a live capture, and PNG frames are used whole.
        #[arg(long, value_parser = parse_region)]
        region: Option<Region>,
        /// Start this many seconds into the recording. Printed times, frame numbers and
        /// screenshot names still count from the recording's start.
        #[arg(long, default_value_t = 0.0, value_parser = parse_seconds)]
        from: f64,
        /// Print what LiveSplit would receive instead of hotkey presses.
        #[arg(long)]
        auto_controlled: bool,
        /// Save the frames the profile's Screenshot on settings would take a screenshot of in
        /// its screenshots folder, named by time, frame and what happened.
        #[arg(long)]
        screenshots: bool,
    },
    /// Time comparisons, including resizing the capture, for each method.
    Bench {
        /// Split images to benchmark. Defaults to a 320x240 opaque image and a masked one, and a
        /// fade image of each.
        split_images: Vec<PathBuf>,
        /// Capture size to resize from.
        #[arg(long, default_value = "1920x1080")]
        capture: String,
        /// Comparisons per method and image.
        #[arg(long, default_value_t = 2000, value_parser = clap::value_parser!(u32).range(1..))]
        iterations: u32,
    },
}

/// `X,Y,WIDTH,HEIGHT`, like `0,0,1920,1080`.
fn parse_region(text: &str) -> Result<Region, String> {
    let numbers: Option<Vec<i64>> = text.split(',').map(|part| part.trim().parse().ok()).collect();
    match numbers.as_deref() {
        Some(&[x, y, width, height]) if width > 0 && height > 0 => Ok(Region { x, y, width, height }),
        _ => Err("must be X,Y,WIDTH,HEIGHT with a width and height above 0, like 0,0,1920,1080".into()),
    }
}

fn parse_seconds(text: &str) -> Result<f64, String> {
    match text.parse::<f64>() {
        Ok(seconds) if seconds.is_finite() && seconds >= 0.0 => Ok(seconds),
        _ => Err("must be a number of seconds, 0 or more".into()),
    }
}

fn parse_fps(text: &str) -> Result<f64, String> {
    match text.parse::<f64>() {
        Ok(fps) if fps.is_finite() && fps > 0.0 => Ok(fps),
        _ => Err("must be a number above 0".into()),
    }
}

/// An error that was already printed, so it's not printed again.
#[derive(Debug)]
struct Reported;

impl std::fmt::Display for Reported {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("already reported")
    }
}

impl std::error::Error for Reported {}

fn main() -> ExitCode {
    // Commands write to the terminal they were started from
    let auto_controlled = std::env::args_os().any(|argument| argument == "--auto-controlled");
    // Opening the window from a terminal attaches none on Windows, where it would keep the
    // terminal's console. Elsewhere, checking has no side effects, so errors go to the terminal.
    let terminal = (std::env::args_os().len() > 1 || !cfg!(windows)) && !auto_controlled && platform::attach_console();
    match run_command() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) if error.downcast_ref::<Reported>().is_some() => ExitCode::FAILURE,
        Err(error) => {
            // Windows GUI programs have no stderr without a terminal. Elsewhere it may still be
            // read, and the dialog needs a display (and zenity on Linux) to show.
            if terminal || !cfg!(windows) {
                eprintln!("error: {error:#}");
            }
            if !terminal {
                // Started from a file manager, a shortcut or LiveSplit, with nowhere to print
                platform::show_error(&format!("{error:#}"));
            }
            ExitCode::FAILURE
        }
    }
}

fn run_command() -> Result<()> {
    let cli = Cli::parse();
    if cli.auto_controlled {
        return match gui::run(Options { auto_controlled: true, minimized: cli.minimized }) {
            // Without a window, LiveSplit can still be served
            Err(gui::Error::NoWindow(error)) => run::auto_controlled(Some(error)),
            result => result.map_err(gui::Error::into_inner),
        };
    }
    let Some(command) = cli.command else {
        return gui::run(Options { auto_controlled: false, minimized: false }).map_err(gui::Error::into_inner);
    };
    match command {
        CliCommand::Run { profile, split_dir } => run::run(&profile, split_dir),
        CliCommand::Devices => device::print_devices(),
        CliCommand::Grab { device, output, profile, skip } => {
            let profile = profile.map(|path| load_profile(&path, None)).transpose()?;
            device::grab(&device, &output, skip, profile.as_ref())
        }
        CliCommand::Check { profile, split_dir } => check(&profile, split_dir),
        CliCommand::Compare { split_image, capture, profile, fps } if capture.is_dir() => {
            compare_frames(&split_image, &capture, fps, profile.as_deref())
        }
        CliCommand::Compare { split_image, capture, profile, .. } => {
            compare(&split_image, &capture, profile.as_deref())
        }
        CliCommand::Replay { profile, frames, fps, split_dir, region, from, auto_controlled, screenshots } => {
            replay(&profile, &frames, fps, split_dir, region, from, auto_controlled, screenshots)
        }
        CliCommand::Bench { split_images, capture, iterations } => bench(&split_images, &capture, iterations),
    }
}

fn load_profile(path: &Path, split_dir: Option<PathBuf>) -> Result<UserProfile> {
    let (profile, warnings) = profile::load(path, split_dir.as_deref())?;
    for warning in warnings {
        eprintln!("warning: {warning}");
    }
    Ok(profile)
}

/// Prints the folder's errors and warnings, each once, like AutoSplit's message boxes, then
/// fails if the folder can't be used. Returns how many warnings there were.
fn folder_result(load: FolderLoad) -> Result<(SplitSet, usize)> {
    let errors: Vec<String> = load.load_errors.iter().map(ToString::to_string).collect();
    for error in &errors {
        eprintln!("error: {error}");
    }
    let ignored = load.ignored_files_message();
    for warning in load.warnings.iter().map(ToString::to_string).chain(ignored.clone()) {
        eprintln!("warning: {warning}");
    }
    match load.result {
        Ok(set) => Ok((set, load.warnings.len() + usize::from(ignored.is_some()))),
        Err(error) => {
            let error = error.to_string();
            if !errors.contains(&error) {
                eprintln!("error: {error}");
            }
            Err(Reported.into())
        }
    }
}

/// The defaults of the profile at `path`, or of a new profile without one.
fn profile_defaults(path: Option<&Path>) -> Result<SplitDefaults> {
    Ok(match path {
        Some(path) => load_profile(path, None)?.split_defaults(),
        None => UserProfile::default().split_defaults(),
    })
}

fn load_split_image(path: &Path) -> Result<SplitImage> {
    if !path.exists() {
        bail!("{} doesn't exist", path.display());
    }
    let image = SplitImage::load(path);
    if let Some(error) = image.load_error() {
        bail!("{error}");
    }
    Ok(image)
}

fn count(number: usize, what: &str) -> String {
    format!("{number} {what}{}", if number == 1 { "" } else { "s" })
}

fn check(profile_path: &Path, split_dir: Option<PathBuf>) -> Result<()> {
    let profile = load_profile(profile_path, split_dir)?;
    let link = TimerLink::from(profile.timer_connection);
    let hotkey_problems = hotkeys::hotkey_problems(&profile, link);
    for problem in &hotkey_problems {
        eprintln!("warning: {problem}");
    }
    let (set, warnings) = folder_result(load_profile_folder(&profile, link.needs_hotkeys()))?;
    let defaults = profile.split_defaults();
    println!(
        "{:<44} {:<6} {:>9} {:>8} {:>8} {:>5} {:<10} {:<6} content",
        "file", "type", "threshold", "pause", "delay", "loops", "method", "flags"
    );
    let images = set.start.iter().chain(&set.reset).chain(&set.splits);
    for image in images {
        let image_type = match image.image_type {
            ImageType::Start => "start",
            ImageType::Reset => "reset",
            ImageType::Split => "split",
        };
        let letters: String = [
            (image.is_dummy(), 'd'),
            (image.is_below(), 'b'),
            (image.is_pause(), 'p'),
            (image.is_fade(), 'f'),
            (image.is_exclusion(), 'x'),
        ]
        .iter()
        .filter_map(|(set, flag)| set.then_some(*flag))
        .collect();
        let flags = if letters.is_empty() { String::new() } else { format!("{{{letters}}}") };
        let (method, fade) = match image.fade_color() {
            Some(color) => ("fade", format!("fade to {} in {}ms, ", hex_color(color), image.fade_time_ms())),
            None => (image.comparison_method(&defaults).map_or("never", ComparisonMethod::name), String::new()),
        };
        let content = fade
            + &match &image.content {
                SplitContent::Image { pixels, mask: None, .. } => format!("{}x{}", pixels.width(), pixels.height()),
                SplitContent::Image { pixels, mask: Some(_), .. } => {
                    format!("{}x{} masked", pixels.width(), pixels.height())
                }
                SplitContent::Invalid(_) => "invalid".into(),
            };
        println!(
            "{:<44} {:<6} {:>9} {:>7}s {:>6}ms {:>5} {:<10} {:<6} {content}",
            image.display_name(),
            image_type,
            decimal(image.similarity_threshold(&defaults)),
            image.pause_time_secs(&defaults),
            image.delay_time_ms(&defaults),
            image.loops,
            method,
            flags,
        );
    }
    let warnings = warnings + hotkey_problems.len();
    let summary = if warnings == 0 {
        "Folder OK".to_owned()
    } else {
        format!("Folder OK, with {} (above)", count(warnings, "warning"))
    };
    println!(
        "\n{summary}: {}, {}, {}",
        count(set.start.len(), "start image"),
        count(set.reset.len(), "reset image"),
        count(set.splits.len(), "split image")
    );
    Ok(())
}

fn compare(split_image: &Path, capture_path: &Path, profile: Option<&Path>) -> Result<()> {
    let image = load_split_image(split_image)?;
    if !capture_path.exists() {
        bail!("{} doesn't exist", capture_path.display());
    }
    let capture = BgraImage::open_png(capture_path)
        .map_err(|error| anyhow::anyhow!("{} isn't a PNG image ({error})", capture_path.display()))?;
    let defaults = profile_defaults(profile)?;
    let method = image.comparison_method(&defaults).filter(|_| !image.is_fade());
    let threshold = image.similarity_threshold(&defaults);
    let default_note = if profile.is_none() && !image.filename.contains('(') {
        ", the default; use --profile for your profile's"
    } else {
        ""
    };
    let mut scratch = CompareScratch::default();
    if let Some(color) = image.fade_color() {
        let similarity = image.similarity(Some(capture.view()), &defaults, &mut scratch);
        let reached = if similarity >= threshold { "reached" } else { "not reached" };
        println!(
            "Fade to {} {}  (threshold {}{default_note}: {reached}. It only splits when a fade got it there, not a cut)",
            hex_color(color),
            decimal(similarity),
            decimal(threshold)
        );
    }
    for candidate in ComparisonMethod::ALL {
        let similarity = image.compare(Some(capture.view()), Some(candidate), &mut scratch);
        let note = if method == Some(candidate) {
            let reached = if similarity >= threshold { "reached" } else { "not reached" };
            let below = if image.is_below() {
                ". With {b} it splits once the similarity drops below the threshold again"
            } else {
                ""
            };
            format!("  (this image's method, threshold {}{default_note}: {reached}{below})", decimal(threshold))
        } else {
            String::new()
        };
        println!("{:<11} {}{note}", candidate.name(), decimal(similarity));
    }
    if method.is_none() && !image.is_fade() {
        println!("This image's comparison method is unknown, so it never matches.");
    }
    // A fade image's one color looks the same at any size
    if let SplitContent::Image { pixels, .. } = &image.content
        && !image.is_fade()
    {
        let (image_ratio, capture_ratio) = (
            pixels.width() as f64 / pixels.height().max(1) as f64,
            capture.width() as f64 / capture.height().max(1) as f64,
        );
        if (image_ratio / capture_ratio - 1.0).abs() > 0.1 {
            println!(
                "The capture is {}x{} but the split image {}x{}. If this is a whole frame, grab it with --profile so \
                 only the capture region is compared.",
                capture.width(),
                capture.height(),
                pixels.width(),
                pixels.height()
            );
        }
    }
    Ok(())
}

/// `text` as a CSV field: in quotes, with its quotes doubled, when it has a comma, quote or line
/// break.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_owned() }
}

/// Every method's similarity for each frame in a folder, as CSV, to see how it changes over time.
/// A fade image has a column for its color too, with the profile's fade color tolerance.
fn compare_frames(split_image: &Path, frames: &Path, fps: f64, profile: Option<&Path>) -> Result<()> {
    let image = load_split_image(split_image)?;
    let paths = frame_paths(frames)?;
    let defaults = profile_defaults(profile)?;
    let mut scratch = CompareScratch::default();
    let fade_column = if image.is_fade() { ",fade" } else { "" };
    println!("frame,file,seconds,l2_norm,histograms,phash,ssim,edges{fade_column}");
    for (index, path) in paths.iter().enumerate() {
        let capture = BgraImage::open_png(path).with_context(|| format!("loading {}", path.display()))?;
        let mut similarities: Vec<String> = ComparisonMethod::ALL
            .iter()
            .map(|&method| format!("{:.6}", image.compare(Some(capture.view()), Some(method), &mut scratch)))
            .collect();
        if image.is_fade() {
            similarities.push(format!("{:.6}", image.similarity(Some(capture.view()), &defaults, &mut scratch)));
        }
        let file = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        println!("{index},{},{:.3},{}", csv_field(&file), index as f64 / fps, similarities.join(","));
    }
    Ok(())
}

/// [`folder_result`] for reloading a folder that loaded before: its messages were printed then.
fn reloaded(load: FolderLoad) -> Result<SplitSet> {
    load.result.map_err(|error| {
        eprintln!("error: {error}");
        Reported.into()
    })
}

/// Plays the host: reloads the folder when asked, starts right away when there's no start
/// image (like pressing the split hotkey), and prints each command with its timestamp.
#[allow(clippy::too_many_arguments)]
fn replay(
    profile_path: &Path,
    frames_path: &Path,
    fps: Option<f64>,
    split_dir: Option<PathBuf>,
    region: Option<Region>,
    from: f64,
    auto_controlled: bool,
    screenshots: bool,
) -> Result<()> {
    let profile = load_profile(profile_path, split_dir)?;
    let mut frames = ReplayFrames::open(frames_path, fps, region, profile.capture_region, from)?;
    let fps = frames.fps;
    // Where the replay starts in the recording, which what's printed and saved counts from
    let (start_frame, start_time) = (frames.start, Duration::from_secs_f64(frames.start as f64 / fps));
    // Not the split image folder, like live screenshots without one, since these names would be
    // read as split images there
    let screenshot_folder = screenshots.then(|| PathBuf::from(&profile.screenshot_directory));
    match &screenshot_folder {
        Some(folder) if folder.as_os_str().is_empty() => {
            bail!("--screenshots needs a screenshots folder, set in Settings or as screenshot_directory in the profile")
        }
        Some(folder) if !folder.is_dir() => bail!("the screenshots folder {} doesn't exist", folder.display()),
        _ => {}
    }
    let saves_any =
        !profile.screenshot_on.is_empty() || Moment::ALL.into_iter().any(|moment| profile.screenshot_at(moment));
    if screenshots && !saves_any {
        eprintln!("The profile has every Screenshot on setting off, so --screenshots saves nothing.");
    }
    let mut saved = 0;
    // Saves the frame on screen as `0496.970s_frame029818_split.png`
    let mut save = |now: Duration, frame: Option<&(usize, BgraImage)>, what: &str| -> Result<()> {
        let (Some(folder), Some((index, image))) = (&screenshot_folder, frame) else {
            return Ok(());
        };
        let (time, index) = ((start_time + now).as_secs_f64(), start_frame + index);
        let path = folder.join(format!("{time:08.3}s_frame{index:06}_{what}.png"));
        let png = image.encode_opaque_png().with_context(|| format!("encoding {}", path.display()))?;
        std::fs::write(&path, png).with_context(|| format!("writing {}", path.display()))?;
        saved += 1;
        Ok(())
    };
    let link = if auto_controlled { TimerLink::AutoControlled } else { TimerLink::from(profile.timer_connection) };
    let hotkeys_needed = link.needs_hotkeys();
    let reload = || reloaded(load_profile_folder(&profile, hotkeys_needed));
    let reload_to_start = || reloaded(load_profile_folder_to_start(&profile, hotkeys_needed));
    let print = |now: Duration, frame: usize, text: &str| {
        let (time, frame) = ((start_time + now).as_secs_f64(), start_frame + frame);
        println!("{time:>10.3}s frame {frame:>6}  {text}");
    };

    let mut runner = Runner::new(RunnerSettings::from_profile(&profile), link.timer_synced());
    let (initial, _) = folder_result(load_profile_folder(&profile, hotkeys_needed))?;
    let has_start_image = !initial.start.is_empty();
    runner.arm(initial, Duration::ZERO);
    let mut runs = 0;
    // Whether an exclusion image ever blocked the start image
    let mut start_blocked = false;
    if !has_start_image {
        runner.start(reload_to_start()?, Duration::ZERO, Duration::ZERO);
        print(Duration::ZERO, 0, "run started");
        runs += 1;
    }

    let mut loaded: Option<(usize, BgraImage)> = None;
    let mut now = Duration::ZERO;
    let mut ticks_at_now = 0;
    let mut compared: Option<Compared> = None;
    while let Some(next) = runner.next_wakeup() {
        ticks_at_now = if next > now { 0 } else { ticks_at_now + 1 };
        if ticks_at_now > MAX_TICKS_WITHOUT_TIME_PASSING {
            bail!(
                "at {:.3}s the run keeps splitting without time passing. Is loop_splits on with no pause time?",
                now.as_secs_f64()
            );
        }
        now = now.max(next);
        let frame_index = (now.as_secs_f64() * fps) as usize;
        if loaded.as_ref().is_none_or(|(index, _)| *index != frame_index) {
            match frames.frame(frame_index)? {
                Some(frame) => loaded = Some((frame_index, frame)),
                None => break,
            }
        }
        Compared::follow(&mut compared, runner.status());
        let capture = loaded.as_ref().map(|(index, frame)| Captured { view: frame.view(), sequence: *index as u64 });
        runner.tick(now, capture);
        start_blocked |= runs == 0 && runner.status().blocked;
        for effect in runner.take_effects() {
            match effect {
                Effect::Send(command) => {
                    let outputs = outputs_for(command, &profile, link);
                    if outputs.iter().any(|output| matches!(output, Output::Screenshot)) {
                        save(now, loaded.as_ref(), command.name())?;
                    }
                    let outputs: Vec<String> = outputs
                        .into_iter()
                        .map(|output| match output {
                            Output::Screenshot => "screenshot".into(),
                            Output::PressHotkey(hotkey) => format!("press {hotkey:?}"),
                            Output::PrintLine(line) => format!("print {line:?}"),
                            Output::LiveSplitOne(message) => format!("send {message}"),
                            #[cfg(target_os = "linux")]
                            Output::Molok(offset) => format!("signal SIGRTMIN+{offset}"),
                        })
                        .collect();
                    let details = Compared::details(compared.as_ref(), command, runner.status().similarity);
                    print(now, frame_index, &format!("{:<6} {}{details}", command.name(), outputs.join(", ")));
                }
                Effect::Moment(moment) => {
                    if profile.screenshot_at(moment) {
                        save(now, loaded.as_ref(), moment.name())?;
                        print(now, frame_index, &format!("{:<6} screenshot", moment.name()));
                    }
                }
                Effect::RequestStart => {
                    runner.start(reload_to_start()?, now, now);
                    print(now, frame_index, "run started");
                    runs += 1;
                }
                Effect::Stopped => {
                    print(now, frame_index, "run ended");
                    runner.arm(reload()?, now);
                }
            }
        }
    }
    // Up to the last frame compared, so a run that stops early doesn't decode the rest
    let played = loaded.as_ref().map_or(0, |(index, _)| index + 1);
    if played == 0 && start_frame > 0 {
        bail!("--from {:.3} is past the end of the recording", start_time.as_secs_f64());
    }
    let from_text = if start_frame > 0 { format!(", from {:.3}s", start_time.as_secs_f64()) } else { String::new() };
    println!("Played {} ({:.3}s{from_text}).", count(played, "frame"), played as f64 / fps);
    if let Some(folder) = &screenshot_folder {
        println!("Saved {} in {}.", count(saved, "screenshot"), folder.display());
    }
    let status = runner.status();
    if runs == 0 && status.showing != Showing::Nothing {
        let (best, threshold) = (decimal_or_dash(status.highest), decimal_or_dash(status.threshold));
        let reached = status.highest.zip(status.threshold).is_some_and(|(best, threshold)| best >= threshold);
        let fade = runner.images().start.first().is_some_and(SplitImage::is_fade);
        if fade && reached {
            // Whether it ever faded there isn't in the status, so both are said
            let below = if status.below { ", and with {b} it then has to drop below it again" } else { "" };
            println!(
                "The start image reached its threshold (best {best} / {threshold}), but a fade image only matches a \
                 fade to its color, not a cut{below}."
            );
        } else if status.below && reached {
            println!(
                "The start image reached its threshold (best {best} / {threshold}) but, with {{b}}, never dropped \
                 below it again."
            );
        } else if start_blocked {
            println!(
                "The start image reached its threshold (best {best} / {threshold}), but an exclusion image, with \
                 {{x}}, was at its own threshold every time and blocked it."
            );
        } else {
            println!("The start image never matched (best {best} / {threshold}).");
        }
    }
    Ok(())
}

fn parse_size(text: &str) -> Result<(usize, usize)> {
    let parsed = text.split_once('x').and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    match parsed {
        Some((width, height)) if width > 0 && height > 0 => Ok((width, height)),
        _ => bail!("the size must look like 1920x1080"),
    }
}

fn bench(split_images: &[PathBuf], capture_size: &str, iterations: u32) -> Result<()> {
    let (width, height) = parse_size(capture_size)?;
    let capture = BgraImage::from_raw(width, height, (0..width * height * 4).map(|i| (i * 7 % 251) as u8).collect());

    let mut images: Vec<(String, SplitImage)> = Vec::new();
    for path in split_images {
        let image = load_split_image(path)?;
        images.push((image.display_name(), image));
    }
    if images.is_empty() {
        images.push(("opaque 320x240".into(), synthetic_split(false, false)?));
        images.push(("masked".into(), synthetic_split(true, false)?));
        images.push(("fade, opaque 320x240".into(), synthetic_split(false, true)?));
        images.push(("fade, masked".into(), synthetic_split(true, true)?));
    }

    println!("capture {width}x{height}, {iterations} iterations each");
    let mut scratch = CompareScratch::default();
    let mut time = |name: &str, row: &str, compare: &mut dyn FnMut(&mut CompareScratch) -> f64| {
        compare(&mut scratch);
        let started = Instant::now();
        for _ in 0..iterations {
            std::hint::black_box(compare(&mut scratch));
        }
        let per_compare = started.elapsed() / iterations;
        println!("{name:<32} {row:<12} {:>9.1} us", per_compare.as_secs_f64() * 1e6);
    };
    for (name, image) in &images {
        let capture = || Some(std::hint::black_box(capture.view()));
        // A run compares a fade image with its color, whatever the method
        if image.is_fade() {
            for (row, fade_ignore_noise) in [("Fade", false), ("Fade, noise", true)] {
                let defaults = SplitDefaults { fade_ignore_noise, ..UserProfile::default().split_defaults() };
                time(name, row, &mut |scratch| image.similarity(capture(), &defaults, scratch));
            }
            continue;
        }
        for method in ComparisonMethod::ALL {
            time(name, method.name(), &mut |scratch| image.compare(capture(), Some(method), scratch));
        }
    }
    Ok(())
}

/// A split image built in memory, written to a temporary PNG so it loads like a real one. A fade
/// image is one color.
fn synthetic_split(masked: bool, fade: bool) -> Result<SplitImage> {
    let (width, height) = (480, 360);
    let mut data: Vec<u8> = (0..width * height * 4).map(|i| if fade { 0 } else { (i * 13 % 241) as u8 }).collect();
    for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let visible = !masked || (i % width < 200 && i / width < 150);
        pixel[3] = if visible { 255 } else { 0 };
    }
    let image = BgraImage::from_raw(width, height, data);
    let flags = if fade { "_{f}" } else { "" };
    let path = platform::temp_folder().join(format!("autosplit-bench-{}-{masked}{flags}.png", std::process::id()));
    std::fs::write(&path, image.encode_png()?)?;
    let split = load_split_image(&path);
    std::fs::remove_file(&path).ok();
    split
}
