//! Split image folder validation reports AutoSplit's errors, in AutoSplit's priority order.

use std::path::Path;

use autosplit_core::filename::{FilenameWarning, Setting};
use autosplit_core::image::BgraImage;
use autosplit_core::profile::UserProfile;
use autosplit_core::split_folder::{
    ValidationContext, ValidationError, group_paths, load_profile_folder, load_profile_folder_to_start,
    load_split_folder,
};
use autosplit_core::split_image::{LoadWarning, SplitImage};
use tempfile::TempDir;
use test_case::test_case;

const ALL_HOTKEYS: ValidationContext = ValidationContext {
    split_hotkey_set: true,
    reset_hotkey_set: true,
    pause_hotkey_set: true,
    hotkeys_needed: true,
    group_split_images: false,
};
const NO_HOTKEYS: ValidationContext = ValidationContext {
    split_hotkey_set: false,
    reset_hotkey_set: false,
    pause_hotkey_set: false,
    hotkeys_needed: true,
    group_split_images: false,
};
const WITHOUT_HOTKEYS: ValidationContext = ValidationContext { hotkeys_needed: false, ..NO_HOTKEYS };
const GROUPED: ValidationContext = ValidationContext { group_split_images: true, ..ALL_HOTKEYS };

fn folder(names: &[&str]) -> TempDir {
    let directory = tempfile::tempdir().unwrap();
    let png = BgraImage::from_raw(2, 2, vec![255; 16]).encode_png().unwrap();
    for name in names {
        let content = if name.ends_with(".png") { png.clone() } else { b"not an image".to_vec() };
        std::fs::write(directory.path().join(name), content).unwrap();
    }
    directory
}

fn validation_error(names: &[&str], context: ValidationContext) -> Option<ValidationError> {
    let directory = folder(names);
    load_split_folder(directory.path(), &context).result.err()
}

