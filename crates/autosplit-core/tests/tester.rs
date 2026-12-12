//! The Live Tester: which frames it keeps, decided like the runner decides when to split.

use std::path::PathBuf;
use std::time::Duration;

use autosplit_core::image::BgraImage;
use autosplit_core::runner::Captured;
use autosplit_core::split_image::{LoadError, SplitDefaults};
use autosplit_core::tester::{Phase, Tester, TriggerKind};
use autosplit_core::text::{tester_ignored, tester_info, tester_noise, tester_status, trigger_caption};
use tempfile::TempDir;

type Bgr = [u8; 3];
const RED: Bgr = [0, 0, 255];
const BLUE: Bgr = [255, 0, 0];

const DEFAULTS: SplitDefaults = SplitDefaults {
    comparison_method: 0,
    similarity_threshold: 0.95,
    delay_time: 0,
    pause_time: 0.0,
    fps_limit: 60,
    fade_tolerance: 10,
    fade_ignore_noise: true,
};

fn solid(color: Bgr) -> BgraImage {
    let pixel = [color[0], color[1], color[2], 255];
    BgraImage::from_raw(320, 240, pixel.repeat(320 * 240))
}

/// Feeds frames to a tester of one red split image, ticking whenever it asks to.
struct Harness {
    _directory: TempDir,
    tester: Tester,
    now: Duration,
    next_sequence: u64,
}

impl Harness {
    fn new(name: &str) -> Self {
        Self::with_defaults(name, DEFAULTS)
    }

    fn with_defaults(name: &str, defaults: SplitDefaults) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(name);
        std::fs::write(&path, solid(RED).encode_png().unwrap()).unwrap();
        let tester = Tester::open(&path, defaults, Duration::ZERO).unwrap();
        Self { _directory: directory, tester, now: Duration::ZERO, next_sequence: 0 }
    }

    /// A tester of the images `images`, compared together in that order, each one color, with
    /// the one at `opened` opened.
    fn group(images: &[(&str, Bgr)], opened: usize) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let paths: Vec<PathBuf> = (images.iter())
            .map(|(name, color)| {
                let path = directory.path().join(name);
                std::fs::write(&path, solid(*color).encode_png().unwrap()).unwrap();
                path
            })
            .collect();
        let tester = Tester::open_group(&paths, opened, DEFAULTS, Duration::ZERO).unwrap();
        Self { _directory: directory, tester, now: Duration::ZERO, next_sequence: 0 }
    }

    /// The kept frames' kinds, with which image each is of.
    fn kept_slots(&self) -> Vec<(TriggerKind, usize)> {
        self.tester.triggers().iter().map(|trigger| (trigger.kind, trigger.slot)).collect()
    }

    /// Feeds `frame` (or no capture) for `duration`, a new frame every tick.
    fn feed(&mut self, frame: Option<Bgr>, duration: Duration) {
        let frame = frame.map(solid);
        let end = self.now + duration;
        while self.tester.next_wakeup() <= end {
            self.now = self.now.max(self.tester.next_wakeup());
            self.next_sequence += 1;
            let sequence = self.next_sequence;
            self.tester.tick(self.now, frame.as_ref().map(|frame| Captured { view: frame.view(), sequence }));
        }
        self.now = end;
    }

    /// The kept frames' kinds, and whether each is red. A frame without a capture isn't.
    fn kept(&self) -> Vec<(TriggerKind, bool)> {
        let red = |frame: &BgraImage| frame.data()[..3] == RED;
        self.tester.triggers().iter().map(|trigger| (trigger.kind, trigger.frame.as_ref().is_some_and(red))).collect()
    }

    /// The information cells as `NAME: value (note)`.
    fn info(&self) -> Vec<String> {
        let text = |cell: &autosplit_core::text::InfoCell| match cell.note.as_str() {
            "" => format!("{}: {}", cell.name, cell.value),
            note => format!("{}: {} ({note})", cell.name, cell.value),
        };
        tester_info(&self.tester).iter().map(text).collect()
    }

    fn captions(&self) -> Vec<String> {
        self.tester.triggers().iter().map(|trigger| trigger_caption(&self.tester, trigger)).collect()
    }
}

const SECOND: Duration = Duration::from_secs(1);

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

#[test]
fn keeps_the_frame_that_splits() {
    // Arrange
    let mut harness = Harness::new("1_split.png");

    // Act
    harness.feed(Some(BLUE), SECOND);
    let highest_before = harness.tester.highest().is_some();
    harness.feed(Some(RED), SECOND);

    // Assert: what didn't match still shows as the highest
    assert_eq!((highest_before, harness.kept()), (true, vec![(TriggerKind::Acted { delay: 0 }, true)]));
}

