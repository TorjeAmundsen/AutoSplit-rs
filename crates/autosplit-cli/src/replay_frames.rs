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

use crate::device::region_warning;

/// Where the frames come from.
enum Source {
    Pngs(Vec<PathBuf>),
    Video(Video),
}

/// ffmpeg writing raw I420 frames laid out as `layout`, `read` of them read so far into `raw`.
struct Video {
    ffmpeg: Child,
    frames: ChildStdout,
    layout: Layout,
    raw: Vec<u8>,
    read: usize,
    ended: bool,
}

/// How long before the start an input seek lands, which then decodes up to it. Input seeking
/// alone can land a keyframe late in MPEG-TS, so the start itself is an output seek.
const SEEK_LEAD_SECONDS: f64 = 10.0;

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
    /// frame closest to `from` seconds in, each cropped to `region`. Without one, a video is
    /// cropped to `capture_region`, since it's what a capture device sent, and PNG frames are
    /// used whole. A video plays at its own frame rate, so `fps` is only for folders.
    pub fn open(
        path: &Path,
        fps: Option<f64>,
        region: Option<Region>,
        capture_region: Region,
        from: f64,
    ) -> Result<Self> {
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
            bail!(
                "{} is {width}x{height}, and replay needs a video with an even width and height. Crop or scale it \
                 with ffmpeg first.",
                path.display()
            );
        }
        if region.is_none()
            && let Some(warning) = region_warning(&capture_region, (width, height))
        {
            eprintln!("{warning}");
        }
        let layout = Layout::packed(PixelFormat::Yuv420(Yuv420::I420), width, height);
        let fps = parse_rate(&rate).with_context(|| format!("reading the frame rate {rate} of {}", path.display()))?;
        let start = start_at(fps);
        let seconds = start as f64 / fps;
        let lead = (seconds - SEEK_LEAD_SECONDS).max(0.0);
        let mut ffmpeg = command("ffmpeg");
        // The size probe gave, even for a video with rotation metadata
        ffmpeg.args(["-v", "error", "-nostdin", "-noautorotate"]);
        if lead > 0.0 {
            ffmpeg.args(["-ss", &format!("{lead:.6}")]);
        }
        ffmpeg.arg("-i").arg(path);
        if seconds > lead {
            ffmpeg.args(["-ss", &format!("{:.6}", seconds - lead)]);
        }
        // A constant frame rate, so frame N is always N / fps seconds in, even in a video
        // recorded with a variable one. -vsync rather than -fps_mode, which ffmpeg before 5.1
        // doesn't have.
        let mut ffmpeg = ffmpeg
            .args(["-vsync", "cfr", "-r", &rate, "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(missing_ffmpeg)?;
        let frames = ffmpeg.stdout.take().context("reading ffmpeg's output")?;
        let raw = vec![0; layout.frame_len()];
        let video = Video { ffmpeg, frames, layout, raw, read: 0, ended: false };
        Ok(Self { source: Source::Video(video), region: Some(region.unwrap_or(capture_region)), fps, start })
    }

    /// Frame `index`, counted from 0, or `None` past the last one. A video only goes forward, so
    /// `index` can't be lower than the last one asked for.
    pub fn frame(&mut self, index: usize) -> Result<Option<BgraImage>> {
        let region = self.region;
        match &mut self.source {
            Source::Pngs(paths) => paths
                .get(self.start + index)
                .map(|path| {
                    let frame = BgraImage::open_png(path).with_context(|| format!("loading {}", path.display()))?;
                    let (width, height) = (frame.width(), frame.height());
                    match region.map(|region| region.rect(width, height)) {
                        Some(rect) if rect != Rect::full(width, height) => Ok(frame.view().crop_rect(rect).to_image()),
                        _ => Ok(frame),
                    }
                })
                .transpose(),
            Source::Video(video) => match video.read_through(index)? {
                true => convert_frame(&video.layout, &video.raw, region).map(Some),
                false => Ok(None),
            },
        }
    }
}

impl Video {
    /// Reads up to frame `index` into `raw`. False when the video ends before it.
    fn read_through(&mut self, index: usize) -> Result<bool> {
        while self.read <= index {
            if self.ended {
                return Ok(false);
            }
            if !read_frame(&mut self.frames, &mut self.raw)? {
                self.ended = true;
                // Its errors went to the terminal
                let status = self.ffmpeg.wait().context("waiting for ffmpeg")?;
                if !status.success() {
                    bail!("ffmpeg couldn't decode the video ({status})");
                }
                return Ok(false);
            }
            self.read += 1;
        }
        Ok(true)
    }
}

/// `region` of a raw frame laid out as `layout`, or all of it, converted like a live capture
/// converts it: only the region, grown to even coordinates, then cut to it.
pub fn convert_frame(layout: &Layout, raw: &[u8], region: Option<Region>) -> Result<BgraImage> {
    let (width, height) = (layout.width, layout.height);
    let rect = region.map_or(Rect::full(width, height), |region| region.rect(width, height));
    let mut converted = BgraImage::default();
    let area = layout.convert(raw, rect, &mut converted).context("converting a frame from ffmpeg")?.area;
    if area == rect {
        return Ok(converted);
    }
    let (dx, dy) = (area.left, area.top);
    Ok(converted.view().crop(rect.left - dx, rect.right - dx, rect.top - dy, rect.bottom - dy).to_image())
}

impl Drop for ReplayFrames {
    /// Stops ffmpeg when the replay ends before the video does.
    fn drop(&mut self) {
        if let Source::Video(video) = &mut self.source {
            let _ = video.ffmpeg.kill();
            let _ = video.ffmpeg.wait();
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

/// Fills `data` with the next frame. False at the end of the video.
fn read_frame(frames: &mut ChildStdout, data: &mut [u8]) -> Result<bool> {
    let first = frames.read(data).context("reading a frame from ffmpeg")?;
    if first == 0 {
        return Ok(false);
    }
    frames.read_exact(&mut data[first..]).context("ffmpeg stopped in the middle of a frame")?;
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
    // MPEG-TS lists the stream again under its program, so only the first line counts
    let fields: Vec<&str> =
        text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("").split(',').collect();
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
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
