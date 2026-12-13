//! The frames `autosplit replay` plays, from a folder of PNG frames. Videos need ffmpeg, which
//! the tests don't.

use autosplit::replay_frames::ReplayFrames;
use autosplit_core::image::BgraImage;
use autosplit_core::profile::Region;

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
    let mut frames = ReplayFrames::open(directory.path(), None, Some(region), 0.0).unwrap();

    // Act
    let second = frames.frame(1).unwrap().unwrap();

    // Assert: pixels 5, 6, 9 and 10 of the second frame
    assert_eq!((second.width(), second.height(), places(&second), second.data()[2]), (2, 2, vec![5, 6, 9, 10], 2));
}

#[test]
fn png_frames_end_after_the_last_one() {
    // Arrange
    let directory = folder_of_two();
    let mut frames = ReplayFrames::open(directory.path(), None, None, 0.0).unwrap();

    // Act
    let last = frames.frame(1).unwrap().map(|frame| places(&frame));
    let past = frames.frame(2).unwrap();

    // Assert
    assert_eq!((last, past.is_none(), frames.count().unwrap()), (Some((0..12).collect()), true, 2));
}

#[test]
fn png_frames_start_at_the_frame_closest_to_from() {
    // Arrange: 1/60 s in at the default 60 FPS is the second frame
    let directory = folder_of_two();
    let mut frames = ReplayFrames::open(directory.path(), None, None, 1.0 / 60.0).unwrap();

    // Act
    let first = frames.frame(0).unwrap().map(|frame| frame.data()[2]);

    // Assert: the second frame's red, and one frame left to play
    assert_eq!((frames.start, first, frames.count().unwrap()), (1, Some(2), 1));
}