#[test]
fn delay_keeps_the_frame_after_the_delay_too() {
    // Arrange
    let mut harness = Harness::new("1_split_#500#.png");

    // Act
    harness.feed(Some(RED), ms(100));
    harness.feed(Some(BLUE), SECOND);

    // Assert
    assert_eq!(harness.kept(), [(TriggerKind::Reached, true), (TriggerKind::Acted { delay: 500 }, false)]);
}

#[test]
fn profile_delay_applies_without_a_filename_delay() {
    // Arrange
    let mut harness = Harness::with_defaults("1_split.png", SplitDefaults { delay_time: 200, ..DEFAULTS });

    // Act
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(harness.kept(), [(TriggerKind::Reached, true), (TriggerKind::Acted { delay: 200 }, true)]);
}

#[test]
fn below_flag_splits_once_the_similarity_drops_back() {
    // Arrange
    let mut harness = Harness::new("1_split_{b}.png");

    // Act
    harness.feed(Some(RED), SECOND);
    let while_above = harness.kept();
    harness.feed(Some(BLUE), SECOND);

    // Assert
    assert_eq!(
        (while_above, harness.kept()),
        (
            vec![(TriggerKind::Reached, true)],
            vec![(TriggerKind::Reached, true), (TriggerKind::Acted { delay: 0 }, false)]
        )
    );
}

#[test]
fn below_flag_with_a_delay_keeps_the_drop_and_the_split() {
    // Arrange
    let mut harness = Harness::new("1_split_#300#_{b}.png");

    // Act
    harness.feed(Some(RED), SECOND);
    harness.feed(Some(BLUE), ms(100));
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(
        harness.kept(),
        [(TriggerKind::Reached, true), (TriggerKind::DroppedBelow, false), (TriggerKind::Acted { delay: 300 }, true)]
    );
}

#[test]
fn below_flag_does_not_split_on_a_lost_capture() {
    // Arrange
    let mut harness = Harness::new("1_split_{b}.png");

    // Act
    harness.feed(Some(RED), SECOND);
    harness.feed(None, SECOND);

    // Assert
    assert_eq!((harness.kept(), harness.tester.similarity()), (vec![(TriggerKind::Reached, true)], None));
}

#[test]
fn reset_image_ignores_below_and_delay() {
    // Arrange
    let mut harness = Harness::new("reset_#500#_{b}.png");

    // Act
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(harness.kept(), [(TriggerKind::Acted { delay: 0 }, true)]);
}

#[test]
fn keeps_nothing_more_until_rearmed() {
    // Arrange
    let mut harness = Harness::new("1_split.png");
    harness.feed(Some(RED), SECOND);
    harness.feed(Some(BLUE), SECOND);
    let before = (harness.kept().len(), harness.tester.highest().is_some(), harness.tester.generation());

    // Act
    harness.tester.rearm();
    let cleared = (harness.kept().len(), harness.tester.highest());
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!((before, cleared, harness.kept().len(), harness.tester.generation()), ((1, true, 0), (0, None), 1, 1));
}

#[test]
fn threshold_comes_from_the_filename_or_the_profile() {
    // Arrange
    let from_filename = Harness::new("1_split_(0.8).png");
    let mut from_profile = Harness::new("1_split.png");

    // Act
    from_profile.tester.set_defaults(SplitDefaults { similarity_threshold: 0.7, ..DEFAULTS });

    // Assert
    assert_eq!((from_filename.tester.threshold(), from_profile.tester.threshold()), (0.8, 0.7));
}

#[test]
fn a_file_that_is_not_a_png_does_not_open() {
    // Arrange
    let directory = tempfile::tempdir().unwrap();
    let path: PathBuf = directory.path().join("1_split.png");
    std::fs::write(&path, "not an image").unwrap();

    // Act
    let opened = Tester::open(&path, DEFAULTS, Duration::ZERO);

    // Assert
    assert_eq!(opened.err(), Some(LoadError::NotPng(path)));
}

