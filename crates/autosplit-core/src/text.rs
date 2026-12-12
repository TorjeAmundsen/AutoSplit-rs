//! How numbers and the run's status are shown in the UI.

use std::time::Duration;

use crate::commands::Command;
use crate::fade::MAX_NOISE;
use crate::filename::FilenameWarning;
use crate::runner::{ImageRef, ResetReading, Showing, StartStatus, Status};
use crate::split_folder::MAX_GROUP_SIZE;
use crate::split_image::{ImageType, SplitImage};
use crate::tester::{Phase, Tester, Trigger, TriggerKind};

/// Truncates to 3 decimals, so a similarity just under a threshold never shows as reaching it.
///
/// AutoSplit truncates to 2 decimals with `int(value * 100) / 100`, which float rounding
/// sometimes pushes one step too low (0.29 shows as 0.28). Truncating the shortest decimal form
/// of the value avoids that.
pub fn decimal(value: f64) -> String {
    let text = format!("{value}");
    if !value.is_finite() {
        return text;
    }
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let fraction: String = fraction.chars().chain(std::iter::repeat('0')).take(3).collect();
    let negative_zero = integer == "-0" && fraction == "000";
    format!("{}.{fraction}", if negative_zero { "0" } else { integer })
}

/// Pause and delay countdowns, with one decimal.
pub fn seconds_remaining_text(seconds: f64) -> String {
    let shown = format!("{seconds:.1}");
    let plural = if shown == "1.0" { "" } else { "s" };
    format!("{shown} second{plural} remaining")
}

/// `#rrggbb`, from RGB.
pub fn hex_color([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The noise the Live Tester's fade image left out of the last frame, one text per channel (red,
/// green, blue), like `1.52`. A channel at [`MAX_NOISE`] shows as `2+`, since it had more, like a
/// scene's detail before the fade ends. Without a frame `receiving`, one `-`, and where it's
/// turned off when the profile keeps noise in. Nothing for other images.
pub fn tester_noise(tester: &Tester, receiving: bool) -> Vec<String> {
    if !tester.image().is_fade() {
        return Vec::new();
    }
    if !tester.defaults().fade_ignore_noise {
        return vec!["off in Settings".into()];
    }
    let Some(noise) = tester.noise().filter(|_| receiving) else { return vec!["-".into()] };
    noise.map(|noise| if noise >= MAX_NOISE { format!("{MAX_NOISE}+") } else { format!("{noise:.2}") }).to_vec()
}

/// [`decimal`], or `-` for no value.
pub fn decimal_or_dash(value: Option<f64>) -> String {
    value.map_or("-".into(), decimal)
}

/// The one-line status of a run. Numbers come before the filename, so cutting the line short
/// only loses part of the name. `idle` is shown when there's no image to show. Without a
/// capture, the similarity shows as `-` instead of the 0 that comparing nothing gives.
pub fn status_line(status: &Status, now: Duration, idle: &str, capture: bool) -> String {
    let left = |until: Duration| format!("{:.1}s", until.saturating_sub(now).as_secs_f64());
    let value = decimal_or_dash;
    let current = if capture { status.similarity } else { None };
    let similarity = format!("{} / {} (best {})", value(current), value(status.threshold), value(status.highest));
    let mut line = match status.showing {
        Showing::Nothing => return idle.to_owned(),
        Showing::StartDelay { until } => format!("starting in {}", left(until)),
        Showing::Pause { until } => format!("comparing again in {}", left(until)),
        Showing::SplitDelay { until } => format!("splitting in {}", left(until)),
        Showing::Image(ImageRef::Start) => format!("waiting for start  {similarity}"),
        Showing::Image(ImageRef::Split(_)) => {
            let position = status.split_position.map_or(String::new(), |(at, count)| format!("split {at}/{count}  "));
            let loops = match status.loop_position {
                Some((current, total)) if total > 1 => format!("  loop {current}/{total}"),
                _ => String::new(),
            };
            format!("{position}{similarity}{loops}")
        }
    };
    if let (true, Some(ResetReading::Similarity(similarity))) = (capture, status.reset_similarity) {
        line += &format!("  reset {} / {}", decimal(similarity), value(status.reset_threshold));
    }
    if let (Showing::Image(_), Some(filename)) = (status.showing, &status.current_filename) {
        line += &format!("  {filename}");
    }
    line
}

/// A similarity viewer row of one image: its live, highest and threshold, and whether it's an
/// exclusion image, which the row's name says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimilarityTexts {
    pub values: [String; 3],
    pub exclusion: bool,
}

/// The texts of AutoSplit's main window for a run's status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowTexts {
    /// The current image's file name, `-` when none is shown. A split with several images
    /// says how many instead.
    pub current_file: String,
    /// Shown instead of the current image: a countdown, or `idle`.
    pub current_message: String,
    /// The similarity viewer: live, highest and threshold, for the current image then the
    /// reset image.
    pub table: [String; 6],
    /// The similarity viewer's current image rows when split images are grouped: live,
    /// highest and threshold of each image in the group. The first row is the start image
    /// while it's shown.
    pub group_rows: [SimilarityTexts; MAX_GROUP_SIZE],
    pub image_loop: String,
    pub start_status: String,
}

