//! SSIM, which AutoSplit doesn't have. The reference values come from tools/reference/ssim.py.

use std::path::{Path, PathBuf};

use autosplit_core::compare::{CompareScratch, ComparisonMethod};
use autosplit_core::image::BgraImage;
use autosplit_core::split_image::SplitImage;
use serde::Deserialize;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn ssim(image: &SplitImage, capture: &BgraImage, scratch: &mut CompareScratch) -> f64 {
    image.compare(Some(capture.view()), Some(ComparisonMethod::Ssim), scratch)
}

/// Saves `pixels` as a split image and loads it.
fn split_image(directory: &Path, name: &str, width: usize, height: usize, pixels: Vec<u8>) -> SplitImage {
    let path = directory.join(name);
    std::fs::write(&path, BgraImage::from_raw(width, height, pixels).encode_png().unwrap()).unwrap();
    SplitImage::load(&path)
}

#[derive(Deserialize)]
struct ReferenceCase {
    split: String,
    capture: String,
    ssim: f64,
}

#[test]
fn similarities_match_the_reference() {
    // Arrange
    let text = std::fs::read_to_string(repo_root().join("tests/reference/ssim.json")).unwrap();
    let cases: Vec<ReferenceCase> = serde_json::from_str(&text).unwrap();

    // Act
    let mismatches: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let image = SplitImage::load(&repo_root().join(&case.split));
            let capture = BgraImage::open_png(&repo_root().join(&case.capture)).unwrap();
            let actual = ssim(&image, &capture, &mut CompareScratch::default());
            (actual.is_nan() || (actual - case.ssim).abs() > 1e-9)
                .then(|| format!("{} {}: {actual} != {}", case.split, case.capture, case.ssim))
        })
        .collect();

    // Assert
    assert_eq!(cases.len(), 75);
    assert!(mismatches.is_empty(), "{mismatches:#?}");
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
    let expected = ssim(&right, &capture, &mut CompareScratch::default());
    let mut scratch = CompareScratch::default();
    ssim(&left, &capture, &mut scratch);

    // Act
    let actual = ssim(&right, &capture, &mut scratch);

    // Assert
    assert_eq!(actual, expected);
}

#[test]
fn an_image_without_a_visible_window_center_is_one_window() {
    // Arrange: only the top-left pixel is visible, 3 pixels from the nearest window center
    let directory = tempfile::tempdir().unwrap();
    let mut pixels = vec![0; 10 * 10 * 4];
    pixels[..4].copy_from_slice(&[100, 100, 100, 255]);
    let image = split_image(directory.path(), "corner.png", 10, 10, pixels);
    let capture = BgraImage::solid([150, 150, 150], 10, 10);

    // Act
    let actual = ssim(&image, &capture, &mut CompareScratch::default());

    // Assert: one pixel has no variance, so only the means count:
    // (2 * 100 * 150 + C1) / (100^2 + 150^2 + C1) with C1 = (0.01 * 255)^2
    assert!((actual - 30_006.502_5 / 32_506.502_5).abs() < 1e-15, "{actual}");
}
