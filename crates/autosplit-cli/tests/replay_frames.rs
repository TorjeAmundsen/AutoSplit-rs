//! The frames `autosplit replay` plays, from a folder of PNG frames. Videos need ffmpeg, which
//! the tests don't, so only their conversion is tested.

use autosplit::replay_frames::{ReplayFrames, convert_frame};
use autosplit_capture::convert::{Layout, PixelFormat, Yuv420};
use autosplit_core::image::{BgraImage, Rect};
use autosplit_core::profile::Region;

/// A capture region a folder of frames doesn't use.
const CAPTURE_REGION: Region = Region { x: 0, y: 0, width: 1, height: 1 };

/// A 4x3 frame whose every pixel's blue is its index in the frame, and red is `frame`.
fn frame(frame: u8) -> BgraImage {
    let data = (0..12u8).flat_map(|pixel| [pixel, 0, frame, 255]).collect();
    BgraImage::from_raw(4, 3, data)
}

/// The blue of each pixel, which says where in the frame it came from.
fn places(image: &BgraImage) -> Vec<u8> {
    image.data().chunks(4).map(|pixel| pixel[0]).collect()
}

fn folder_of_two() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for (name, number) in [("1.png", 1), ("2.png", 2)] {
        std::fs::write(directory.path().join(name), frame(number).encode_png().unwrap()).unwrap();
    }
    directory
}

#[test]
fn png_frames_are_cropped_to_the_region() {
    // Arrange
    let directory = folder_of_two();
    let region = Region { x: 1, y: 1, width: 2, height: 2 };
    let mut frames = ReplayFrames::open(directory.path(), None, Some(region), CAPTURE_REGION, 0.0).unwrap();

    // Act
    let second = frames.frame(1).unwrap().unwrap();

    // Assert: pixels 5, 6, 9 and 10 of the second frame
    assert_eq!((second.width(), second.height(), places(&second), second.data()[2]), (2, 2, vec![5, 6, 9, 10], 2));
}

#[test]
fn png_frames_end_after_the_last_one() {
    // Arrange
    let directory = folder_of_two();
    let mut frames = ReplayFrames::open(directory.path(), None, None, CAPTURE_REGION, 0.0).unwrap();

    // Act
    let last = frames.frame(1).unwrap().map(|frame| places(&frame));
    let past = frames.frame(2).unwrap();

    // Assert: the whole last frame, not cropped to the capture region
    assert_eq!((last, past.is_none()), (Some((0..12).collect()), true));
}

#[test]
fn png_frames_start_at_the_frame_closest_to_from() {
    // Arrange: 0.01 s in at the default 60 FPS is 0.6 frames, closest to the second
    let directory = folder_of_two();
    let mut frames = ReplayFrames::open(directory.path(), None, None, CAPTURE_REGION, 0.01).unwrap();

    // Act
    let first = frames.frame(0).unwrap().map(|frame| frame.data()[2]);
    let past = frames.frame(1).unwrap();

    // Assert: the second frame's red, and nothing after it
    assert_eq!((frames.start, first, past.is_none()), (1, Some(2), true));
}

#[test]
fn video_frames_are_cut_to_an_odd_region_like_a_live_capture() {
    // Arrange: an 8x6 I420 frame with no two neighbouring bytes alike, and a region on odd
    // coordinates, which the converter grows to even ones
    let layout = Layout::packed(PixelFormat::Yuv420(Yuv420::I420), 8, 6);
    let raw: Vec<u8> = (0..layout.frame_len()).map(|byte| (byte * 37 + 11) as u8).collect();
    let region = Region { x: 3, y: 3, width: 3, height: 3 };
    let mut whole = BgraImage::default();
    layout.convert(&raw, Rect::full(8, 6), &mut whole).unwrap();
    let expected = whole.view().crop(3, 6, 3, 6).to_image();

    // Act
    let frame = convert_frame(&layout, &raw, Some(region)).unwrap();

    // Assert
    assert_eq!((frame.width(), frame.height(), frame.data()), (3, 3, expected.data()));
}