/// AutoSplit's main window texts. `idle` is shown when there's no image to show. Without a
/// capture, the live similarities show as `-` instead of the 0 that comparing nothing gives.
/// Without `pause_timer` (the profile's `display_pause_timer`), pauses and split delays don't
/// show the seconds left, like AutoSplit.
pub fn window_texts(status: &Status, now: Duration, idle: &str, capture: bool, pause_timer: bool) -> WindowTexts {
    let left = |until: Duration| seconds_remaining_text(until.saturating_sub(now).as_secs_f64());
    let with_timer = |message: &str, until: Duration| {
        if pause_timer { format!("{message} {}", left(until)) } else { message.to_owned() }
    };
    let current_message = match status.showing {
        Showing::StartDelay { until } => format!("Delayed Before Starting:\n {}", left(until)),
        Showing::Pause { until } => with_timer("None (Paused).", until),
        Showing::SplitDelay { until } => with_timer("Delayed Split:", until),
        Showing::Image(_) => String::new(),
        Showing::Nothing => idle.to_owned(),
    };
    let live = |similarity: Option<f64>| decimal_or_dash(if capture { similarity } else { None });
    let current = [live(status.similarity), decimal_or_dash(status.highest), decimal_or_dash(status.threshold)];
    let group_rows = std::array::from_fn(|slot| match status.group.get(slot) {
        Some(reading) => SimilarityTexts {
            values: [live(reading.similarity), decimal_or_dash(reading.highest), decimal(reading.threshold)],
            exclusion: reading.exclusion,
        },
        None if slot == 0 && status.group.is_empty() => SimilarityTexts { values: current.clone(), exclusion: false },
        None => SimilarityTexts { values: ["-".into(), "-".into(), "-".into()], exclusion: false },
    });
    let [current_live, current_highest, current_threshold] = current;
    let reset = |live: String| [live, decimal_or_dash(status.reset_highest), decimal_or_dash(status.reset_threshold)];
    let [reset_live, reset_highest, reset_threshold] = match status.reset_similarity {
        // Like AutoSplit: dashes until the run starts, N/A during a run without a reset image
        None => ["-".into(), "-".into(), "-".into()],
        Some(ResetReading::NotApplicable) => ["N/A".into(), "N/A".into(), "N/A".into()],
        Some(ResetReading::Disabled) => reset("disabled".into()),
        Some(ResetReading::Paused) => reset("paused".into()),
        Some(ResetReading::Similarity(similarity)) => reset(if capture { decimal(similarity) } else { "-".into() }),
    };
    WindowTexts {
        current_file: match &status.current_filename {
            Some(_) if status.group.len() > 1 => format!("Comparing against {} images", status.group.len()),
            Some(filename) => filename.clone(),
            None => "-".into(),
        },
        current_message,
        table: [current_live, current_highest, current_threshold, reset_live, reset_highest, reset_threshold],
        group_rows,
        image_loop: status.loop_position.map_or("N/A".into(), |(at, of)| format!("{at}/{of}")),
        start_status: match status.start_status {
            StartStatus::NotFound => "not found",
            StartStatus::Ready => "ready",
            StartStatus::DelayingStart => "delaying start...",
            StartStatus::Started => "started",
            StartStatus::NotReady => "not ready",
        }
        .into(),
    }
}

/// The image compared before a tick, to say in the log what split.
#[derive(Clone, Debug, PartialEq)]
pub struct Compared {
    pub filename: String,
    pub threshold: Option<f64>,
    pub below: bool,
}

impl Compared {
    /// Follows the image the status shows. It's kept through a split delay, which shows no
    /// image, so the delayed split still says which image split.
    pub fn follow(compared: &mut Option<Compared>, status: &Status) {
        if let Some(filename) = &status.current_filename
            && compared.as_ref().is_none_or(|compared| compared.filename != *filename)
        {
            *compared = Some(Compared { filename: filename.clone(), threshold: status.threshold, below: status.below });
        }
    }