#[test]
fn captions_say_what_each_kept_frame_is() {
    // Arrange
    let mut harness = Harness::new("1_split_#300#_{b}.png");

    // Act
    harness.feed(Some(RED), SECOND);
    harness.feed(Some(BLUE), SECOND);

    // Assert
    assert_eq!(
        (harness.captions(), tester_status(&harness.tester, true)),
        (
            vec!["Reached: 1.000".to_owned(), "Dropped below: 0.292".to_owned(), "Split +300 ms: 0.292".to_owned()],
            "Done: this is where it splits. Press Start Over to watch for the next match.".to_owned()
        )
    );
}

#[test]
fn info_says_which_values_come_from_the_profile() {
    // Arrange
    let harness = Harness::new("1_split_(0.8)_#300#_{b}.png");

    // Act
    let info = harness.info();

    // Assert
    assert_eq!(
        info,
        [
            "ACTS: splits once it drops back below",
            "METHOD: L2 Norm (from profile)",
            "THRESHOLD: 0.800",
            "DELAY: 300 ms",
        ]
    );
}

#[test]
fn dummy_acts_right_away_without_its_delay() {
    // Arrange
    let mut harness = Harness::new("1_split_#2000#_{d}.png");

    // Act
    harness.feed(Some(RED), ms(100));

    // Assert
    assert_eq!(
        (harness.kept(), harness.info()[0].clone(), harness.info()[3].clone()),
        (
            vec![(TriggerKind::Acted { delay: 0 }, true)],
            "ACTS: moves to the next image without splitting (dummy)".to_owned(),
            "DELAY: none (dummies don't wait)".to_owned()
        )
    );
}

#[test]
fn delay_ends_without_a_capture() {
    // Arrange
    let mut harness = Harness::new("1_split_#500#.png");

    // Act
    harness.feed(Some(RED), ms(100));
    harness.feed(None, SECOND);

    // Assert
    assert_eq!(harness.kept(), [(TriggerKind::Reached, true), (TriggerKind::Acted { delay: 500 }, false)]);
}

#[test]
fn zero_threshold_matches_without_a_capture() {
    // Arrange
    let mut harness = Harness::new("1_split_(0).png");

    // Act
    harness.feed(None, SECOND);

    // Assert
    assert_eq!(harness.kept(), [(TriggerKind::Acted { delay: 0 }, false)]);
}

#[test]
fn delay_keeps_its_length_when_the_profile_changes() {
    // Arrange
    let mut harness = Harness::with_defaults("1_split.png", SplitDefaults { delay_time: 500, ..DEFAULTS });
    harness.feed(Some(RED), ms(100));

    // Act
    harness.tester.set_defaults(SplitDefaults { delay_time: 2000, ..DEFAULTS });
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(harness.captions(), ["Reached: 1.000", "Split +500 ms: 1.000"]);
}

#[test]
fn fade_image_only_acts_on_a_fade() {
    // Arrange: a red fade image
    let mut harness = Harness::new("1_{f}.png");
    harness.feed(Some(BLUE), SECOND);
    harness.feed(Some(RED), SECOND);
    let after_cut = harness.kept();
    harness.feed(Some(BLUE), SECOND);

    // Act: from blue to red, a new color every 50 ms
    for step in 1..=20_u8 {
        let red = (255 * u32::from(step) / 20) as u8;
        harness.feed(Some([255 - red, 0, red]), Duration::from_millis(50));
    }

    // Assert: on a frame close to red, which reaches the threshold before the fade ends
    let kinds: Vec<TriggerKind> = harness.kept().into_iter().map(|(kind, _)| kind).collect();
    assert_eq!((after_cut, kinds), (vec![], vec![TriggerKind::Acted { delay: 0 }]));
}

#[test]
fn info_shows_a_fade_image_s_color_and_fade_time() {
    // Arrange: a red fade image
    let harness = Harness::new("1_split_(0.9)_~600~_{f}.png");

    // Act
    let info = harness.info();

    // Assert
    assert_eq!(info[1], "METHOD: fade to #ff0000 (about 600 ms, tolerance 10 levels)");
}

#[test]
fn status_says_why_a_cut_to_a_fade_image_s_color_does_nothing() {
    // Arrange: a red fade image
    let mut harness = Harness::new("1_{bf}.png");
    harness.feed(Some(BLUE), SECOND);

    // Act
    harness.feed(Some(RED), SECOND);
    let after_cut = tester_status(&harness.tester, true);
    harness.feed(Some(BLUE), SECOND);
    for step in 1..=20_u8 {
        let red = (255 * u32::from(step) / 20) as u8;
        harness.feed(Some([255 - red, 0, red]), Duration::from_millis(50));
    }
    let after_fade = tester_status(&harness.tester, true);

    // Assert
    assert_eq!(
        (after_cut.as_str(), after_fade.as_str()),
        (
            "At the threshold, but it didn't fade there, like after a cut. Waiting for a fade to the color.",
            "Faded to the color. Waiting for it to drop back below."
        )
    );
}

