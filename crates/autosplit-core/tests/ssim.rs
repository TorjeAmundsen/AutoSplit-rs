//! SSIM, which AutoSplit doesn't have. The reference values come from tools/reference/ssim.py.

mod common;

use autosplit_core::compare::{CompareScratch, ComparisonMethod};
use autosplit_core::image::BgraImage;
use autosplit_core::split_image::SplitImage;
use serde::Deserialize;

use crate::common::{repo_root, split_image};

fn ssim(image: &SplitImage, capture: &BgraImage, scratch: &mut CompareScratch) -> f64 {
    image.compare(Some(capture.view()), Some(ComparisonMethod::Ssim), scratch)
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
