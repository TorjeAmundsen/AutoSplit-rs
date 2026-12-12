//! Reading and validating a split image folder, matching AutoSplit's `split_parser.py`.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::filename::{
    EXCLUDE_FLAG, FADE_COMPARISONS, FilenameWarning, RESET_KEYWORD, START_KEYWORD, flags_from_filename, number_prefix,
};
use crate::image::BgraImage;
use crate::profile::UserProfile;
use crate::split_image::{self, ImageType, LoadError, LoadWarning, SplitImage};

/// The images of a valid split image folder.
#[derive(Clone, Debug, Default)]
pub struct SplitSet {
    /// In file name order. Any of them starts the run. Up to [`MAX_GROUP_SIZE`] when the profile
    /// groups split images by number, else at most one.
    pub start: Vec<SplitImage>,
    /// In file name order. Any of them resets the run. As many as the start images can be.
    pub reset: Vec<SplitImage>,
    /// In file name order, or by number then name when grouped.
    pub splits: Vec<SplitImage>,
    /// Ranges of `splits` compared for the same split. One image each, unless the profile
    /// groups split images by number.
    pub groups: Vec<Range<usize>>,
}

/// How many split images can be compared for the same split, and how many start and reset
/// images a folder can have when they're grouped.
pub const MAX_GROUP_SIZE: usize = 4;

/// How many splits a run can have with every loop counted, so a typo like `@1000000000@` is an
/// error instead of running out of memory.
pub const MAX_RUN_SPLITS: i64 = 100_000;

/// What validation needs to know besides the images.
#[derive(Clone, Copy, Debug, Default)]
pub struct ValidationContext {
    pub split_hotkey_set: bool,
    pub reset_hotkey_set: bool,
    pub pause_hotkey_set: bool,
    /// The timer only gets commands through hotkeys. LiveSplit, LiveSplit One and Molok don't need
    /// them.
    pub hotkeys_needed: bool,
    /// Split images that start with the same number are compared for the same split.
    pub group_split_images: bool,
}

impl ValidationContext {
    pub fn from_profile(profile: &UserProfile, hotkeys_needed: bool) -> Self {
        Self {
            split_hotkey_set: !profile.split_hotkey.is_empty(),
            reset_hotkey_set: !profile.reset_hotkey.is_empty(),
            pause_hotkey_set: !profile.pause_hotkey.is_empty(),
            hotkeys_needed,
            group_split_images: profile.group_split_images,
        }
    }
}

/// Why a folder can't be used.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ValidationError {
    #[error("No split hotkey is set, so the timer can't be started.")]
    NoSplitHotkey,
    #[error("No split image folder is selected.")]
    NoSplitImageDirectory,
    #[error("The split image folder '{}' doesn't exist or can't be read.", .0.display())]
    InvalidDirectory(PathBuf),
    #[error("The split image folder has no split images.")]
    NoSplitImage,
    #[error("The folder has a start image, but no split hotkey is set to start the timer with.")]
    StartWithoutSplitHotkey,
    #[error("The folder has a reset image, but no reset hotkey is set.")]
    ResetWithoutResetHotkey,
    #[error(transparent)]
    InvalidImage(LoadError),
    #[error("'{0}' has the pause flag {{p}}, but no pause hotkey is set.")]
    PauseWithoutPauseHotkey(String),
    #[error(
        "There can only be one image with the keyword '{0}', unless Compare images with the same number for one split is turned on in Settings."
    )]
    MultipleKeywordImages(&'static str),
    #[error("More than {MAX_GROUP_SIZE} images have the keyword '{0}'. Up to {MAX_GROUP_SIZE} can be compared.")]
    TooManyKeywordImages(&'static str),
    #[error("'{0}' doesn't start with a number. Grouping split images by number needs one on every split image.")]
    NoNumberPrefix(String),
    #[error(
        "More than {MAX_GROUP_SIZE} split images start with the number {0}. Up to {MAX_GROUP_SIZE} can be compared for the same split."
    )]
    GroupTooLarge(String),
    #[error(
        "The split images that start with the number {0} have different loop counts. Images compared for the same split need the same @loops@."
    )]
    GroupLoopsDiffer(String),
    #[error(
        "'{0}' is an exclusion image, with {{x}}, which blocks the images compared for the same split. That needs Compare images with the same number for one split turned on in Settings."
    )]
    ExclusionNeedsGrouping(String),
    #[error(
        "The split images that start with the number {0} are all exclusion images, with {{x}}. A split needs an image without it, which the exclusion images block. Remove {{x}} from one, or add an image with that number without it."
    )]
    OnlyExclusionImages(String),
    #[error(
        "The images with the keyword '{0}' are all exclusion images, with {{x}}. One needs to be without it, which the exclusion images block. Remove {{x}} from one, or add an image with that keyword without it."
    )]
    OnlyExclusionKeywordImages(&'static str),
    #[error(
        "With their @loops@, the split images make {0} splits. A run can have up to {MAX_RUN_SPLITS}, so a loop count is probably mistyped."
    )]
    TooManySplits(i64),
}