#[test_case(&["start_auto_splitter.png"], ALL_HOTKEYS => Some(ValidationError::NoSplitImage); "only a start image")]
#[test_case(&["start_auto_splitter.png", "1.png"], NO_HOTKEYS => Some(ValidationError::StartWithoutSplitHotkey); "start image without split hotkey")]
#[test_case(&["reset.png", "1.png"], NO_HOTKEYS => Some(ValidationError::ResetWithoutResetHotkey); "reset image without reset hotkey")]
#[test_case(&["1_{p}.png"], NO_HOTKEYS => Some(ValidationError::PauseWithoutPauseHotkey("1_{p}.png".into())); "pause flag without pause hotkey")]
#[test_case(&["1.png", "reset.png", "reset_2.png"], ALL_HOTKEYS => Some(ValidationError::MultipleKeywordImages("reset")); "two reset images")]
#[test_case(&["1.png", "start_auto_splitter.png", "start_auto_splitter_2.png"], ALL_HOTKEYS => Some(ValidationError::MultipleKeywordImages("start_auto_splitter")); "two start images")]
#[test_case(&["1.png", "reset.png", "reset_2.png", "reset_3.png", "reset_4.png"], GROUPED => None; "four reset images")]
#[test_case(&["1.png", "reset.png", "reset_2.png", "reset_3.png", "reset_4.png", "reset_5.png"], GROUPED => Some(ValidationError::TooManyKeywordImages("reset")); "five reset images")]
#[test_case(&["2.bmp"], ALL_HOTKEYS => Some(ValidationError::NoSplitImage); "only ignored files")]
#[test_case(&["2_{p}.bmp", "3_{p}.png"], NO_HOTKEYS => Some(ValidationError::PauseWithoutPauseHotkey("3_{p}.png".into())); "ignored files aren't validated")]
#[test_case(&["preset_menu.png", "1.png"], NO_HOTKEYS => None; "preset isn't the reset keyword")]
#[test_case(&["reset.bmp", "1.png"], NO_HOTKEYS => None; "non png reset image is ignored")]
#[test_case(&["xstart_auto_splitter.png", "1.png"], NO_HOTKEYS => None; "start keyword must be its own word")]
#[test_case(&["start_auto_splitter.png", "reset.png", "1_{p}.png"], WITHOUT_HOTKEYS => None; "a timer told without hotkeys needs none")]
#[test_case(&["1.png", ".hidden_{p}.png"], NO_HOTKEYS => None; "hidden files are ignored")]
#[test_case(&["1_a.png", "1_b.png", "1_c.png", "1_d.png", "2.png"], GROUPED => None; "four images for one split")]
#[test_case(&["1_a.png", "1_b.png", "01_c.png", "1_d.png", "1_e.png"], GROUPED => Some(ValidationError::GroupTooLarge("01".into())); "five images for one split")]
#[test_case(&["1.png", "boss.png"], GROUPED => Some(ValidationError::NoNumberPrefix("boss.png".into())); "grouped image without a number")]
#[test_case(&["1.png", "boss.png"], ALL_HOTKEYS => None; "ungrouped images need no number")]
#[test_case(&["1_a.png", "1_b_@2@.png"], GROUPED => Some(ValidationError::GroupLoopsDiffer("1".into())); "different loop counts in a group")]
#[test_case(&["1_@1000000000@.png"], ALL_HOTKEYS => Some(ValidationError::TooManySplits(1_000_000_000)); "mistyped loop count")]
#[test_case(&["1_@50000@.png", "2_@50000@.png"], ALL_HOTKEYS => None; "as many splits as a run can have")]
#[test_case(&["start_auto_splitter.png", "reset.png", "1.png"], GROUPED => None; "start and reset images need no number")]
#[test_case(&["1_a.png", "1_b_{x}.png"], GROUPED => None; "a split image with an exclusion image")]
#[test_case(&["1_a.png", "2_b_{x}.png"], ALL_HOTKEYS => Some(ValidationError::ExclusionNeedsGrouping("2_b_{x}.png".into())); "exclusion image without grouping")]
#[test_case(&["1_a.png", "2_b_{x}.png", "2_c_{x}.png"], GROUPED => Some(ValidationError::OnlyExclusionImages("2".into())); "a split of only exclusion images")]
#[test_case(&["1.png", "reset_{x}.png"], GROUPED => Some(ValidationError::OnlyExclusionKeywordImages("reset")); "only exclusion reset images")]
#[test_case(&["1.png", "reset.png", "reset_2_{x}.png"], GROUPED => None; "a reset image with an exclusion image")]
#[test_case(&["1_a.png", "1_b_@2@_{x}.png"], GROUPED => None; "an exclusion image's loops don't count")]
fn folder_validation(names: &[&str], context: ValidationContext) -> Option<ValidationError> {
    // Arrange, Act
    validation_error(names, context)
}

#[test]
fn empty_folder_path_is_no_folder_selected() {
    // Act
    let result = load_split_folder(Path::new(""), &ALL_HOTKEYS).result;

    // Assert
    assert_eq!(result.err(), Some(ValidationError::NoSplitImageDirectory));
}

#[test]
fn missing_folder_is_invalid() {
    // Arrange
    let path = Path::new("/this/folder/does/not/exist");

    // Act
    let result = load_split_folder(path, &ALL_HOTKEYS).result;

    // Assert
    assert_eq!(result.err(), Some(ValidationError::InvalidDirectory(path.to_owned())));
}

#[test]
fn split_images_are_in_file_name_order() {
    // Arrange
    let directory = folder(&["b.png", "a_(0.9).png", "C.png", "reset.png", "10.png", "2.png"]);

    // Act
    let set = load_split_folder(directory.path(), &ALL_HOTKEYS).result.unwrap();

    // Assert
    let names: Vec<&str> = set.splits.iter().map(|image| image.filename.as_str()).collect();
    assert_eq!(names, ["10.png", "2.png", "c.png", "a_(0.9).png", "b.png"]);
}

#[test]
fn grouped_split_images_are_in_number_then_name_order() {
    // Arrange
    let directory = folder(&["10_a.png", "2_b.png", "02_c.png", "1.png", "reset.png"]);

    // Act
    let set = load_split_folder(directory.path(), &GROUPED).result.unwrap();

    // Assert
    let names: Vec<&str> = set.splits.iter().map(|image| image.filename.as_str()).collect();
    assert_eq!((names, set.groups), (vec!["1.png", "02_c.png", "2_b.png", "10_a.png"], vec![0..1, 1..3, 3..4]));
}

