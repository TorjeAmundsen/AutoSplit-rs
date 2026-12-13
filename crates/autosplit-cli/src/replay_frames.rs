//! The recorded frames `autosplit replay` plays: a folder of PNG frames, or a video that ffmpeg
//! decodes. Frames are read in order, as the replay asks for them, so a video is never written
//! out as files. ffmpeg sends I420, under half the bytes of BGRA, which is converted like OBS
//! Virtual Camera's NV12 frames are in a live capture, only for the capture region.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

use anyhow::{Context, Result, bail};
use autosplit_capture::convert::{Layout, PixelFormat, Yuv420};
use autosplit_core::image::{BgraImage, Rect};
use autosplit_core::profile::Region;

/// Where the frames come from.
enum Source {
    Pngs(Vec<PathBuf>),
    /// ffmpeg writing raw I420 frames laid out as `layout` into `frames`, `read` of them read so
    /// far. `raw` holds the last one.
    Video {
        ffmpeg: Child,
        frames: ChildStdout,
        layout: Layout,
        raw: Vec<u8>,
        read: usize,
        ended: bool,
    },
}

/// Recorded frames, each cropped to a region like a live capture is.
pub struct ReplayFrames {
    source: Source,
    region: Option<Region>,
    /// Frames per second: the folder's as given, or the video's own.
    pub fps: f64,
    /// The recording's frame the replay starts on, which [`Self::frame`]'s index 0 is.
    pub start: usize,
}

impl ReplayFrames {
    /// The frames of `path`, a video file or a folder of PNG frames recorded at `fps`, from the
    /// frame closest to `from` seconds in, each cropped to `region` when there's one. A video
    /// plays at its own frame rate, so `fps` is only for folders.
    pub fn open(path: &Path, fps: Option<f64>, region: Option<Region>, from: f64) -> Result<Self> {
        let start_at = |fps: f64| (from * fps).round() as usize;
        if path.is_dir() {
            let fps = fps.unwrap_or(60.0);
            return Ok(Self { source: Source::Pngs(frame_paths(path)?), region, fps, start: start_at(fps) });
        }
        if fps.is_some() {
            bail!("--fps is only for a folder of PNG frames, a video plays at its own frame rate");
        }
        let (width, height, rate) = probe(path)?;
        if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            bail!("{} is {width}x{height}, and replay needs a video with an even width and height", path.display());
        }
        let layout = Layout::packed(PixelFormat::Yuv420(Yuv420::I420), width, height);
        let fps = parse_rate(&rate).with_context(|| format!("reading the frame rate {rate} of {}", path.display()))?;
        let start = start_at(fps);
        // A constant frame rate, so frame N is always N / fps seconds in, even in a video
        // recorded with a variable one. Seeking before -i starts decoding at the keyframe before
        // and drops the frames up to the start.
        let mut ffmpeg = command("ffmpeg");
        ffmpeg.args(["-v", "error", "-nostdin"]);
        if start > 0 {
            ffmpeg.args(["-ss", &format!("{:.6}", start as f64 / fps)]);
        }
        let mut ffmpeg = ffmpeg
            .arg("-i")
            .arg(path)
            // -vsync rather than -fps_mode, which ffmpeg before 5.1 doesn't have
            .args(["-vsync", "cfr", "-r", &rate, "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(missing_ffmpeg)?;
        let frames = ffmpeg.stdout.take().context("reading ffmpeg's output")?;
        let raw = vec![0; layout.frame_len()];
        Ok(Self { source: Source::Video { ffmpeg, frames, layout, raw, read: 0, ended: false }, region, fps, start })
    }

    /// Frame `index`, counted from 0, or `None` past the last one. A video only goes forward, so
    /// `index` can't be lower than the last one asked for.
    pub fn frame(&mut self, index: usize) -> Result<Option<BgraImage>> {
        let region = self.region;
        match &mut self.source {
            Source::Pngs(paths) => match paths.get(self.start + index) {
                Some(path) => {
                    let frame = BgraImage::open_png(path).with_context(|| format!("loading {}", path.display()))?;
                    Ok(Some(crop(frame, region)))
                }
                None => Ok(None),
            },
            Source::Video { ffmpeg, frames, layout, raw, read, ended } => {
                while *read <= index {
                    if *ended {
                        return Ok(None);
                    }
                    if !read_frame(frames, raw)? {
                        *ended = true;
                        check_finished(ffmpeg)?;
                        return Ok(None);
                    }
                    *read += 1;
                }
                // Converted grown to even coordinates, then cut to the region, like a live capture
                let rect = region
                    .map_or(Rect::full(layout.width, layout.height), |region| region.rect(layout.width, layout.height));
                let mut converted = BgraImage::default();
                let area = layout.convert(raw, rect, &mut converted).context("converting a frame from ffmpeg")?.area;
                Ok(Some(crop_converted(converted, area, rect)))
            }
        }
    }

    /// How many frames there are from the start. A video is read to its end for it.
    pub fn count(&mut self) -> Result<usize> {
        match &mut self.source {
            Source::Pngs(paths) => Ok(paths.len().saturating_sub(self.start)),
            Source::Video { ffmpeg, frames, raw, read, ended, .. } => {
                while !*ended {
                    if read_frame(frames, raw)? {
                        *read += 1;
                    } else {
                        *ended = true;
                        check_finished(ffmpeg)?;
                    }
                }
                Ok(*read)
            }
        }
    }
}

/// The part of `frame` `region` covers, as a live capture crops it.
fn crop(frame: BgraImage, region: Option<Region>) -> BgraImage {
    let (width, height) = (frame.width(), frame.height());
    let whole = Rect::full(width, height);
    crop_converted(frame, whole, region.map_or(whole, |region| region.rect(width, height)))
}

/// `rect` of a frame, from `converted`, which holds the frame's `area` around it.
fn crop_converted(converted: BgraImage, area: Rect, rect: Rect) -> BgraImage {
    if area == rect {
        return converted;
    }
    let relative = Rect {
        left: rect.left - area.left,
        top: rect.top - area.top,
        right: rect.right - area.left,
        bottom: rect.bottom - area.top,
    };
    converted.view().crop_rect(relative).to_image()
}

impl Drop for ReplayFrames {
    /// Stops ffmpeg when the replay ends before the video does.
    fn drop(&mut self) {
        if let Source::Video { ffmpeg, .. } = &mut self.source {
            let _ = ffmpeg.kill();
            let _ = ffmpeg.wait();
        }
    }
}

/// The PNG files in `frames`, in file name order. An error when there are none.
pub fn frame_paths(frames: &Path) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(frames)
        .with_context(|| format!("reading {}", frames.display()))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("png")))
        .collect();
    paths.sort();
    if paths.is_empty() {
        bail!("no PNG frames in {}", frames.display());
    }
    Ok(paths)
}