/// The outcome of loading a folder. Load errors are reported even when the folder is valid,
/// the way AutoSplit shows a message box per broken file while parsing.
#[derive(Debug)]
pub struct FolderLoad {
    pub result: Result<SplitSet, ValidationError>,
    pub load_errors: Vec<LoadError>,
    /// Files that aren't PNG split images. They're left out of the folder.
    pub ignored_files: Vec<PathBuf>,
    /// Filename values that are ignored. They don't stop the folder from being used.
    pub warnings: Vec<LoadWarning>,
}

impl FolderLoad {
    fn failed(error: ValidationError) -> Self {
        Self { result: Err(error), load_errors: Vec::new(), ignored_files: Vec::new(), warnings: Vec::new() }
    }

    /// One message listing every ignored file, if there are any.
    pub fn ignored_files_message(&self) -> Option<String> {
        if self.ignored_files.is_empty() {
            return None;
        }
        let names: Vec<String> = self.ignored_files.iter().map(|path| split_image::file_name(path)).collect();
        Some(format!("These files aren't PNG split images and will be ignored:\n{}", names.join("\n")))
    }
}

/// Loads the profile's folder, e.g. to look for the start image.
pub fn load_profile_folder(profile: &UserProfile, hotkeys_needed: bool) -> FolderLoad {
    let mut load = load_split_folder(
        Path::new(&profile.split_image_directory),
        &ValidationContext::from_profile(profile, hotkeys_needed),
    );
    // A fade needs a few comparisons to tell it from a cut
    if let Ok(set) = &load.result {
        let fps_limit = profile.fps_limit.max(1);
        let images = set.start.iter().chain(&set.reset).chain(&set.splits);
        for image in
            images.filter(|image| image.is_fade() && image.fade_time_ms() * fps_limit < FADE_COMPARISONS * 1000)
        {
            let warning = FilenameWarning::FadeTooShortForFps { fade_time: image.fade_time_ms(), fps_limit };
            load.warnings.push(LoadWarning { path: image.path.clone(), warning });
        }
    }
    load
}

/// Loads the profile's folder to start a run, which also needs a split hotkey when the timer
/// only gets hotkeys (the start of AutoSplit's `__auto_splitter`).
pub fn load_profile_folder_to_start(profile: &UserProfile, hotkeys_needed: bool) -> FolderLoad {
    if profile.split_hotkey.is_empty() && hotkeys_needed {
        return FolderLoad::failed(ValidationError::NoSplitHotkey);
    }
    load_profile_folder(profile, hotkeys_needed)
}

/// `validate_before_parsing` (minus the capture region check) and `parse_and_validate_images`.
pub fn load_split_folder(directory: &Path, context: &ValidationContext) -> FolderLoad {
    if directory.as_os_str().is_empty() {
        return FolderLoad::failed(ValidationError::NoSplitImageDirectory);
    }
    let Some(paths) = user_files(directory) else {
        return FolderLoad::failed(ValidationError::InvalidDirectory(directory.to_owned()));
    };

    let (ignored, mut images): (Vec<SplitImage>, Vec<SplitImage>) = paths
        .iter()
        .map(|path| SplitImage::load(path))
        .partition(|image| matches!(image.load_error(), Some(LoadError::NotPng(_) | LoadError::OcrUnsupported(_))));
    let ignored_files = ignored.into_iter().map(|image| image.path).collect();
    let load_errors = images.iter().filter_map(|image| image.load_error().cloned()).collect();
    let warnings = images
        .iter()
        .flat_map(|image| {
            image.warnings.iter().map(|warning| LoadWarning { path: image.path.clone(), warning: warning.clone() })
        })
        .collect();

    let mut take = |image_type| {
        let (taken, rest) = std::mem::take(&mut images).into_iter().partition(|image| image.image_type == image_type);
        images = rest;
        taken
    };
    let start = take(ImageType::Start);
    let reset = take(ImageType::Reset);
    let set = SplitSet { start, reset, splits: images, groups: Vec::new() };
    FolderLoad { result: validate(set, context), load_errors, ignored_files, warnings }
}