    /// What split, for the log: the image and the similarity that matched. Only splits and
    /// pauses come from an image.
    pub fn details(compared: Option<&Compared>, command: Command, similarity: Option<f64>) -> String {
        let Some(Compared { filename, threshold, below }) = compared else { return String::new() };
        if !matches!(command, Command::Split | Command::Pause) {
            return String::new();
        }
        let (similarity, threshold) = (decimal_or_dash(similarity), decimal_or_dash(*threshold));
        if *below {
            format!(" ({filename} dropped to {similarity}, below {threshold})")
        } else {
            format!(" ({filename} at {similarity} / {threshold})")
        }
    }
}

/// The name of the cell that says what the image does, which has the most to say.
pub const ACTS_CELL: &str = "ACTS";

/// One cell of the Live Tester's information about its image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfoCell {
    pub name: &'static str,
    pub value: String,
    /// Where the value comes from, when that's the profile, or why it doesn't apply.
    pub note: String,
}

/// What the Live Tester's image does and how it's compared, one cell per value. The values its name
/// leaves out come from the profile.
pub fn tester_info(tester: &Tester) -> Vec<InfoCell> {
    let image = tester.image();
    let defaults = tester.defaults();
    let cell = |name, value: String, note: &str| InfoCell { name, value, note: note.to_owned() };
    let from_profile = |named: bool| if named { "" } else { "from profile" };
    let reset = image.image_type == ImageType::Reset;
    let action = match action(image) {
        action if tester.below() => format!("{action} once it drops back below"),
        action => action.to_owned(),
    };
    let delay = match tester.delay() {
        _ if image.is_exclusion() => cell("DELAY", "none".into(), "exclusion images don't act"),
        _ if reset => cell("DELAY", "none".into(), "reset images don't wait"),
        _ if image.is_dummy() => cell("DELAY", "none".into(), "dummies don't wait"),
        0 => cell("DELAY", "none".into(), from_profile(image.names_delay())),
        delay => cell("DELAY", format!("{delay} ms"), from_profile(image.names_delay())),
    };
    vec![
        cell(ACTS_CELL, action, &acts_note(tester)),
        match (image.fade_color(), image.comparison_method(defaults)) {
            (Some(color), _) => {
                let note =
                    format!("about {} ms, tolerance {} levels", image.fade_time_ms(), defaults.fade_tolerance_levels());
                cell("METHOD", format!("fade to {}", hex_color(color)), &note)
            }
            (None, Some(method)) => cell("METHOD", method.name().into(), from_profile(image.names_comparison_method())),
            (None, None) => cell("METHOD", "unknown".into(), "always compares as 0"),
        },
        cell("THRESHOLD", decimal(tester.threshold()), from_profile(image.names_threshold())),
        delay,
    ]
}

/// The note under what the Live Tester's image does: which of several images the cells are of,
/// numbered from 1 like the rows of their similarities, and that it's a dummy.
fn acts_note(tester: &Tester) -> String {
    let image = (tester.grouped()).then(|| format!("image {}", tester.opened() + 1));
    let dummy = tester.image().is_dummy().then(|| "dummy".to_owned());
    let exclusion = tester.image().is_exclusion().then(|| "exclusion image".to_owned());
    image.into_iter().chain(dummy).chain(exclusion).collect::<Vec<_>>().join(", ")
}

/// The Live Tester's live, highest and threshold of each of its images. Without a frame
/// `receiving`, the live similarities show as `-`.
pub fn tester_rows(tester: &Tester, receiving: bool) -> Vec<SimilarityTexts> {
    let slots = tester.slots().iter().enumerate();
    slots
        .map(|(index, slot)| {
            let live = slot.similarity().filter(|_| receiving);
            SimilarityTexts {
                values: [decimal_or_dash(live), decimal_or_dash(slot.highest()), decimal(tester.threshold_of(index))],
                exclusion: slot.image().is_exclusion(),
            }
        })
        .collect()
}

/// The values in the Live Tester's images' names that are ignored, or nothing. With several
/// images, each starts with its file name.
pub fn tester_ignored(tester: &Tester) -> String {
    let named = |image: &SplitImage, warning: &FilenameWarning| {
        if tester.grouped() { format!("'{}': {warning}", image.display_name()) } else { warning.to_string() }
    };
    let images = tester.slots().iter().map(|slot| slot.image());
    let warnings: Vec<String> =
        images.flat_map(|image| image.warnings.iter().map(move |warning| named(image, warning))).collect();
    if warnings.is_empty() { String::new() } else { format!("Ignored in the name: {}", warnings.join("; ")) }
}

/// What a Live Tester image does when it triggers, as in "it {action}".
fn action(image: &SplitImage) -> &'static str {
    match image.image_type {
        _ if image.is_exclusion() => "blocks its split while it matches",
        ImageType::Start if image.is_dummy() => "starts the run without the start hotkey",
        ImageType::Start => "starts the run",
        ImageType::Reset => "resets the run",
        ImageType::Split if image.is_dummy() => "moves to the next image without splitting",
        ImageType::Split if image.is_pause() => "pauses",
        ImageType::Split => "splits",
    }
}

