//! One `CompareScratch` shared by the split images, as the runner does, for the methods that keep
//! working memory in it.

mod common;

use autosplit_core::compare::{CompareScratch, ComparisonMethod};
use autosplit_core::image::BgraImage;
use autosplit_core::split_image::SplitImage;
use test_case::test_case;

use crate::common::split_image;

#[test_case(ComparisonMethod::Ssim; "ssim")]
#[test_case(ComparisonMethod::Edges; "edges")]
fn pixels_another_image_left_in_its_hidden_part_dont_count(method: ComparisonMethod) {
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
    let compare =
        |image: &SplitImage, scratch: &mut CompareScratch| image.compare(Some(capture.view()), Some(method), scratch);
    let expected = compare(&right, &mut CompareScratch::default());
    let mut scratch = CompareScratch::default();
    compare(&left, &mut scratch);

    // Act
    let actual = compare(&right, &mut scratch);

    // Assert
    assert_eq!(actual, expected);
}