#[test]
fn info_shows_the_fade_tolerance_comparisons_use() {
    // Arrange: a hand-edited profile's tolerance, past the 255 levels a channel has
    let harness = Harness::with_defaults("1_split_~600~_{f}.png", SplitDefaults { fade_tolerance: 300, ..DEFAULTS });

    // Act
    let info = harness.info();

    // Assert
    assert_eq!(info[1], "METHOD: fade to #ff0000 (about 600 ms, tolerance 255 levels)");
}

/// A red frame with blue in 2x2 blocks of 0 and `high`.
fn red_with_blue_blocks(high: u8) -> BgraImage {
    let data = (0..320 * 240)
        .flat_map(|index: usize| {
            let (x, y) = (index % 320, index / 320);
            [if (x / 2 + y / 2).is_multiple_of(2) { 0 } else { high }, 0, 255, 255]
        })
        .collect();
    BgraImage::from_raw(320, 240, data)
}

#[test]
fn noise_shows_what_a_fade_left_out_of_each_channel() {
    // Arrange: blue noise around a mean of 2, of which a capture clipping it at black lets 1 level
    // come off
    let mut harness = Harness::new("1_split_~600~_{f}.png");
    let frame = red_with_blue_blocks(4);

    // Act
    harness.tester.tick(Duration::ZERO, Some(Captured { view: frame.view(), sequence: 1 }));

    // Assert: in red, green and blue order, and a dash once frames stop coming
    let noise = [tester_noise(&harness.tester, true), tester_noise(&harness.tester, false)];
    assert_eq!(noise, [vec!["0.00", "0.00", "1.00"], vec!["-"]]);
}

#[test]
fn noise_at_the_most_left_out_shows_that_there_was_more() {
    // Arrange: red with blue in 2x2 blocks of 0 and 40, far more than noise, like a scene's detail
    let mut harness = Harness::new("1_split_~600~_{f}.png");
    let frame = red_with_blue_blocks(40);

    // Act
    harness.tester.tick(Duration::ZERO, Some(Captured { view: frame.view(), sequence: 1 }));

    // Assert
    assert_eq!(tester_noise(&harness.tester, true), ["0.00", "0.00", "2+"]);
}

#[test]
fn noise_says_when_it_is_turned_off() {
    // Arrange
    let mut harness =
        Harness::with_defaults("1_split_~600~_{f}.png", SplitDefaults { fade_ignore_noise: false, ..DEFAULTS });
    let frame = red_with_blue_blocks(4);

    // Act
    harness.tester.tick(Duration::ZERO, Some(Captured { view: frame.view(), sequence: 1 }));

    // Assert
    assert_eq!(tester_noise(&harness.tester, true), ["off in Settings"]);
}

#[test]
fn noise_isnt_shown_for_images_that_dont_fade() {
    // Arrange
    let mut harness = Harness::new("1_split.png");
    let frame = red_with_blue_blocks(4);

    // Act
    harness.tester.tick(Duration::ZERO, Some(Captured { view: frame.view(), sequence: 1 }));

    // Assert
    assert_eq!(tester_noise(&harness.tester, true), Vec::<String>::new());
}

#[test]
fn group_acts_on_the_image_that_matched_then_stops() {
    // Arrange
    let mut harness = Harness::group(&[("1_red.png", RED), ("1_blue.png", BLUE)], 0);

    // Act: the second image matches, then the first one's screen comes too late
    harness.feed(Some(BLUE), SECOND);
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(
        (harness.kept_slots(), harness.tester.phase()),
        (vec![(TriggerKind::Acted { delay: 0 }, 1)], Phase::Done { slot: 1 })
    );
}

#[test]
fn group_acts_on_an_earlier_image_while_a_below_image_waits_to_drop() {
    // Arrange: the {b} image is second, so the first one is compared first on every frame
    let mut harness = Harness::group(&[("1_blue.png", BLUE), ("1_red_{b}.png", RED)], 0);

    // Act: the red image reaches its threshold, then the blue screen makes it drop back below
    // on the same frame the blue image matches
    harness.feed(Some(RED), SECOND);
    harness.feed(Some(BLUE), SECOND);

    // Assert
    assert_eq!(
        (harness.captions(), tester_status(&harness.tester, true)),
        (
            vec!["Image 2, Reached: 1.000".to_owned(), "Image 1, Split: 1.000".to_owned()],
            "Done: image 1 matched first, this is where it splits. Press Start Over to watch for the next match."
                .to_owned()
        )
    );
}