/// The caption of a frame the Live Tester kept. With several images, it starts with which one,
/// numbered from 1 like the rows of their similarities.
pub fn trigger_caption(tester: &Tester, trigger: &Trigger) -> String {
    let image = tester.slots()[trigger.slot].image();
    let similarity = decimal(trigger.similarity);
    let acted = match image.image_type {
        ImageType::Start => "Start",
        ImageType::Reset => "Reset",
        ImageType::Split if image.is_dummy() => "Next image",
        ImageType::Split if image.is_pause() => "Pause",
        ImageType::Split => "Split",
    };
    let caption = match trigger.kind {
        TriggerKind::Reached => format!("Reached: {similarity}"),
        TriggerKind::DroppedBelow => format!("Dropped below: {similarity}"),
        TriggerKind::Acted { delay } if delay > 0 => format!("{acted} +{delay} ms: {similarity}"),
        TriggerKind::Acted { .. } => format!("{acted}: {similarity}"),
        TriggerKind::Blocked { by } => format!("Blocked by exclusion {}: {similarity}", by + 1),
    };
    if tester.grouped() { format!("Image {}, {caption}", trigger.slot + 1) } else { caption }
}

/// What the Live Tester is waiting for. With several images, it says which one, numbered from 1
/// like the rows of their similarities. `can_group` is whether Test Its Group can be turned on.
pub fn tester_status(tester: &Tester, can_group: bool) -> String {
    if tester.grouped() {
        return group_status(tester);
    }
    let at_threshold = tester.similarity().is_some_and(|similarity| similarity >= tester.threshold());
    if tester.image().is_exclusion() {
        let would = if at_threshold {
            "At the threshold, so it would block"
        } else {
            "Below the threshold, so it wouldn't block"
        };
        let then = if can_group {
            "Turn on Test Its Group to test it with them."
        } else {
            "There are no other images with its number to test it with."
        };
        return format!("{would} the other images of its split now. {then}");
    }
    match tester.phase() {
        Phase::Waiting if tester.image().is_fade() && at_threshold => {
            "At the threshold, but it didn't fade there, like after a cut. Waiting for a fade to the color.".into()
        }
        Phase::Waiting if tester.image().is_fade() => "Waiting for a fade to the color.".into(),
        Phase::Waiting => "Waiting for the similarity to reach the threshold.".into(),
        Phase::Armed if tester.image().is_fade() => "Faded to the color. Waiting for it to drop back below.".into(),
        Phase::Armed => "Reached the threshold. Waiting for it to drop back below.".into(),
        Phase::Delaying { delay, .. } => format!("Waiting for the {delay} ms delay."),
        Phase::Done { .. } => {
            format!("Done: this is where it {}. Press Start Over to watch for the next match.", action(tester.image()))
        }
    }
}

/// The first fade image at its threshold while waiting, which it hasn't reached without a fade
/// there, like after a cut.
fn fade_at_threshold(tester: &Tester) -> Option<usize> {
    let slots = tester.slots().iter().enumerate();
    slots
        .filter(|(_, slot)| slot.image().is_fade())
        .find(|(index, slot)| slot.similarity().is_some_and(|similarity| similarity >= tester.threshold_of(*index)))
        .map(|(index, _)| index)
}

/// [`tester_status`] for several images.
fn group_status(tester: &Tester) -> String {
    let number = |slot: usize| slot + 1;
    if let Some(blocking) = tester.blocked() {
        return format!(
            "An image matched, but exclusion image {} is at its threshold and blocks it. Waiting for an image to match while it's below.",
            number(blocking)
        );
    }
    match tester.phase() {
        Phase::Waiting => match fade_at_threshold(tester) {
            Some(slot) => format!(
                "Image {} is at the threshold, but it didn't fade there, like after a cut. Waiting for an image to reach its threshold.",
                number(slot)
            ),
            None => "Waiting for an image to reach its threshold.".into(),
        },
        Phase::Armed => {
            let slot = tester.armed().unwrap_or_default();
            let reached =
                if tester.slots()[slot].image().is_fade() { "faded to the color" } else { "reached its threshold" };
            format!(
                "Image {} {reached}. Waiting for it to drop back below, unless another image matches first.",
                number(slot)
            )
        }
        Phase::Delaying { delay, slot, .. } => {
            format!("Image {} matched first. Waiting for its {delay} ms delay.", number(slot))
        }
        Phase::Done { slot } => format!(
            "Done: image {} matched first, this is where it {}. Press Start Over to watch for the next match.",
            number(slot),
            action(tester.slots()[slot].image())
        ),
    }
}