#[test]
fn exclusion_images_go_after_the_other_images_of_their_split() {
    // Arrange: each exclusion image's name comes first
    let directory = folder(&[
        "1_a_{x}.png",
        "1_b.png",
        "2.png",
        "start_auto_splitter_(0.9)_{x}.png",
        "start_auto_splitter_2.png",
        "start_auto_splitter_3.png",
    ]);

    // Act
    let set = load_split_folder(directory.path(), &GROUPED).result.unwrap();

    // Assert
    let names = |images: &[SplitImage]| images.iter().map(|image| image.filename.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(&set.splits), set.groups, names(&set.start)),
        (
            vec!["1_b.png".to_owned(), "1_a_{x}.png".to_owned(), "2.png".to_owned()],
            vec![0..2, 2..3],
            vec![
                "start_auto_splitter_2.png".to_owned(),
                "start_auto_splitter_3.png".to_owned(),
                "start_auto_splitter_(0.9)_{x}.png".to_owned()
            ]
        )
    );
}

#[test]
fn ungrouped_split_images_are_one_per_split() {
    // Arrange
    let directory = folder(&["1_a.png", "1_b.png"]);

    // Act
    let set = load_split_folder(directory.path(), &ALL_HOTKEYS).result.unwrap();

    // Assert
    assert_eq!(set.groups, [0..1, 1..2]);
}

#[test]
fn non_png_files_are_left_out_and_listed() {
    // Arrange
    let directory = folder(&["1.png", "2.jpg", "3.png", "notes", "ocr.txt"]);

    // Act
    let load = load_split_folder(directory.path(), &ALL_HOTKEYS);

    // Assert
    let names: Vec<&str> = load.result.as_ref().unwrap().splits.iter().map(|image| image.filename.as_str()).collect();
    assert_eq!(names, ["1.png", "3.png"]);
    assert!(load.load_errors.is_empty());
    let ignored = ["2.jpg", "notes", "ocr.txt"].map(|name| directory.path().join(name));
    assert_eq!(load.ignored_files, ignored);
}

#[test]
fn ignored_files_are_listed_in_one_message() {
    // Arrange
    let directory = folder(&["1.png", "2.jpg", "notes"]);

    // Act
    let message = load_split_folder(directory.path(), &ALL_HOTKEYS).ignored_files_message();

    // Assert
    assert_eq!(
        message.as_deref(),
        Some(
            "These files aren't PNG split images and will be ignored:
2.jpg
notes"
        )
    );
}

#[test]
fn no_message_without_ignored_files() {
    // Arrange
    let directory = folder(&["1.png"]);

    // Act
    let message = load_split_folder(directory.path(), &ALL_HOTKEYS).ignored_files_message();

    // Assert
    assert_eq!(message, None);
}

#[test_case(true => Some(ValidationError::NoSplitHotkey); "needs a split hotkey")]
#[test_case(false => None; "a timer told without hotkeys needs none")]
fn starting_without_a_split_hotkey(hotkeys_needed: bool) -> Option<ValidationError> {
    // Arrange
    let directory = folder(&["1.png"]);
    let profile =
        UserProfile { split_image_directory: directory.path().to_string_lossy().into(), ..UserProfile::default() };

    // Act
    let result = load_profile_folder_to_start(&profile, hotkeys_needed).result;

    // Assert, with the expected value checked by test_case
    result.err()
}

#[test]
fn ignored_filename_values_are_reported_without_failing_the_folder() {
    // Arrange
    let directory = folder(&["1_(1.5).png"]);

    // Act
    let load = load_split_folder(directory.path(), &ALL_HOTKEYS);

    // Assert
    let expected = LoadWarning {
        path: directory.path().join("1_(1.5).png"),
        warning: FilenameWarning::OutOfRange { setting: Setting::Threshold, value: "1.5".into() },
    };
    assert_eq!((load.result.is_ok(), load.warnings), (true, vec![expected]));
}

