//! Split image presets (`preset.toml`): the masks and settings of a category's split images,
//! which turn screenshots into split images named the way AutoSplit reads them. And the splits
//! library (`splits.toml`), ready-made splits to put in presets.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::compare::ComparisonMethod;
use crate::filename::{DEFAULT_FADE_TIME, RESET_KEYWORD, START_KEYWORD, SplitSpec, build_filename};
use crate::image::BgraImage;
use crate::split_image::SplitDefaults;

/// The file a preset folder has its preset in.
pub const PRESET_FILE: &str = "preset.toml";
/// The file a splits library folder has its splits in.
pub const LIBRARY_FILE: &str = "splits.toml";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub game: String,
    #[serde(rename = "split")]
    pub splits: Vec<PresetSplit>,
}

/// One split image of a preset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PresetSplit {
    /// `reset` and `start_auto_splitter` make the reset and start images. A preset can have up
    /// to [`MAX_GROUP_SIZE`](crate::split_folder::MAX_GROUP_SIZE) of each, which the split image folder compares like a group.
    pub name: String,
    /// Compared for the same split as the split before it, so its split image gets that split's
    /// number. Needs the profile to group split images by number. Only for splits that aren't
    /// reset or start images, after one that isn't either.
    #[serde(default, skip_serializing_if = "is_default")]
    pub with_previous: bool,
    /// Off unless the runner turns it on, for a split some runners split on and most don't.
    /// Only for a split the runner can turn on or off, see [`Preset::toggleable`].
    #[serde(default, skip_serializing_if = "is_default")]
    pub off: bool,
    /// The mask's PNG, relative to the preset's folder. Where its alpha is 255, the screenshot is
    /// kept, or a fade split's color. A fade split without one is the whole screen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mask: String,
    /// A screenshot of the split's screen, a PNG relative to the preset's folder, which its split
    /// image is made from without a grab. For consoles whose picture is the same for everyone,
    /// like ones with only a digital output. A fade split doesn't use one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub screenshot: String,
    /// `#rrggbb`: the color a fade split splits on a fade to, instead of a screenshot. Kept as
    /// written, which can be wrong while it's being typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade: Option<String>,
    /// How long a fade split's fade takes, in milliseconds. Always written for fade splits, so a
    /// later default doesn't change them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_time: Option<u32>,
    /// How a screenshot split is compared, `^n^`. Without one, L2 Norm, which presets were made
    /// for. Fade splits always compare by color, so theirs is ignored.
    #[serde(default, skip_serializing_if = "is_default")]
    pub comparison_method: ComparisonMethod,
    /// While editing, what switching between a screenshot and a fade brings back. Never saved.
    #[serde(skip)]
    pub remembered: Remembered,
    /// Without one, the profile's default similarity threshold applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    /// Seconds. Without one, the profile's default pause time applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<f64>,
    /// Milliseconds. Without one, the profile's default delay time applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<u32>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub dummy: bool,
    /// Splits once the similarity drops back below the threshold, `{b}`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub below: bool,
    /// An exclusion image, `{x}`: it never acts, and blocks the splits compared together with it
    /// while it matches. Dummy and below don't apply to it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub exclude: bool,
    /// A savestate for a practice tool that loads them on the console, like gz for Ocarina of
    /// Time, relative to the preset's folder, to get to the split's screen for its screenshot.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub savestate: String,
    /// How to use the savestate.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
}

/// What a split being edited had before it switched between a screenshot and a fade, so
/// switching back brings it back. It isn't part of what the split is: splits that differ only in
/// it are the same, so switching there and back is no change.
#[derive(Clone, Debug, Default)]
pub struct Remembered {
    /// The threshold before it became a fade split.
    pub threshold: Option<Option<f64>>,
    /// The color and fade time before it became a screenshot split.
    pub fade: Option<(String, Option<u32>)>,
}

impl PartialEq for Remembered {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The splits a runner turned on or off in a preset, by name, where that differs from the
/// preset's [`PresetSplit::off`]. Names the preset doesn't have, or has only on splits that can't
/// be turned on or off, are ignored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitChoice {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

/// A file a split has in its preset's folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SplitFile {
    Mask,
    Savestate,
    Screenshot,
}

impl SplitFile {
    /// Every kind, in the order everything that goes through a split's files takes them.
    pub const ALL: [Self; 3] = [Self::Mask, Self::Savestate, Self::Screenshot];

    /// The kinds a game's presets and its library share in its game folder, unlike masks.
    pub const SHARED: [Self; 2] = [Self::Screenshot, Self::Savestate];

    /// What it's called in messages.
    pub fn word(self) -> &'static str {
        match self {
            Self::Mask => "mask",
            Self::Savestate => "savestate",
            Self::Screenshot => "screenshot",
        }
    }

    /// The folder in a preset's folder that saving copies it into, or none for the preset's
    /// folder itself.
    pub fn folder(self) -> Option<&'static str> {
        match self {
            Self::Mask => None,
            Self::Savestate => Some(SAVESTATES_FOLDER),
            Self::Screenshot => Some(SCREENSHOTS_FOLDER),
        }
    }

    /// Whether it has to be a PNG image.
    pub fn is_png(self) -> bool {
        self != Self::Savestate
    }
}

/// Why `image` can't be a split's screenshot, or none when it can. A screenshot has no transparent
/// parts: one with them is a split image made already, which its mask would be applied to a
/// second time.
pub fn screenshot_problem(image: &BgraImage) -> Option<&'static str> {
    (!image.is_opaque()).then_some("it has transparent parts, like a split image made already")
}

impl PresetSplit {
    /// Its file of `kind`, as the preset writes it, or empty without one.
    pub fn file(&self, kind: SplitFile) -> &String {
        match kind {
            SplitFile::Mask => &self.mask,
            SplitFile::Savestate => &self.savestate,
            SplitFile::Screenshot => &self.screenshot,
        }
    }

    pub fn file_mut(&mut self, kind: SplitFile) -> &mut String {
        match kind {
            SplitFile::Mask => &mut self.mask,
            SplitFile::Savestate => &mut self.savestate,
            SplitFile::Screenshot => &mut self.screenshot,
        }
    }

    /// The files it has, in [`SplitFile::ALL`]'s order, without the kinds it has none of.
    pub fn files(&self) -> impl Iterator<Item = &String> {
        SplitFile::ALL.into_iter().map(|kind| self.file(kind)).filter(|path| !path.is_empty())
    }

    /// Whether it makes the reset or start image.
    pub fn is_keyword(&self) -> bool {
        self.name == RESET_KEYWORD || self.name == START_KEYWORD
    }

    /// Whether it splits on a fade to a color, `{f}`, instead of a screenshot.
    pub fn is_fade(&self) -> bool {
        self.fade.is_some()
    }

    /// A fade split's color, once it's written right.
    pub fn fade_color(&self) -> Option<[u8; 3]> {
        parse_color(self.fade.as_deref()?)
    }

    /// What the split image's file name says.
    pub fn spec(&self) -> SplitSpec<'_> {
        SplitSpec {
            name: &self.name,
            threshold: self.threshold,
            pause: self.pause,
            delay: self.delay,
            dummy: self.dummy,
            below: self.below,
            exclude: self.exclude,
            fade_time: self.is_fade().then(|| self.fade_time.unwrap_or(DEFAULT_FADE_TIME)),
            comparison_method: self.comparison_method,
        }
    }
}