#[test]
fn group_status_says_which_image_waits_for_its_delay() {
    // Arrange
    let mut harness = Harness::group(&[("1_blue.png", BLUE), ("1_red_#500#.png", RED)], 0);

    // Act
    harness.feed(Some(RED), ms(100));

    // Assert
    assert_eq!(tester_status(&harness.tester, true), "Image 2 matched first. Waiting for its 500 ms delay.");
}

#[test]
fn group_info_says_which_image_it_is_and_ignored_values_say_whose() {
    // Arrange: the second image opened, and a value the first one's name ignores
    let harness = Harness::group(&[("1_blue_@0@.png", BLUE), ("1_red_{d}.png", RED)], 1);

    // Act
    let (acts, ignored) = (harness.info()[0].clone(), tester_ignored(&harness.tester));

    // Assert
    assert_eq!(
        (acts.as_str(), ignored.as_str()),
        (
            "ACTS: moves to the next image without splitting (image 2, dummy)",
            "Ignored in the name: '1_blue_@0@.png': the loop count 0 isn't 1 or more, so the image is used once"
        )
    );
}

#[test]
fn group_status_says_which_fade_image_a_cut_left_waiting() {
    // Arrange: the second image fades to red
    let mut harness = Harness::group(&[("1_blue.png", BLUE), ("1_red_{f}.png", RED)], 0);
    harness.feed(Some([0, 255, 0]), SECOND);

    // Act: a cut to red
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(
        tester_status(&harness.tester, true),
        "Image 2 is at the threshold, but it didn't fade there, like after a cut. Waiting for an image to reach its threshold."
    );
}

/// Red, but not quite: a 0.99 threshold isn't reached on it, a 0.8 one is.
const DARK_RED: Bgr = [0, 0, 200];

#[test]
fn group_status_says_which_exclusion_image_blocks_a_match() {
    // Arrange
    let mut harness = Harness::group(&[("1_a_(0.8).png", RED), ("1_b_(0.99)_{x}.png", RED)], 0);

    // Act
    harness.feed(Some(RED), ms(100));
    let blocked = (tester_status(&harness.tester, true), harness.tester.phase());
    harness.feed(Some(DARK_RED), ms(20));

    // Assert
    assert_eq!(
        (blocked, harness.tester.phase()),
        (
            (
                "An image matched, but exclusion image 2 is at its threshold and blocks it. Waiting for an image to match while it's below."
                    .to_owned(),
                Phase::Waiting
            ),
            Phase::Done { slot: 0 }
        )
    );
}

#[test]
fn exclusion_image_without_a_group_doesnt_say_to_turn_on_test_its_group() {
    // Arrange
    let mut harness = Harness::new("1_{x}.png");

    // Act
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(
        tester_status(&harness.tester, false),
        "At the threshold, so it would block the other images of its split now. There are no other images with \
         its number to test it with."
    );
}

#[test]
fn exclusion_image_alone_never_acts_and_says_whether_it_would_block() {
    // Arrange
    let mut harness = Harness::new("1_{x}.png");

    // Act
    harness.feed(Some(RED), SECOND);

    // Assert
    assert_eq!(
        (harness.kept(), tester_status(&harness.tester, true), harness.info()),
        (
            vec![],
            "At the threshold, so it would block the other images of its split now. Turn on Test Its Group to test it with them."
                .to_owned(),
            vec![
                "ACTS: blocks its split while it matches (exclusion image)".to_owned(),
                "METHOD: L2 Norm (from profile)".to_owned(),
                "THRESHOLD: 0.950 (from profile)".to_owned(),
                "DELAY: none (exclusion images don't act)".to_owned(),
            ]
        )
    );
}

#[test]
fn a_blocked_match_keeps_its_first_frame() {
    // Arrange
    let mut harness = Harness::group(&[("1_a_(0.8).png", RED), ("1_b_(0.99)_{x}.png", RED)], 0);

    // Act: blocked on every red frame, then it splits
    harness.feed(Some(RED), ms(100));
    harness.feed(Some(DARK_RED), ms(20));

    // Assert
    assert_eq!(harness.captions(), ["Image 1, Blocked by exclusion 2: 1.000", "Image 1, Split: 0.892"]);
}
