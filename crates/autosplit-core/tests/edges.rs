//! Edges, which AutoSplit doesn't have. The reference values come from tools/reference/edges.py.

use std::path::{Path, PathBuf};

use autosplit_core::compare::{CompareScratch, ComparisonMethod};
use autosplit_core::image::BgraImage;
use autosplit_core::split_image::SplitImage;
use serde::Deserialize;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn edges(image: &SplitImage, capture: &BgraImage, scratch: &mut CompareScratch) -> f64 {
    image.compare(Some(capture.view()), Some(ComparisonMethod::Edges), scratch)
}

/// Saves `pixels` as a split image and loads it.
fn split_image(directory: &Path, name: &str, width: usize, height: usize, pixels: Vec<u8>) -> SplitImage {
    let path = directory.join(name);
    std::fs::write(&path, BgraImage::from_raw(width, height, pixels).encode_png().unwrap()).unwrap();
    SplitImage::load(&path)
}

/// A 320x240 gray image with `value(x, y)` in every channel, which keeps its value in gray.
fn gray_image(value: impl Fn(usize, usize) -> u8) -> Vec<u8> {
    (0..240)
        .flat_map(|y| (0..320).map(move |x| (x, y)))
        .flat_map(|(x, y)| [value(x, y); 3].into_iter().chain([255]))
        .collect()
}

/// Rings and stripes with values from 20 to 120, so doubling them stays below 255.
fn pattern(x: usize, y: usize) -> u8 {
    let (dx, dy) = (x as f64 - 160.0, y as f64 - 120.0);
    let ring = ((dx * dx + dy * dy).sqrt() / 9.0).sin();
    let stripe = (x as f64 / 13.0 + y as f64 / 29.0).cos();
    (70.0 + 30.0 * ring + 20.0 * stripe).round() as u8
}

#[derive(Deserialize)]
struct ReferenceCase {
    split: String,
    capture: String,
    edges: f64,
}

#[test]
fn similarities_match_the_reference() {
    // Arrange
    let text = std::fs::read_to_string(repo_root().join("tests/reference/edges.json")).unwrap();
    let cases: Vec<ReferenceCase> = serde_json::from_str(&text).unwrap();

    // Act
    let mismatches: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let image = SplitImage::load(&repo_root().join(&case.split));
            let capture = BgraImage::open_png(&repo_root().join(&case.capture)).unwrap();
            let actual = edges(&image, &capture, &mut CompareScratch::default());
            // The reference sums in f64, the comparison in f32
            (actual.is_nan() || (actual - case.edges).abs() > 1e-5)
                .then(|| format!("{} {}: {actual} != {}", case.split, case.capture, case.edges))
        })
        .collect();

    // Assert
    assert_eq!(cases.len(), 75);
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn brightness_and_contrast_dont_change_the_similarity() {
    // Arrange: the capture is twice the contrast plus 10, which the blur and Sobel scale exactly
    let directory = tempfile::tempdir().unwrap();
    let image = split_image(directory.path(), "pattern.png", 320, 240, gray_image(pattern));
    let capture = BgraImage::from_raw(320, 240, gray_image(|x, y| 2 * pattern(x, y) + 10));
    // Control: the same pattern shifted 3 pixels across, which does move the edges
    let shifted = BgraImage::from_raw(320, 240, gray_image(|x, y| pattern(x + 3, y)));
    let mut scratch = CompareScratch::default();

    // Act
    let brighter = edges(&image, &capture, &mut scratch);
    let moved = edges(&image, &shifted, &mut scratch);

    // Assert
    assert!(brighter > 1.0 - 1e-6, "{brighter}");
    assert!(moved < 0.99, "{moved}");
}

#[test]
fn an_inverted_capture_compares_as_0() {
    // Arrange: every edge faces the other way, a similarity of -1 before the clamp
    let directory = tempfile::tempdir().unwrap();
    let image = split_image(directory.path(), "pattern.png", 320, 240, gray_image(pattern));
    let capture = BgraImage::from_raw(320, 240, gray_image(|x, y| 255 - pattern(x, y)));

    // Act
    let actual = edges(&image, &capture, &mut CompareScratch::default());

    // Assert
    assert_eq!(actual, 0.0);
}

#[test]
fn pixels_another_image_left_in_its_hidden_part_dont_count() {
    // Arrange: two 40x30 images, one showing the left half and one the right, so comparing the
    // first leaves capture pixels where the second is hidden
    let directory = tempfile::tempdir().unwrap();
    let half = |visible_left: bool| -> Vec<u8> {
        (0..40 * 30)
            .flat_map(|i| {
                let value = (i * 37 % 251) as u8;
                let alpha = if (i % 40 < 20) == visible_left { 255 } else { 0 };
                [value, value / 2, 255 - value, alpha]
            })
            .collect()
    };
    let left = split_image(directory.path(), "left.png", 40, 30, half(true));
    let right = split_image(directory.path(), "right.png", 40, 30, half(false));
    // Twice the size, so masked images resize only their visible pixels
    let capture = BgraImage::from_raw(80, 60, (0..80 * 60 * 4).map(|i| (i * 11 % 241) as u8 | 1).collect());
    let expected = edges(&right, &capture, &mut CompareScratch::default());
    let mut scratch = CompareScratch::default();
    edges(&left, &capture, &mut scratch);

    // Act
    let actual = edges(&right, &capture, &mut scratch);

    // Assert
    assert_eq!(actual, expected);
}