impl Preset {
    /// Whether the folder its split images go in has to be read with split images grouped by
    /// number: it has splits compared together, or several reset or start images. Only the splits
    /// that are `enabled`, one for each split, count.
    pub fn needs_grouping(&self, enabled: &[bool]) -> bool {
        (0..self.splits.len())
            .filter(|&index| enabled[index])
            .any(|index| self.joins_previous(index) || self.keyword_place(index) > Some(1))
    }

    /// Whether split `index` is compared for the same split as the one before it: it asks to
    /// be, and can be.
    pub fn joins_previous(&self, index: usize) -> bool {
        self.splits.get(index).is_some_and(|split| split.with_previous) && self.can_join_previous(index)
    }

    /// Whether split `index` can be compared for the same split as the one before it: neither
    /// it nor the one before is a reset or start image.
    pub fn can_join_previous(&self, index: usize) -> bool {
        let Some(split) = self.splits.get(index) else { return false };
        let previous = index.checked_sub(1).and_then(|previous| self.splits.get(previous));
        !split.is_keyword() && previous.is_some_and(|previous| !previous.is_keyword())
    }

    /// Which reset or start image of its kind split `index` is, from 1, or `None` for a split
    /// that's neither.
    pub fn keyword_place(&self, index: usize) -> Option<usize> {
        let split = self.splits.get(index).filter(|split| split.is_keyword())?;
        Some(self.splits[..=index].iter().filter(|other| other.name == split.name).count())
    }

    /// Each split's number: its place in the list, where a split compared with the one before it
    /// has that one's number, and the second reset or start image and on the first one's. With the count of
    /// numbers, which sets how many digits they get.
    pub fn numbers(&self) -> (Vec<usize>, usize) {
        let mut numbers = Vec::with_capacity(self.splits.len());
        let mut next = 0;
        for (index, split) in self.splits.iter().enumerate() {
            let first_of_kind = || self.splits.iter().position(|other| other.name == split.name);
            let number = match self.keyword_place(index) {
                _ if self.joins_previous(index) => next - 1,
                Some(place) if place > 1 => first_of_kind().map_or(next, |first| numbers[first]),
                _ => {
                    next += 1;
                    next - 1
                }
            };
            numbers.push(number);
        }
        (numbers, next)
    }

    /// The file names of the preset's split images, in order. With the profile's `defaults`,
    /// see [`build_filename`]. A second reset or start image and on get their place after the
    /// keyword, like `reset_2_(0.95).png`, since they'd have the same name otherwise.
    pub fn file_names(&self, defaults: Option<&SplitDefaults>) -> Vec<String> {
        let (numbers, count) = self.numbers();
        (self.splits.iter().enumerate())
            .map(|(index, split)| {
                let name = build_filename(&split.spec(), numbers[index], count, defaults);
                match self.keyword_place(index) {
                    Some(place) if place > 1 => {
                        let rest = &name[split.name.len()..];
                        format!("{}_{place}{rest}", split.name)
                    }
                    _ => name,
                }
            })
            .collect()
    }

    /// The savestates to copy for the practice tool, each with its split and the name it's copied
    /// as: the split's number and name like its split image, `_SEE_INSTRUCTIONS` when it has
    /// instructions, and the savestate's extension, and the place of a reset or start image past
    /// the first. Splits compared together share a number, so they need their own names: the
    /// editor doesn't save a preset without, and Make Split Images does nothing with one until
    /// it's fixed. Only the splits that are `enabled`, one for each split, have theirs copied.
    pub fn savestate_copies(&self, enabled: &[bool]) -> Vec<(usize, &str, String)> {
        let (numbers, count) = self.numbers();
        let width = count.to_string().len();
        let name = |index: usize, split: &PresetSplit| {
            let extension = Path::new(&split.savestate).extension().map(|extension| extension.to_string_lossy());
            let see = if split.instructions.is_empty() { "" } else { "_SEE_INSTRUCTIONS" };
            let extension = extension.map_or(String::new(), |extension| format!(".{extension}"));
            let number = numbers[index];
            let place = match self.keyword_place(index) {
                Some(place) if place > 1 => format!("_{place}"),
                _ => String::new(),
            };
            format!("{number:0width$}_{}{place}{see}{extension}", split.name)
        };
        self.splits
            .iter()
            .enumerate()
            .filter(|&(index, split)| enabled[index] && !split.savestate.is_empty())
            .map(|(index, split)| (index, split.savestate.as_str(), name(index, split)))
            .collect()
    }

    /// The split above that `index` is compared together with and has the same name as, the way
    /// Windows compares file names: ignoring case, `Bär` like `BÄR`, and dots and spaces at the
    /// end, which it drops, `Boss.` like `Boss`. They'd share a number, so their split images and
    /// savestate copies would get the same name.
    pub fn same_name_in_group(&self, index: usize) -> Option<usize> {
        let plain = |name: &str| name.trim().trim_end_matches(['.', ' ']).to_lowercase();
        let name = plain(&self.splits.get(index)?.name);
        (self.group(index).start..index).find(|&other| plain(&self.splits[other].name) == name)
    }

    /// The splits compared together with split `index`, itself too, as the range of their
    /// indexes: from the split before the ones that join it, through the last that joins.
    pub fn group(&self, index: usize) -> std::ops::Range<usize> {
        let count = self.splits.len();
        if index >= count {
            return count..count;
        }
        let start = (0..=index).rev().find(|&first| !self.joins_previous(first)).unwrap_or(0);
        let end = (index + 1..count).find(|&next| !self.joins_previous(next)).unwrap_or(count);
        start..end
    }

    /// The split that stands for the splits compared together with split `index`: the first of
    /// them that isn't a dummy or an exclusion image, or `None` when all of them are.
    fn group_lead(&self, index: usize) -> Option<usize> {
        self.group(index).find(|&each| !self.splits[each].dummy && !self.splits[each].exclude)
    }

    /// The split that split `index` is on or off with, whether the runner can turn that one on or
    /// off or not: the one that stands for its group, see [`Preset::group_lead`], and for a group
    /// of dummies the next group's. `None` for a reset or start image, and for dummies with no
    /// split after them before a reset or start image or the end.
    pub fn decider(&self, index: usize) -> Option<usize> {
        let mut first = self.group(index).start;
        loop {
            if self.splits.get(first)?.is_keyword() {
                return None;
            }
            if let Some(lead) = self.group_lead(first) {
                return Some(lead);
            }
            first = self.group(first).end;
        }
    }

    /// The split whose being on or off split `index` follows, see [`Preset::decider`], or `None`
    /// for a split that's always on: a reset or start image, the final split, and the splits that
    /// go with it. The final split is the last that isn't a reset or start image or a dummy.
    pub fn leader(&self, index: usize) -> Option<usize> {
        let lead = self.decider(index)?;
        // Each group that isn't only dummies, by its first split
        let leads = |first: usize| {
            !self.splits[first].is_keyword() && !self.joins_previous(first) && self.group_lead(first).is_some()
        };
        let is_final = !(self.group(lead).end..self.splits.len()).any(leads);
        (!is_final).then_some(lead)
    }

    /// Whether the runner can turn split `index` on or off: it's no other split's follower and
    /// isn't always on, see [`Preset::leader`].
    pub fn toggleable(&self, index: usize) -> bool {
        self.leader(index) == Some(index)
    }

    /// Puts in `choice` that split `index`, with the splits that follow it, is `on`. Only what
    /// differs from the preset is kept. Nothing changes for a split that's always on.
    pub fn choose(&self, choice: &mut SplitChoice, index: usize, on: bool) {
        let Some(leader) = self.leader(index) else { return };
        let split = &self.splits[leader];
        choice.on.retain(|name| *name != split.name);
        choice.off.retain(|name| *name != split.name);
        // The preset has it on unless it's off by default
        if on == split.off {
            let names = if on { &mut choice.on } else { &mut choice.off };
            names.push(split.name.clone());
        }
    }