fn validate(mut set: SplitSet, context: &ValidationContext) -> Result<SplitSet, ValidationError> {
    if set.splits.is_empty() {
        return Err(ValidationError::NoSplitImage);
    }
    if let Some(error) = set.start.iter().chain(&set.reset).find_map(SplitImage::load_error) {
        return Err(ValidationError::InvalidImage(error.clone()));
    }
    let mut all = set.start.iter().chain(&set.reset).chain(&set.splits);
    if !context.group_split_images
        && let Some(image) = all.find(|image| image.is_exclusion())
    {
        return Err(ValidationError::ExclusionNeedsGrouping(image.display_name()));
    }
    for (images, keyword) in [(&mut set.start, START_KEYWORD), (&mut set.reset, RESET_KEYWORD)] {
        if images.len() > 1 && !context.group_split_images {
            return Err(ValidationError::MultipleKeywordImages(keyword));
        }
        if images.len() > MAX_GROUP_SIZE {
            return Err(ValidationError::TooManyKeywordImages(keyword));
        }
        if !images.is_empty() && images.iter().all(SplitImage::is_exclusion) {
            return Err(ValidationError::OnlyExclusionKeywordImages(keyword));
        }
        // Stable, so the others stay in name order
        images.sort_by_key(SplitImage::is_exclusion);
    }
    if !set.start.is_empty() && !context.split_hotkey_set && context.hotkeys_needed {
        return Err(ValidationError::StartWithoutSplitHotkey);
    }
    if !set.reset.is_empty() && !context.reset_hotkey_set && context.hotkeys_needed {
        return Err(ValidationError::ResetWithoutResetHotkey);
    }
    for image in &set.splits {
        if let Some(error) = image.load_error() {
            return Err(ValidationError::InvalidImage(error.clone()));
        }
        if !context.pause_hotkey_set && image.is_pause() && context.hotkeys_needed {
            return Err(ValidationError::PauseWithoutPauseHotkey(image.filename.clone()));
        }
    }
    set.groups = group_splits(&mut set.splits, context.group_split_images)?;
    // Images in a group have the same loop count
    let splits = set.groups.iter().fold(0_i64, |total, group| total.saturating_add(set.splits[group.start].loops));
    if splits > MAX_RUN_SPLITS {
        return Err(ValidationError::TooManySplits(splits));
    }
    Ok(set)
}

/// The ranges of `splits` compared for the same split. Grouping by number sorts `splits` by
/// number, then name: "1_a.png" and "01_b.png" are both 1. A group's exclusion images go after
/// its other images, so the first image of every group is one that can split.
fn group_splits(splits: &mut [SplitImage], by_number: bool) -> Result<Vec<Range<usize>>, ValidationError> {
    if !by_number {
        return Ok((0..splits.len()).map(|index| index..index + 1).collect());
    }
    if let Some(image) = splits.iter().find(|image| number_prefix(&image.filename).is_none()) {
        return Err(ValidationError::NoNumberPrefix(image.filename.clone()));
    }
    fn digits(image: &SplitImage) -> &str {
        number_prefix(&image.filename).unwrap_or_default()
    }
    fn number(image: &SplitImage) -> (usize, &str) {
        let significant = significant_number(&image.filename).unwrap_or_default();
        (significant.len(), significant)
    }
    // Stable, so images with the same number stay in name order
    splits.sort_by(|a, b| (number(a), a.is_exclusion()).cmp(&(number(b), b.is_exclusion())));

    let mut groups = Vec::new();
    for group in splits.chunk_by(|a, b| number(a) == number(b)) {
        let first = &group[0];
        if group.len() > MAX_GROUP_SIZE {
            return Err(ValidationError::GroupTooLarge(digits(first).to_owned()));
        }
        if first.is_exclusion() {
            return Err(ValidationError::OnlyExclusionImages(digits(first).to_owned()));
        }
        // An exclusion image never splits, so its loops don't count
        if group.iter().any(|image| !image.is_exclusion() && image.loops != first.loops) {
            return Err(ValidationError::GroupLoopsDiffer(digits(first).to_owned()));
        }
        let start = groups.last().map_or(0, |previous: &Range<usize>| previous.end);
        groups.push(start..start + group.len());
    }
    Ok(groups)
}