#[test]
fn start_and_reset_images_are_in_file_name_order() {
    // Arrange
    let directory = folder(&[
        "1.png",
        "reset_(0.9).png",
        "reset_2_(0.95).png",
        "start_auto_splitter_2.png",
        "start_auto_splitter.png",
    ]);

    // Act
    let set = load_split_folder(directory.path(), &GROUPED).result.unwrap();

    // Assert
    let names = |images: &[SplitImage]| images.iter().map(|image| image.filename.clone()).collect::<Vec<_>>();
    assert_eq!(
        (names(&set.start), names(&set.reset), set.splits.len()),
        (
            vec!["start_auto_splitter.png".to_owned(), "start_auto_splitter_2.png".to_owned()],
            vec!["reset_(0.9).png".to_owned(), "reset_2_(0.95).png".to_owned()],
            1
        )
    );
}

#[test_case(10 => vec![FilenameWarning::FadeTooShortForFps { fade_time: 200, fps_limit: 10 }]; "compared every 100 ms")]
#[test_case(20 => Vec::<FilenameWarning>::new(); "the lowest FPS limit Settings has")]
fn fade_images_too_short_for_the_fps_limit_are_warned_about(fps_limit: i64) -> Vec<FilenameWarning> {
    // Arrange: a 200 ms fade, which needs about 3 comparisons
    let directory = folder(&["1_fade_~200~_{f}.png"]);
    let profile = UserProfile {
        split_image_directory: directory.path().to_string_lossy().into(),
        fps_limit,
        ..UserProfile::default()
    };

    // Act
    let warnings = load_profile_folder(&profile, false).warnings;

    // Assert, with the expected value checked by test_case
    warnings.into_iter().map(|warning| warning.warning).collect()
}

/// The file names of the group of `opened` in `directory`.
fn group_in(directory: &TempDir, opened: &str) -> Vec<String> {
    let group = group_paths(&directory.path().join(opened));
    group.iter().map(|path| path.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

/// The group of `opened` in a [`folder`] of `names`.
fn group_of(names: &[&str], opened: &str) -> Vec<String> {
    group_in(&folder(names), opened)
}

const FOLDER: &[&str] = &[
    "01_a.png",
    "1_b.png",
    "1_c.txt",
    "10_d.png",
    "2_e.png",
    "start_auto_splitter.png",
    "start_auto_splitter_2.png",
    "reset.png",
    "split.png",
];

#[test_case("1_b.png" => vec!["01_a.png", "1_b.png"]; "the same number with or without leading zeros")]
#[test_case("2_e.png" => vec!["2_e.png"]; "a number no other image has")]
#[test_case("start_auto_splitter_2.png" => vec!["start_auto_splitter.png", "start_auto_splitter_2.png"]; "start images")]
#[test_case("split.png" => vec!["split.png"]; "a split image without a number")]
fn group_paths_finds_the_images_of_the_split(opened: &str) -> Vec<String> {
    group_of(FOLDER, opened)
}

#[test]
fn group_paths_is_only_the_image_when_a_run_could_not_compare_the_group() {
    // Arrange: one more than a run compares for one split, next to a group it can compare
    let names = ["1_a.png", "1_b.png", "1_c.png", "1_d.png", "1_e.png", "2_a.png", "2_b.png"];

    // Act
    let groups = (group_of(&names, "1_c.png"), group_of(&names, "2_a.png"));

    // Assert
    assert_eq!(groups, (vec!["1_c.png".to_owned()], vec!["2_a.png".to_owned(), "2_b.png".to_owned()]));
}

#[test]
fn group_paths_puts_exclusion_images_last_like_a_run() {
    // Act
    let group = group_of(&["1_a_{x}.png", "1_b.png", "1_c.png"], "1_c.png");

    // Assert
    assert_eq!(group, ["1_b.png", "1_c.png", "1_a_{x}.png"]);
}

#[test]
fn group_paths_goes_by_what_a_file_is_like_a_folder_load() {
    // Arrange: a PNG without the extension, and a file named like a PNG that isn't one
    let directory = folder(&["1_a.png"]);
    let png = std::fs::read(directory.path().join("1_a.png")).unwrap();
    std::fs::write(directory.path().join("1_b"), png).unwrap();
    std::fs::write(directory.path().join("1_c.png"), b"not an image").unwrap();

    // Act
    let group = group_in(&directory, "1_a.png");

    // Assert
    assert_eq!(group, ["1_a.png", "1_b"]);
}