    /// Whether each split is on, with `choice` over the preset's own [`PresetSplit::off`].
    pub fn enabled(&self, choice: &SplitChoice) -> Vec<bool> {
        (0..self.splits.len())
            .map(|index| {
                let Some(leader) = self.leader(index) else { return true };
                let split = &self.splits[leader];
                let chosen = |names: &[String]| names.contains(&split.name);
                chosen(&choice.on) || (!chosen(&choice.off) && !split.off)
            })
            .collect()
    }

    /// What a profile keeps the runner's [`SplitChoice`] for this preset under: its game and name,
    /// like `The Legend of Zelda: Ocarina of Time/Any%`.
    pub fn choice_key(&self) -> String {
        format!("{}/{}", self.game, self.name)
    }

    /// The file name of a profile made for this preset: the game's initials, then the preset's
    /// name in lowercase words joined by `_`, like `tlozoot_no_wrong_warp.toml`.
    pub fn profile_file_name(&self) -> String {
        let initials: String = (self.game.split_whitespace())
            .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
            .flat_map(char::to_lowercase)
            .collect();
        let name = self.name.to_lowercase();
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
        let stem = match (initials.as_str(), words.join("_")) {
            ("", words) if words.is_empty() => "settings".to_owned(),
            ("", words) => words,
            (initials, words) if words.is_empty() => initials.to_owned(),
            (initials, words) => format!("{initials}_{words}"),
        };
        format!("{stem}.toml")
    }
}

/// The ready-made splits of a game. A key it doesn't have is an error, like in a preset: a
/// misspelled `game` would otherwise leave it without one, which no preset is for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitLibrary {
    pub game: String,
    #[serde(rename = "split")]
    pub splits: Vec<LibrarySplit>,
}

/// A ready-made split, with what it's for and a screenshot it's made for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LibrarySplit {
    #[serde(flatten)]
    pub split: PresetSplit,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// A screenshot the mask fits, relative to the library's folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_image: String,
    /// The next image of the ready-made split above, like the boss's flash after a dummy for its
    /// intro text. They're imported together, in order.
    #[serde(default, skip_serializing_if = "is_default")]
    pub then: bool,
}

/// The keys a preset's `[[split]]` table can have, which are [`PresetSplit`]'s fields.
pub const SPLIT_KEYS: &[&str] = &[
    "name",
    "with_previous",
    "off",
    "mask",
    "screenshot",
    "fade",
    "fade_time",
    "comparison_method",
    "threshold",
    "pause",
    "delay",
    "dummy",
    "below",
    "exclude",
    "savestate",
    "instructions",
];

/// The keys a splits library's `[[split]]` table can have besides [`SPLIT_KEYS`].
const LIBRARY_SPLIT_KEYS: &[&str] = &["description", "base_image", "then"];

/// `#rrggbb` as RGB, in either case. The `#` is needed.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    // Only hex digits: `from_str_radix` would take a `+` too
    let hex =
        text.trim().strip_prefix('#').filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum PresetError {
    #[error("'{}' couldn't be read: {reason}", .path.display())]
    Unreadable { path: PathBuf, reason: String },
    #[error("'{}' isn't a valid {}: {reason}", .path.display(), kind_of(.path))]
    Invalid { path: PathBuf, reason: String },
    #[error("'{}' isn't a {}: it has no [[split]] tables.", .path.display(), kind_of(.path))]
    NotAPreset { path: PathBuf },
    #[error("'{}' couldn't be written: {reason}", .path.display())]
    Unwritable { path: PathBuf, reason: String },
}

/// What a file of splits is called in its errors: a split library's `splits.toml`, or a preset.
fn kind_of(path: &Path) -> &'static str {
    if path.file_name().is_some_and(|name| name == LIBRARY_FILE) { "split library" } else { "split image preset" }
}

/// A preset and the folder its splits' files are in.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedPreset {
    pub folder: PathBuf,
    pub preset: Preset,
}

impl LoadedPreset {
    /// A path in the preset, like a mask or savestate.
    pub fn file(&self, relative: &str) -> PathBuf {
        self.folder.join(relative)
    }
}

/// A splits library and the folder its masks and base images are in.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedLibrary {
    pub folder: PathBuf,
    pub library: SplitLibrary,
}

/// Reads TOML with `[[split]]` tables, which presets and libraries have and profiles don't. A
/// split's key that isn't in `split_keys` is an error, like a misspelled `treshold`: it would
/// otherwise be left out without a word, and gone from the file once the preset is saved.
fn parse_with_splits<T: serde::de::DeserializeOwned>(
    text: &str,
    path: &Path,
    split_keys: &[&[&str]],
) -> Result<T, PresetError> {
    let invalid = |reason: String| PresetError::Invalid { path: path.to_owned(), reason };
    let table: toml::Table = text.parse().map_err(|error: toml::de::Error| invalid(error.message().to_owned()))?;
    let Some(splits) = table.get("split").and_then(toml::Value::as_array) else {
        return Err(PresetError::NotAPreset { path: path.to_owned() });
    };
    let known = |key: &str| split_keys.iter().any(|keys| keys.contains(&key));
    for (index, split) in splits.iter().enumerate() {
        let Some(split) = split.as_table() else { continue };
        if let Some(key) = split.keys().find(|key| !known(key)) {
            let name = split.get("name").and_then(toml::Value::as_str).unwrap_or_default();
            let keys = split_keys.concat().join(", ");
            return Err(invalid(format!("split {} ({name}) has `{key}`, which isn't one of {keys}", index + 1)));
        }
    }
    toml::from_str(text).map_err(|error| invalid(error.message().to_owned()))
}

fn read(path: &Path) -> Result<String, PresetError> {
    std::fs::read_to_string(path).map_err(|error| unreadable(path, error))
}

impl Preset {
    pub fn load(path: &Path) -> Result<Self, PresetError> {
        Self::parse(&read(path)?, path)
    }

    /// `path` is only for the errors.
    pub fn parse(text: &str, path: &Path) -> Result<Self, PresetError> {
        parse_with_splits(text, path, &[SPLIT_KEYS])
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).expect("presets always serialize")
    }
}

impl SplitLibrary {
    pub fn load(path: &Path) -> Result<Self, PresetError> {
        Self::parse(&read(path)?, path)
    }

    /// `path` is only for the errors.
    pub fn parse(text: &str, path: &Path) -> Result<Self, PresetError> {
        let library: Self = parse_with_splits(text, path, &[SPLIT_KEYS, LIBRARY_SPLIT_KEYS])?;
        if let Some(first) = library.splits.first().filter(|first| first.then) {
            let reason = format!("split 1 ({}) has `then`, but there's no split above it to follow", first.split.name);
            return Err(PresetError::Invalid { path: path.to_owned(), reason });
        }
        Ok(library)
    }

    /// The ready-made splits: each split with the ones that follow it with `then`.
    pub fn ready_made(&self) -> impl Iterator<Item = &[LibrarySplit]> {
        self.splits.chunk_by(|_, next| next.then)
    }
}