/// A split image's number without its leading zeros, which images compared for one split share:
/// "1_a.png" and "01_b.png" are both "1". `None` without a number.
fn significant_number(filename: &str) -> Option<&str> {
    number_prefix(filename).map(|digits| digits.trim_start_matches('0'))
}

/// The images compared together with the image at `path` in a run that compares images with the
/// same number for one split, in the order they're compared, with `path` among them: the images in
/// its folder with its number, or the other start or reset images. Like a folder load, files that
/// aren't PNG images inside are left out, whatever their extension. Only `path` when there are no
/// others or more than a run can compare, or for a split image without a number.
pub fn group_paths(path: &Path) -> Vec<PathBuf> {
    let alone = vec![path.to_owned()];
    let (Some(folder), Some(name)) = (path.parent(), lowercase_name(path)) else { return alone };
    let image_type = ImageType::from_filename(&name);
    let number = significant_number(&name);
    if image_type == ImageType::Split && number.is_none() {
        return alone;
    }
    let in_group = |other: &Path| {
        let Some(other_name) = lowercase_name(other) else { return false };
        let other_type = ImageType::from_filename(&other_name);
        other_type == image_type
            && (image_type != ImageType::Split || significant_number(&other_name) == number)
            && reads_as_png(other)
    };
    let mut group: Vec<PathBuf> =
        user_files(folder).unwrap_or_default().into_iter().filter(|other| in_group(other)).collect();
    if group.len() > MAX_GROUP_SIZE || !group.iter().any(|other| other == path) {
        return alone;
    }
    // Exclusion images last, like a run compares them. Stable, so the others stay in name order.
    group.sort_by_key(|other| lowercase_name(other).is_some_and(|name| flags_from_filename(&name) & EXCLUDE_FLAG != 0));
    group
}

/// A file's name in lowercase, the way [`SplitImage::load`] reads it.
fn lowercase_name(path: &Path) -> Option<String> {
    path.file_name().map(|name| name.to_string_lossy().to_lowercase())
}

/// Whether a folder load would read the file as a split image: it isn't a text file and doesn't
/// start like another kind of file. A file that can't be read is kept, which a folder load
/// refuses, so the tester says why too.
pub fn reads_as_png(path: &Path) -> bool {
    use std::io::Read;
    if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("txt")) {
        return false;
    }
    let mut header = [0; 8];
    match std::fs::File::open(path).and_then(|mut file| file.read_exact(&mut header)) {
        Ok(()) => BgraImage::is_png(&header),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => false,
        Err(_) => true,
    }
}

/// Files in the folder, sorted by name. Hidden files, system files and folders are skipped.
pub fn user_files(directory: &Path) -> Option<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| is_user_file(path))
        .collect();
    paths.sort();
    Some(paths)
}

fn is_user_file(path: &Path) -> bool {
    let hidden_name = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'));
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    !(metadata.is_dir() || hidden_name || hidden_by_system(&metadata))
}

/// Whether the system marks the file hidden: Windows' hidden and system attributes.
#[cfg(windows)]
fn hidden_by_system(metadata: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    metadata.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
}

/// Whether the system marks the file hidden: macOS's hidden flag, like `chflags hidden` sets.
#[cfg(target_os = "macos")]
fn hidden_by_system(metadata: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const UF_HIDDEN: u32 = 0x8000;
    metadata.st_flags() & UF_HIDDEN != 0
}

/// Linux has no hidden mark besides the leading dot, which is checked by name.
#[cfg(not(any(windows, target_os = "macos")))]
fn hidden_by_system(_: &std::fs::Metadata) -> bool {
    false
}