/// Whether ffmpeg, whose output ended, decoded the whole video. Its errors went to the terminal.
fn check_finished(ffmpeg: &mut Child) -> Result<()> {
    let status = ffmpeg.wait().context("waiting for ffmpeg")?;
    if !status.success() {
        bail!("ffmpeg couldn't decode the video ({status})");
    }
    Ok(())
}

/// Fills `data` with the next frame. False at the end of the video.
fn read_frame(frames: &mut ChildStdout, data: &mut [u8]) -> Result<bool> {
    let mut filled = 0;
    while filled < data.len() {
        match frames.read(&mut data[filled..]).context("reading a frame from ffmpeg")? {
            0 if filled == 0 => return Ok(false),
            0 => bail!("ffmpeg stopped in the middle of a frame"),
            count => filled += count,
        }
    }
    Ok(true)
}

/// The video's width, height and frame rate, as ffprobe gives it, like `60/1`.
fn probe(path: &Path) -> Result<(usize, usize, String)> {
    let output = command("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .map_err(missing_ffmpeg)?;
    let text = String::from_utf8_lossy(&output.stdout);
    let fields: Vec<&str> = text.trim().split(',').collect();
    match fields[..] {
        [width, height, rate] if output.status.success() => {
            let size = |text: &str| text.parse::<usize>().ok().filter(|&size| size > 0);
            match (size(width), size(height)) {
                (Some(width), Some(height)) => Ok((width, height, rate.to_owned())),
                _ => bail!("{} has a video of size {width}x{height}", path.display()),
            }
        }
        _ => bail!(
            "{} isn't a video ffprobe can read: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ),
    }
}

/// `60/1` or `30000/1001` as frames per second.
fn parse_rate(rate: &str) -> Option<f64> {
    let (top, bottom) = rate.split_once('/').unwrap_or((rate, "1"));
    let fps = top.parse::<f64>().ok()? / bottom.parse::<f64>().ok()?;
    (fps.is_finite() && fps > 0.0).then_some(fps)
}

fn missing_ffmpeg(error: std::io::Error) -> anyhow::Error {
    anyhow::anyhow!("replay needs ffmpeg and ffprobe on PATH to read a video, from https://ffmpeg.org: {error}")
}

/// `program`, without a console window of its own on Windows.
fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