/// The folders in `directory`, by name, or none when it can't be read. Hidden folders are left
/// out, like what's left of a deleted preset.
fn subfolders(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else { return Vec::new() };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')))
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// The folders in `directory` that have `file`.
fn folders_with(directory: &Path, file: &str) -> Vec<PathBuf> {
    subfolders(directory).into_iter().filter(|path| path.join(file).is_file()).collect()
}

/// The preset folders in `presets`: in a folder of their game, or right in `presets`, as
/// presets were kept before they went in their game's folder.
fn preset_folders(presets: &Path) -> Vec<PathBuf> {
    (subfolders(presets).into_iter())
        .flat_map(
            |folder| {
                if folder.join(PRESET_FILE).is_file() { vec![folder] } else { folders_with(&folder, PRESET_FILE) }
            },
        )
        .collect()
}

/// Sorted by game, then name, ignoring case, like they're listed.
fn by_game_and_name(game: &str, name: &str) -> (String, String) {
    (game_key(game), name.to_lowercase())
}

/// What tells games apart: their names ignoring case and extra spaces, so
/// `the legend of zelda:  ocarina of time` is the same game as `The Legend of Zelda: Ocarina of
/// Time`, and their presets are listed together.
pub fn game_key(game: &str) -> String {
    game.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The presets in `directory`'s folders, sorted by game and name, and the ones that couldn't be
/// loaded.
pub fn load_presets(directory: &Path) -> (Vec<LoadedPreset>, Vec<PresetError>) {
    let mut presets = Vec::new();
    let mut errors = Vec::new();
    for folder in preset_folders(directory) {
        match Preset::load(&folder.join(PRESET_FILE)) {
            Ok(preset) => presets.push(LoadedPreset { folder, preset }),
            Err(error) => errors.push(error),
        }
    }
    presets.sort_by_key(|loaded| by_game_and_name(&loaded.preset.game, &loaded.preset.name));
    (presets, errors)
}

/// The splits libraries in `directory`'s folders, sorted by game, and the ones that couldn't be
/// loaded.
pub fn load_libraries(directory: &Path) -> (Vec<LoadedLibrary>, Vec<PresetError>) {
    let mut libraries = Vec::new();
    let mut errors = Vec::new();
    for folder in folders_with(directory, LIBRARY_FILE) {
        match SplitLibrary::load(&folder.join(LIBRARY_FILE)) {
            Ok(library) => libraries.push(LoadedLibrary { folder, library }),
            Err(error) => errors.push(error),
        }
    }
    libraries.sort_by_key(|loaded| loaded.library.game.to_lowercase());
    (libraries, errors)
}

/// The folder in a preset's folder that its savestates go in.
pub const SAVESTATES_FOLDER: &str = "savestates";

/// The folder in a preset's folder that its screenshots go in.
pub const SCREENSHOTS_FOLDER: &str = "screenshots";

/// The note in a preset's savestate folder that says not to copy them from there.
pub const SAVESTATE_NOTE_FILE: &str = "DO_NOT_COPY.txt";

pub(crate) const SAVESTATE_NOTE: &str = "Don't copy the savestates from this folder yourself.

Presets reuse savestates for several splits, and their file names aren't in the order of the splits.
Use Copy Savestates in Make Split Images instead. It copies each split's savestate, numbered and
named like its split image.
";

/// Windows' names for devices, which no file or folder can have, with any extension.
const RESERVED_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2",
    "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// `name` as a file or folder name that works on every system: words joined by `_`, without the
/// characters Windows doesn't allow, trailing dots or its device names. `fallback` when nothing's
/// left.
pub fn sanitize_file_name(name: &str, fallback: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .filter(|c| !r#"<>:"/\|?*"#.contains(*c) && !c.is_control())
        .collect();
    let trimmed = kept.trim_matches(|c| c == '_' || c == '.');
    if trimmed.is_empty() {
        return fallback.to_owned();
    }
    // Windows reads the part before the first dot as the device, so the mark goes there
    let (stem, rest) = trimmed.split_at(trimmed.find('.').unwrap_or(trimmed.len()));
    if RESERVED_NAMES.contains(&stem.to_lowercase().as_str()) { format!("{stem}_{rest}") } else { trimmed.to_owned() }
}

/// `file`, or `name (1).ext`, `name (2).ext` and so on when `taken` says it's in use.
pub fn unique_file_name(file: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(file) {
        return file.to_owned();
    }
    let path = Path::new(file);
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|extension| format!(".{}", extension.to_string_lossy())).unwrap_or_default();
    (1..).map(|n| format!("{stem} ({n}){extension}")).find(|name| !taken(name)).expect("some number is free")
}

/// `base`, then `base_2`, `base_3` and so on.
fn numbered(base: &str) -> impl Iterator<Item = String> + '_ {
    (1..).map(move |n| if n == 1 { base.to_owned() } else { format!("{base}_{n}") })
}

/// The names in `directory`, in lowercase, or none when it can't be read.
fn names_in(directory: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(directory) else { return Vec::new() };
    (entries.flatten())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .map(|name| (name.to_lowercase(), name))
        .collect()
}

/// A new folder in `directory` named like `name`, which doesn't exist yet, with a number when
/// the name is taken. Taken ignoring case, like on Windows and macOS, so a folder made on Linux
/// can be copied there. Never the name of a game folder's shared `screenshots` or `savestates`,
/// even before there is one.
pub(crate) fn new_folder(directory: &Path, name: &str, fallback: &str) -> PathBuf {
    let base = sanitize_file_name(name, fallback);
    let taken = names_in(directory);
    let shared = |folder: &str| [SCREENSHOTS_FOLDER, SAVESTATES_FOLDER].contains(&folder.to_lowercase().as_str());
    (numbered(&base))
        .find(|folder| !shared(folder) && !taken.iter().any(|(lower, _)| *lower == folder.to_lowercase()))
        .map(|folder| directory.join(folder))
        .expect("some number is free")
}

/// A new folder for a preset of `game` named `name`, which doesn't exist yet, in its game's
/// folder in `presets`, since games mostly have the same categories, like Any%.
pub fn new_preset_folder(presets: &Path, game: &str, name: &str) -> PathBuf {
    new_folder(&game_folder(presets, game), name, "Preset")
}

/// The game folder in `presets` that the preset folder `folder` is in, whose shared screenshots
/// and savestates it uses. None for a preset kept right in `presets` from before game folders,
/// which keeps its own.
pub fn shared_game_folder(presets: &Path, folder: &Path) -> Option<PathBuf> {
    folder.parent().filter(|parent| canonical(parent) != canonical(presets)).map(Path::to_owned)
}

/// Moves the preset folder `folder` into the folder of `game` in `presets`, and returns where it
/// is now: the same folder when it's in that one already. Its old game's folder goes when that
/// leaves it empty. Fails without changing anything when a file in it is open, as on Windows.
pub fn move_to_game_folder(presets: &Path, folder: &Path, game: &str) -> Result<PathBuf, PresetError> {
    let game_folder = game_folder(presets, game);
    let old_parent = folder.parent().unwrap_or(presets);
    if canonical(&game_folder) == canonical(old_parent) {
        return Ok(folder.to_owned());
    }
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target = new_folder(&game_folder, &name, "Preset");
    let made = !game_folder.exists();
    std::fs::create_dir_all(&game_folder).map_err(|error| unwritable(&game_folder, error))?;
    if let Err(error) = std::fs::rename(folder, &target) {
        if made {
            remove_empty_folder(&game_folder);
        }
        return Err(PresetError::Unwritable {
            path: folder.to_owned(),
            reason: format!("{error}. Close any program that has a file in it open, then try again"),
        });
    }
    // The presets folder still has the preset in it, so it's never the one that's empty
    remove_empty_folder(old_parent);
    Ok(target)
}

/// The folder in `presets` that `game`'s presets go in, named after the game, as it's spelled on
/// disk when it's there in another case or with other spaces in a row, which [`game_key`] takes
/// for the same game. Not a preset's own folder, kept right in `presets` from before game
/// folders, which gets a number instead.
pub fn game_folder(presets: &Path, game: &str) -> PathBuf {
    let base = sanitize_file_name(game, "No_game");
    let names = names_in(presets);
    // Like `game_key`: spaces in a row, which are a `_` each, are one
    let squeezed = |name: &str| name.split('_').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("_");
    for folder in numbered(&base) {
        let wanted = squeezed(&folder.to_lowercase());
        let existing = names.iter().find(|(lower, _)| squeezed(lower) == wanted);
        match existing {
            Some((_, name)) if presets.join(name).join(PRESET_FILE).exists() => continue,
            Some((_, name)) => return presets.join(name),
            None => return presets.join(folder),
        }
    }
    unreachable!("some number is free")
}

/// Files a system puts in folders by itself, which don't keep a folder from being empty:
/// macOS Finder's and Windows Explorer's.
const SYSTEM_FILES: [&str; 3] = [".ds_store", "thumbs.db", "desktop.ini"];

/// Removes `folder` when nothing's in it but [`SAVESTATE_NOTE_FILE`] and files a system puts
/// there by itself, like a savestate folder whose savestates went to the folders its game's
/// presets share.
fn remove_folder_left_empty(folder: &Path) {
    let note = SAVESTATE_NOTE_FILE.to_lowercase();
    let system = |lower: &str| SYSTEM_FILES.contains(&lower) || lower.starts_with("._");
    if names_in(folder).iter().all(|(lower, _)| *lower == note || system(lower)) {
        let _ = std::fs::remove_file(folder.join(SAVESTATE_NOTE_FILE));
        remove_empty_folder(folder);
    }
}

/// Removes `folder` when nothing's in it but files a system puts there by itself, like the
/// `.DS_Store` macOS writes into any folder opened in Finder.
pub(crate) fn remove_empty_folder(folder: &Path) {
    let names = names_in(folder);
    let system = |lower: &str| SYSTEM_FILES.contains(&lower) || lower.starts_with("._");
    if !names.iter().all(|(lower, _)| system(lower)) {
        return;
    }
    for (_, name) in names {
        let _ = std::fs::remove_file(folder.join(name));
    }
    let _ = std::fs::remove_dir(folder);
}

/// A path inside a preset's folder, as presets write it: relative, with `/`.
pub(crate) fn relative_text(path: &Path) -> String {
    path.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

/// The path of `file` relative to the folder `from`, as presets write it, with `..` for each
/// folder it goes up. Both are canonical paths. None when they don't share a root, like files
/// on two drives.
pub(crate) fn relative_path(from: &Path, file: &Path) -> Option<String> {
    let (from, file): (Vec<_>, Vec<_>) = (from.components().collect(), file.components().collect());
    let common = from.iter().zip(&file).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return None;
    }
    let up = std::iter::repeat_n("..".to_owned(), from.len() - common);
    let down = file[common..].iter().map(|part| part.as_os_str().to_string_lossy().into_owned());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

/// The files right in `folder`, canonical and sorted, or none when it can't be read.
pub(crate) fn files_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<PathBuf> = (entries.flatten())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .collect();
    // In the same order on every system, so the same file is picked among ones with the same
    // contents
    files.sort();
    files
}

/// The path with links and `..` resolved, to compare paths written in different ways, or the
/// path itself when it doesn't exist.
pub fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Finds a split's file: relative to `from`, or a picked file's absolute path.
fn find(from: &Path, path: &str) -> Result<PathBuf, PresetError> {
    let picked = Path::new(path);
    let file = if picked.is_absolute() { picked.to_owned() } else { from.join(picked) };
    std::fs::canonicalize(&file).map_err(|error| {
        let reason = match error.kind() {
            std::io::ErrorKind::NotFound => "the file doesn't exist".to_owned(),
            _ => error.to_string(),
        };
        PresetError::Unreadable { path: file, reason }
    })
}

/// The splits of `preset` whose savestate has the same contents as an earlier split's in another
/// file, each with that split's savestate, which it can use instead so the preset keeps one copy.
/// Paths are found from `from`, like [`save_preset`] finds them. Savestates that can't be read
/// are left out, for saving to say.
pub fn duplicate_savestates(from: &Path, preset: &Preset) -> Vec<(usize, String)> {
    let files: Vec<Option<PathBuf>> = (preset.splits.iter())
        .map(|split| if split.savestate.is_empty() { None } else { find(from, &split.savestate).ok() })
        .collect();
    let places: Vec<Option<&Path>> = files.iter().map(Option::as_deref).collect();
    // Named as the preset names the first split's file, which `find` made canonical like these
    let named = |kept: &Path| {
        let first = files.iter().position(|file| file.as_deref() == Some(kept))?;
        Some(preset.splits[first].savestate.clone())
    };
    (duplicates_among(&places, []).into_iter()).filter_map(|(index, kept)| Some((index, named(&kept)?))).collect()
}

/// The first of `files` with the same contents as `file` but in another file, which can be used
/// instead of a copy of it. Sizes are compared first, so a file of another size is never read.
pub(crate) fn same_contents_as<'a>(file: &Path, files: impl IntoIterator<Item = &'a Path>) -> Option<&'a Path> {
    let own = std::fs::canonicalize(file).ok()?;
    let size = std::fs::metadata(&own).ok()?.len();
    let mut contents = None;
    for other in files {
        let Ok(other_file) = std::fs::canonicalize(other) else { continue };
        if other_file == own || std::fs::metadata(&other_file).map(|metadata| metadata.len()).ok() != Some(size) {
            continue;
        }
        let contents = match &contents {
            Some(contents) => contents,
            None => contents.insert(std::fs::read(&own).ok()?),
        };
        if std::fs::read(&other_file).is_ok_and(|other| other == *contents) {
            return Some(other);
        }
    }
    None
}

/// The places of `files`, in order, whose file has the same contents as one of `existing` or an
/// earlier one of `files`, in another file, each with that file. An `existing` file that's also
/// one of `files` only counts once an earlier one keeps it, so two of `files` never trade.
pub fn duplicates_among<'a>(
    files: &[Option<&Path>],
    existing: impl IntoIterator<Item = &'a Path>,
) -> Vec<(usize, PathBuf)> {
    let own: HashSet<PathBuf> = files.iter().flatten().map(|path| canonical(path)).collect();
    let mut candidates: Vec<PathBuf> =
        existing.into_iter().filter(|path| !own.contains(&canonical(path))).map(Path::to_owned).collect();
    let mut duplicates = Vec::new();
    for (place, file) in files.iter().enumerate() {
        let Some(file) = file else { continue };
        match same_contents_as(file, candidates.iter().map(PathBuf::as_path)) {
            Some(found) => duplicates.push((place, found.to_owned())),
            None => candidates.push(file.to_path_buf()),
        }
    }
    duplicates
}

/// Saves `preset` into the preset folder `target`, making it when needed. Its masks, savestates
/// and screenshots are paths relative to `source`, the folder it was read from, or to `target`
/// when there's none, or absolute paths of files picked for it. Files outside `target` are copied
/// in: masks named after their split, savestates into `savestates` under their own names,
/// screenshots into `screenshots` named after their split, each file once, and never over a file
/// that's there. A file in its own folder that it used before and stops using is replaced
/// instead, so a new file for a split takes the old one's name. The new file is written under a
/// hidden name and takes the old one's place once `preset.toml` is written. With a
/// `game_folder`, the folder of the game `target` is in, screenshots and savestates go in its
/// `screenshots` and `savestates` instead, which all its presets and its library share: one there
/// already is used where it is, and one with the same contents as a file there is used instead
/// of a copy. Every file is found before anything is written, and when copying or writing
/// `preset.toml` fails, what this save made is removed again, so a failed save leaves the
/// folders as they were. Afterwards, the files the preset used before
/// and doesn't now are deleted from its own folder, and the savestate folder gets
/// [`SAVESTATE_NOTE_FILE`]. Shared files it stopped using are left for [`sweep_shared_files`].
/// Returns the preset as written, with relative paths.
pub fn save_preset(
    source: Option<&Path>,
    target: &Path,
    game_folder: Option<&Path>,
    preset: &Preset,
) -> Result<Preset, PresetError> {
    save_replacing(source, target, game_folder, preset, None)
}

/// [`save_preset`], where the shared files the preset stops using don't count as there either
/// when they aren't in `used_elsewhere`, the files other presets and libraries use. Without it,
/// they're never written over, since another may use them.
fn save_replacing(
    source: Option<&Path>,
    target: &Path,
    game_folder: Option<&Path>,
    preset: &Preset,
    used_elsewhere: Option<&HashSet<PathBuf>>,
) -> Result<Preset, PresetError> {
    let from = source.unwrap_or(target);
    let mut found = Vec::new();
    for split in &preset.splits {
        for kind in SplitFile::ALL {
            let path = split.file(kind);
            found.push(if path.is_empty() { None } else { Some(find(from, path)?) });
        }
    }
    let new_folder = !target.exists();
    // Its game's folder too, for a new game, which goes with it when the save fails
    let new_parent = target.parent().filter(|parent| !parent.exists()).map(Path::to_owned);
    std::fs::create_dir_all(target).map_err(|error| unwritable(target, error))?;
    let before = Preset::load(&target.join(PRESET_FILE)).ok();
    let shared_folders: Vec<PathBuf> = (game_folder.into_iter())
        .flat_map(|game_folder| SplitFile::SHARED.map(|kind| game_folder.join(kind.folder().unwrap_or_default())))
        .collect();
    // Left by a save that stopped partway
    let own_folders =
        SplitFile::ALL.map(|kind| kind.folder().map_or_else(|| target.to_owned(), |name| target.join(name)));
    for folder in own_folders.iter().chain(&shared_folders) {
        remove_replacing_leftovers(folder);
    }
    let mut replacing = Replacing {
        old: replaced_files(target, &shared_folders, before.as_ref(), &found, used_elsewhere),
        renames: Vec::new(),
    };
    let mut made = Vec::new();
    match write_preset(target, game_folder, preset, found, &mut replacing, &mut made) {
        Ok(saved) => {
            // The preset names them now, so they take the old files' place
            for (hidden, file) in &replacing.renames {
                // Saved already, with the old file under its name until a later save replaces it
                std::fs::rename(hidden, file).map_err(|error| PresetError::Unwritable {
                    path: file.clone(),
                    reason: format!("{error}. Close any program that has it open, then save again"),
                })?;
            }
            remove_unused_files(target, before.as_ref(), &saved);
            if game_folder.is_some() {
                // Emptied by moving their files to the shared folders
                for kind in SplitFile::SHARED {
                    remove_folder_left_empty(&target.join(kind.folder().unwrap_or_default()));
                }
            }
            for folder in std::iter::once(target).chain(game_folder) {
                let note = folder.join(SAVESTATES_FOLDER).join(SAVESTATE_NOTE_FILE);
                if note.parent().is_some_and(Path::is_dir) && !note.exists() {
                    // Only a note: the preset is saved without it
                    let _ = std::fs::write(note, SAVESTATE_NOTE);
                }
            }
            Ok(saved)
        }
        Err(error) => {
            // Files first, then the folders they were in, also the shared ones outside `target`
            for path in made.iter().rev() {
                let _ = if path.is_dir() { std::fs::remove_dir(path) } else { std::fs::remove_file(path) };
            }
            if new_folder {
                let _ = std::fs::remove_dir_all(target);
                if let Some(parent) = new_parent {
                    remove_empty_folder(&parent);
                }
            }
            Err(error)
        }
    }
}

/// Where a preset ended up after [`save_in_presets`], and how it's not quite where it should be.
#[derive(Debug)]
pub struct SavedPreset {
    pub preset: Preset,
    pub folder: PathBuf,
    pub left_behind: Option<LeftBehind>,
}

/// A preset's old folder that stayed after its game changed, since it couldn't be changed.
#[derive(Debug)]
pub enum LeftBehind {
    /// The preset was saved in its new game's folder, and its old copy couldn't be deleted.
    OldCopy { old_game: String, error: PresetError },
    /// A preset kept right in `presets` from before game folders couldn't be moved into its
    /// game's folder, so it's saved where it was.
    NotMoved(PresetError),
}

/// Saves `preset` from its `source` folder into `target` in `presets`, with [`save_preset`], into
/// the folders its game's presets share when `target` is in a game's folder. A preset saved in
/// place whose game changed goes to its new game's folder: one in another game's folder is saved
/// in a new folder there, since what it shares in the old game's folder isn't shared in the new
/// one, and the old folder is deleted. One kept right in `presets` from before game folders is
/// moved there. Afterwards, shared files no preset in `presets` or library in `libraries` uses
/// anymore are deleted from the game folders it was and is in.
pub fn save_in_presets(
    presets: &Path,
    libraries: &Path,
    source: Option<&Path>,
    target: &Path,
    preset: &Preset,
) -> Result<SavedPreset, PresetError> {
    // The game it was saved with, when it's saved in place, whose folder it's in
    let in_place = source == Some(target);
    let old_game = in_place.then(|| Preset::load(&target.join(PRESET_FILE)).ok()).flatten().map(|old| old.game);
    let old_game_folder = in_place.then(|| shared_game_folder(presets, target)).flatten();
    let elsewhere = (old_game_folder.as_deref())
        .is_some_and(|folder| canonical(folder) != canonical(&game_folder(presets, &preset.game)));
    let save_to = if elsewhere { new_preset_folder(presets, &preset.game, &preset.name) } else { target.to_owned() };
    let shared = shared_game_folder(presets, &save_to);
    // Only a preset saved in place has shared files it can stop using
    let used_elsewhere =
        (shared.is_some() && !elsewhere).then(|| used_files(presets, libraries, Some(target))).flatten();
    let saved = save_replacing(source, &save_to, shared.as_deref(), preset, used_elsewhere.as_ref())?;
    let mut left_behind = None;
    let folder = if elsewhere {
        if let Err(error) = delete_preset(target) {
            left_behind = Some(LeftBehind::OldCopy { old_game: old_game.unwrap_or_default(), error });
        }
        save_to
    } else if old_game_folder.is_none() && old_game.is_some_and(|old| game_key(&old) != game_key(&preset.game)) {
        // It keeps its own files until it's saved again in its game's folder
        match move_to_game_folder(presets, target, &preset.game) {
            Ok(moved) => moved,
            Err(error) => {
                left_behind = Some(LeftBehind::NotMoved(error));
                save_to
            }
        }
    } else {
        save_to
    };
    for game_folder in old_game_folder.iter().chain(&shared) {
        sweep_shared_files(game_folder, presets, libraries, &[]);
    }
    Ok(SavedPreset { preset: saved, folder, left_behind })
}

/// The start of the hidden name a preset's folder gets while it's deleted.
const DELETING_PREFIX: &str = ".deleting-";

/// Deletes the preset folder `folder`. It's first moved aside to a hidden name, so a delete that
/// stops partway leaves a hidden folder instead of half a preset. Those are deleted again here,
/// the next time.
pub fn delete_preset(folder: &Path) -> Result<(), PresetError> {
    let parent = folder.parent().unwrap_or(Path::new("."));
    remove_leftovers(parent, DELETING_PREFIX, Duration::ZERO);
    let hidden = move_aside(folder, DELETING_PREFIX)?;
    // Not a preset anymore, whether or not all of it goes now
    let _ = std::fs::remove_dir_all(&hidden);
    Ok(())
}

/// Moves the preset folder `folder` aside to a hidden name next to it that starts with
/// `prefix`, where it's no longer a preset, and returns that. Fails without changing anything
/// when a file in it is open, as on Windows.
pub(crate) fn move_aside(folder: &Path, prefix: &str) -> Result<PathBuf, PresetError> {
    let parent = folder.parent().unwrap_or(Path::new("."));
    let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let hidden = (1..)
        .map(|n| parent.join(format!("{prefix}{name}-{n}")))
        .find(|path| !path.exists())
        .expect("some number is free");
    std::fs::rename(folder, &hidden).map_err(|error| PresetError::Unwritable {
        path: folder.to_owned(),
        reason: format!("{error}. Close any program that has a file in it open, then try again"),
    })?;
    Ok(hidden)
}

/// Moves what's left of a preset folder that couldn't all be deleted aside, for the next
/// delete to delete.
pub(crate) fn leave_for_deleting(folder: &Path) {
    let _ = move_aside(folder, DELETING_PREFIX);
}

/// Deletes the hidden folders in `folder` whose names start with `prefix`, which a delete or
/// import that stopped partway left, once they're `older_than` that, by when they last changed.
/// `Duration::ZERO` deletes them all, even ones whose age can't be read.
pub(crate) fn remove_leftovers(folder: &Path, prefix: &str, older_than: Duration) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(prefix) {
            continue;
        }
        let age = entry.metadata().and_then(|metadata| metadata.modified()).ok().and_then(|time| time.elapsed().ok());
        if older_than.is_zero() || age.is_some_and(|age| age >= older_than) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Writes the file `path` through a `.tmp` file next to it, which `write` writes and which then
/// takes its place, so a write that fails leaves the old file as it was.
pub(crate) fn write_through_temporary(
    path: &Path,
    write: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = path.with_file_name(format!("{name}.tmp"));
    let written = write(&temporary).and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

pub(crate) fn unreadable(path: &Path, error: std::io::Error) -> PresetError {
    PresetError::Unreadable { path: path.to_owned(), reason: error.to_string() }
}

pub(crate) fn unwritable(path: &Path, error: std::io::Error) -> PresetError {
    PresetError::Unwritable { path: path.to_owned(), reason: error.to_string() }
}

/// Where `source`, a screenshot or savestate, is in the folder for its `kind` in `game_folder`,
/// which the game's presets and its library share, as a path from the folder `root`: where it
/// is, when it's there, or a file there with the same contents, or else a copy made under
/// `wanted`, or a free name like it. Names that differ only in case count as taken, since they're
/// one file on Windows and macOS, where the folder may be copied. The copy and the folders made
/// for it are recorded in `made`, outer folders first.
pub(crate) fn place_shared(
    root: &Path,
    game_folder: &Path,
    kind: SplitFile,
    source: &Path,
    wanted: &str,
    made: &mut Vec<PathBuf>,
) -> Result<String, PresetError> {
    place_shared_replacing(root, game_folder, kind, source, wanted, &mut Replacing::default(), made)
}

/// [`place_shared`], where a copy can take the name of a file `replacing` replaces.
fn place_shared_replacing(
    root: &Path,
    game_folder: &Path,
    kind: SplitFile,
    source: &Path,
    wanted: &str,
    replacing: &mut Replacing,
    made: &mut Vec<PathBuf>,
) -> Result<String, PresetError> {
    let folder = game_folder.join(kind.folder().unwrap_or_default());
    let missing: Vec<PathBuf> = folder.ancestors().take_while(|path| !path.exists()).map(Path::to_owned).collect();
    std::fs::create_dir_all(&folder).map_err(|error| unwritable(&folder, error))?;
    made.extend(missing.into_iter().rev());
    // As it's spelled on disk, which `source` is, like `Screenshots` on Windows
    let folder = std::fs::canonicalize(&folder).map_err(|error| unwritable(&folder, error))?;
    let relative = |file: &Path| {
        relative_path(root, file).ok_or_else(|| PresetError::Unwritable {
            path: file.to_owned(),
            reason: format!("it's on another drive than {}", root.display()),
        })
    };
    if source.parent() == Some(folder.as_path()) {
        return relative(source);
    }
    // Not the files being replaced, whose contents are gone once the preset is saved. A copy this
    // save made under a hidden name is used under the name it takes.
    let existing: Vec<PathBuf> = (files_in(&folder).into_iter()).filter(|file| !replacing.old.contains(file)).collect();
    if let Some(same) = same_contents_as(source, existing.iter().map(PathBuf::as_path)) {
        let taking = replacing.renames.iter().find(|(hidden, _)| hidden == same);
        return relative(taking.map_or(same, |(_, file)| file));
    }
    let taken = names_in(&folder);
    let name = unique_file_name(wanted, |candidate| {
        let lower = candidate.to_lowercase();
        taken.iter().any(|(taken, _)| *taken == lower) && !replacing.frees(&folder, candidate)
    });
    let (copy, name) = replacing.destination(&folder, &name);
    std::fs::copy(source, &copy).map_err(|error| unwritable(&copy, error))?;
    made.push(copy);
    relative(&folder.join(name))
}

/// The start of the hidden name a new file has while a preset is saved, until it takes the place
/// of the old file it replaces.
const REPLACING_PREFIX: &str = ".replacing-";

/// Whether `file` is a new file waiting to replace an old one, by its name.
fn is_replacing(file: &Path) -> bool {
    file.file_name().is_some_and(|name| name.to_string_lossy().starts_with(REPLACING_PREFIX))
}

/// Deletes the new files in `folder` that a save which stopped partway left under hidden names.
/// The old files they were to replace are still there.
fn remove_replacing_leftovers(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for path in entries.flatten().map(|entry| entry.path()) {
        if is_replacing(&path) && path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The files a save replaces, and the new files it writes under hidden names next to them, which
/// take their names once `preset.toml` names them. A save that fails or stops partway leaves the
/// old files as they were.
#[derive(Default)]
struct Replacing {
    /// The old files, as the files they are.
    old: HashSet<PathBuf>,
    /// Each new file's hidden name, with the old file whose name it takes.
    renames: Vec<(PathBuf, PathBuf)>,
}

impl Replacing {
    /// Whether the file named `name` in `folder` is one that's replaced and that no new file of
    /// this save takes the name of yet.
    fn frees(&self, folder: &Path, name: &str) -> bool {
        std::fs::canonicalize(folder.join(name))
            .is_ok_and(|file| self.old.contains(&file) && !self.renames.iter().any(|(_, taken)| *taken == file))
    }

    /// Where a new file named `name` in `folder` is written, and the name it ends up with: there,
    /// or a hidden name next to the old file it replaces, which keeps that file's spelling.
    fn destination(&mut self, folder: &Path, name: &str) -> (PathBuf, String) {
        match std::fs::canonicalize(folder.join(name)) {
            Ok(file) if self.old.contains(&file) => {
                let spelled = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let hidden = folder.join(format!("{REPLACING_PREFIX}{spelled}"));
                self.renames.push((hidden.clone(), file));
                (hidden, spelled)
            }
            _ => (folder.join(name), name.to_owned()),
        }
    }
}

/// The files `before` used that none of `found` is, which new files can replace: the ones in the
/// preset's own folder `target`, and the ones in `shared_folders` that aren't in `used_elsewhere`,
/// the files other presets and libraries use, when that's known.
fn replaced_files(
    target: &Path,
    shared_folders: &[PathBuf],
    before: Option<&Preset>,
    found: &[Option<PathBuf>],
    used_elsewhere: Option<&HashSet<PathBuf>>,
) -> HashSet<PathBuf> {
    let (Some(before), Ok(root)) = (before, std::fs::canonicalize(target)) else { return HashSet::new() };
    let shared: Vec<PathBuf> = shared_folders.iter().filter_map(|folder| std::fs::canonicalize(folder).ok()).collect();
    let kept: HashSet<&PathBuf> = found.iter().flatten().collect();
    (preset_files(&root, before).into_iter())
        .filter(|file| {
            let in_shared = file.parent().is_some_and(|folder| shared.iter().any(|shared| shared == folder))
                && used_elsewhere.is_some_and(|used| !used.contains(file));
            !kept.contains(file) && file.is_file() && (file.starts_with(&root) || in_shared)
        })
        .collect()
}

/// Copies `found`, each split's files in turn, into `target` when they're outside
/// it, or its screenshots and savestates into the shared folders of `game_folder`, and writes
/// `preset.toml`. Copies can take the names of the files `replacing` replaces. Records the files
/// and folders it makes in `made`.
fn write_preset(
    target: &Path,
    game_folder: Option<&Path>,
    preset: &Preset,
    found: Vec<Option<PathBuf>>,
    replacing: &mut Replacing,
    made: &mut Vec<PathBuf>,
) -> Result<Preset, PresetError> {
    let root = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_owned());
    // Names given to copies in this save, which the folder doesn't have yet
    let mut given: HashSet<String> = HashSet::new();
    let mut copied: HashMap<PathBuf, String> = HashMap::new();
    let mut saved = preset.clone();
    let mut found = found.into_iter();
    for split in &mut saved.splits {
        let name = split.name.clone();
        // In the order `found` has them, which is `save_preset`'s
        for kind in SplitFile::ALL {
            let field = split.file_mut(kind);
            let Some(file) = found.next().flatten() else { continue };
            let wanted = match kind {
                // Under its own name, which says where it is in the game
                SplitFile::Savestate => {
                    let original = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                    sanitize_file_name(&original, kind.word())
                }
                SplitFile::Mask | SplitFile::Screenshot => format!("{}.png", sanitize_file_name(&name, kind.word())),
            };
            // Masks stay in the preset's own folder
            if let Some(game_folder) = game_folder.filter(|_| kind != SplitFile::Mask) {
                *field = place_shared_replacing(&root, game_folder, kind, &file, &wanted, replacing, made)?;
                continue;
            }
            if let Ok(inside) = file.strip_prefix(&root) {
                *field = relative_text(inside);
                continue;
            }
            if let Some(copy) = copied.get(&file) {
                *field = copy.clone();
                continue;
            }
            let folder = kind.folder().map_or_else(|| target.to_owned(), |folder| target.join(folder));
            if !folder.exists() {
                std::fs::create_dir_all(&folder).map_err(|error| unwritable(&folder, error))?;
                made.push(folder.clone());
            }
            let prefix = kind.folder().map_or_else(String::new, |folder| format!("{folder}/"));
            let free = unique_file_name(&wanted, |candidate| {
                (folder.join(candidate).exists() && !replacing.frees(&folder, candidate))
                    || given.contains(&format!("{prefix}{candidate}").to_lowercase())
            });
            let (copy, free) = replacing.destination(&folder, &free);
            std::fs::copy(&file, &copy).map_err(|error| unwritable(&copy, error))?;
            made.push(copy);
            let relative = format!("{prefix}{free}");
            given.insert(relative.to_lowercase());
            copied.insert(file, relative.clone());
            *field = relative;
        }
    }
    let preset_file = target.join(PRESET_FILE);
    write_through_temporary(&preset_file, |temporary| std::fs::write(temporary, saved.to_toml()))
        .map_err(|error| unwritable(&preset_file, error))?;
    Ok(saved)
}

/// Deletes the files `before` used that `now` doesn't, compared as the files they
/// are, however their paths are written. Files the preset never used aren't its to delete.
fn remove_unused_files(target: &Path, before: Option<&Preset>, now: &Preset) {
    let Ok(root) = std::fs::canonicalize(target) else { return };
    let used = preset_files(&root, now);
    // Only in the preset's own folder, whatever the old file says
    for old in before.map(|before| preset_files(&root, before)).unwrap_or_default() {
        if old.starts_with(&root) && !used.contains(&old) && old.is_file() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// The files `preset` in the folder `root` uses, as the files they are, however their paths are
/// written. Missing files are left out.
fn preset_files(root: &Path, preset: &Preset) -> HashSet<PathBuf> {
    (preset.splits.iter())
        .flat_map(PresetSplit::files)
        .filter_map(|path| std::fs::canonicalize(root.join(path)).ok())
        .collect()
}

/// The files the presets in `presets` and the libraries in `libraries` use, but for the preset in
/// the folder `except`, as the files they are. None when a preset or library can't be read, since
/// it may use any.
fn used_files(presets: &Path, libraries: &Path, except: Option<&Path>) -> Option<HashSet<PathBuf>> {
    let (loaded_presets, preset_errors) = load_presets(presets);
    let (loaded_libraries, library_errors) = load_libraries(libraries);
    if !preset_errors.is_empty() || !library_errors.is_empty() {
        return None;
    }
    let except = except.map(canonical);
    let preset_files =
        (loaded_presets.iter()).filter(|loaded| except.as_ref() != Some(&canonical(&loaded.folder))).flat_map(
            |loaded| loaded.preset.splits.iter().flat_map(PresetSplit::files).map(|path| loaded.folder.join(path)),
        );
    let library_files = (loaded_libraries.iter()).flat_map(|loaded| {
        (loaded.library.splits.iter()).flat_map(|split| split.split.files()).map(|path| loaded.folder.join(path))
    });
    Some(preset_files.chain(library_files).filter_map(|path| std::fs::canonicalize(path).ok()).collect())
}

/// Deletes the files in the shared `screenshots` and `savestates` of `game_folder` that no preset
/// in `presets` and no library in `libraries` uses, and none of `in_use`, which a preset being
/// edited still takes from there. Deletes nothing when a preset or library can't be read, since
/// it may be the one that uses a file.
pub fn sweep_shared_files(game_folder: &Path, presets: &Path, libraries: &Path, in_use: &[PathBuf]) {
    let Some(mut used) = used_files(presets, libraries, None) else { return };
    used.extend(in_use.iter().filter_map(|path| std::fs::canonicalize(path).ok()));
    for kind in SplitFile::SHARED {
        let Some(folder) = kind.folder().map(|folder| game_folder.join(folder)) else { continue };
        // A preset's own folder from before the name was kept for these, which has more in it
        if folder.join(PRESET_FILE).exists() {
            continue;
        }
        let note = std::fs::canonicalize(folder.join(SAVESTATE_NOTE_FILE)).ok();
        for file in files_in(&folder) {
            if !used.contains(&file) && Some(&file) != note.as_ref() {
                let _ = std::fs::remove_file(file);
            }
        }
        remove_folder_left_empty(&folder);
    }
}

/// Whether the preset in a game's folder still keeps a screenshot or savestate in its own folder,
/// which saving it moves to the folders its game's presets share.
pub fn keeps_own_files(preset: &Preset) -> bool {
    (preset.splits.iter())
        .flat_map(|split| SplitFile::SHARED.map(|kind| split.file(kind)))
        .filter(|path| !path.is_empty())
        .any(|path| Path::new(path).components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir)))
}
