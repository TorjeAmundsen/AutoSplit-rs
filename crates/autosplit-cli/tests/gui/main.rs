//! The window's logic that doesn't need a window: the profile document, message boxes, the
//! settings fields, key names, the log and where windows open, and in `preset_form` the preset
//! editor's.

mod preset_form;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use autosplit::gui::document::{Document, folder_text, profile_on_open};
use autosplit::gui::log::{LOG_LINES, LogLines};
use autosplit::gui::maker_plan::{
    DeletedPreset, PresetList, RowPlace, WritePlan, choice_summary, delete_images, images_of_splits, images_to_clear,
    lone_keyword_images, looks_made, move_to_backup, move_to_base, next_to_grab, old_images, plan_writes,
    preset_after_delete, row_places, saved_from_after_preset_save, saves_in_place, screenshots_set_status,
    screenshots_status, screenshots_to_move, stale_to_delete, writes_over,
};
use autosplit::gui::messages::{Answer, Buttons, Message, MessageQueue};
use autosplit::gui::placement::{Area, beside, centered_over};
use autosplit::gui::recorder::key_code;
use autosplit::gui::settings_form::{SettingEdit, Shown, apply, pick_default_device};
use autosplit::gui::view::{KeptFrames, Picture, Pixels, TesterUpdate, Update};
use autosplit::gui::{THUMB_SIZE, comparison_method_names, thumbnail};
use autosplit_capture::DeviceInfo;
use autosplit_core::commands::{Command, TimerLink};
use autosplit_core::preset::{LoadedPreset, Preset};
use autosplit_core::profile::{TimerConnection, UserProfile, VIDEO_CAPTURE_DEVICE};
use autosplit_input::KeyCode;
use slint::winit_030::winit::keyboard;
use test_case::test_case;

#[test_case(Path::new("C:\\Splits\\OoT") => "C:/Splits/OoT"; "backslashes")]
#[test_case(Path::new("/home/me/splits/") => "/home/me/splits"; "trailing slash")]
#[test_case(Path::new("/") => "/"; "root")]
fn stores_folders(path: &Path) -> String {
    // Act, with the expected value checked by test_case
    folder_text(path)
}

#[test_case(&[] => Err(true); "no profile")]
#[test_case(&["settings.toml"] => Ok(PathBuf::from("settings.toml")); "one profile")]
#[test_case(&["settings.toml", "notes.txt"] => Ok(PathBuf::from("settings.toml")); "one profile among other files")]
#[test_case(&["a.toml", "b.toml"] => Err(false); "two profiles")]
fn picks_the_profile_on_open(files: &[&str]) -> Result<PathBuf, bool> {
    // Arrange
    let folder = tempfile::tempdir().unwrap();
    for file in files {
        std::fs::write(folder.path().join(file), "fps_limit = 30\n").unwrap();
    }

    // Act
    let found = profile_on_open(folder.path());

    // Assert, with the expected value checked by test_case: the file name, or whether the
    // error says none was found
    found
        .map(|(path, _, _)| PathBuf::from(path.file_name().unwrap()))
        .map_err(|message| message.starts_with("No settings file found"))
}

#[test]
fn profile_on_open_warns_about_misplaced_keys() {
    // Arrange
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(
        folder.path().join("settings.toml"),
        "[capture_region]\nx = 0\ny = 0\nwidth = 640\nheight = 480\nfps_limit = 30\n",
    )
    .unwrap();

    // Act
    let (_, _, warnings) = profile_on_open(folder.path()).unwrap();

    // Assert
    assert_eq!(
        warnings,
        ["'fps_limit' is inside [capture_region], where it's ignored. Move it above the [capture_region] line."]
    );
}

#[test]
fn new_profile_has_autosplits_region() {
    // Act
    let document = Document::untitled();

    // Assert
    let region = document.profile.capture_region;
    assert_eq!((region.x, region.y, region.width, region.height), (0, 0, 640, 480));
}

#[test]
fn new_profile_is_untitled() {
    // Act
    let document = Document::untitled();

    // Assert
    assert_eq!(document.name(), "Untitled");
}

#[test]
fn saving_clears_changes() {
    // Arrange
    let mut document = Document::untitled();
    document.profile.fps_limit = 30;
    let edited = document.has_changes();

    // Act
    document.saved(PathBuf::from("/splits/oot.toml"), document.to_save());

    // Assert
    assert_eq!((edited, document.has_changes()), (true, false));
}

#[test]
fn saved_profiles_capture_from_a_device() {
    // Arrange
    let document = Document::new(UserProfile::default(), None);

    // Act
    let saved = document.to_save();

    // Assert
    assert_eq!(saved.capture_method, VIDEO_CAPTURE_DEVICE);
}

#[test_case(Some("/splits/oot.toml") => PathBuf::from("/splits"); "profile's folder")]
#[test_case(None => PathBuf::from("/exe"); "executable's folder for a new profile")]
fn reads_relative_folders_from(path: Option<&str>) -> PathBuf {
    // Arrange
    let document = Document::new(UserProfile::default(), path.map(PathBuf::from));

    // Act, with the expected value checked by test_case
    document.folder(Path::new("/exe"))
}

#[test]
fn first_message_shows_at_once() {
    // Arrange
    let mut queue = MessageQueue::default();

    // Act
    let shown = queue.push(Message::error("first"));

    // Assert
    assert_eq!(shown.map(|shown| (shown.text, shown.buttons)), Some(("first".to_owned(), Buttons::Ok)));
}

#[test]
fn second_message_waits() {
    // Arrange
    let mut queue = MessageQueue::default();
    queue.push(Message::error("first"));

    // Act
    let shown = queue.push(Message::error("second"));

    // Assert
    assert_eq!(shown, None);
}

#[test_case(Some(0); "answering")]
#[test_case(None; "closing")]
fn answering_shows_the_next_message(button: Option<usize>) {
    // Arrange
    let mut queue = MessageQueue::default();
    queue.push(Message::error("first"));
    queue.push(Message::error("second"));

    // Act
    let (_, next) = queue.answer(button);

    // Assert
    assert_eq!(next.map(|shown| (shown.text, shown.buttons)), Some(("second".to_owned(), Buttons::Ok)));
}

#[test_case(Some(0) => Some(Answer::Yes); "yes")]
#[test_case(Some(1) => Some(Answer::No); "no")]
#[test_case(Some(2) => Some(Answer::Cancel); "cancel")]
#[test_case(None => Some(Answer::Cancel); "closed")]
fn questions_get_their_answer(button: Option<usize>) -> Option<Answer> {
    // Arrange
    let mut queue = MessageQueue::default();
    let answer = Rc::new(Cell::new(None));
    let given = answer.clone();
    queue.push(Message::question("Save?", move |answer| given.set(Some(answer))));

    // Act
    let (answered, _) = queue.answer(button);
    if let Some((answered, reply)) = answered {
        answered(reply);
    }

    // Assert, with the expected value checked by test_case
    answer.get()
}

#[test_case(Some(0) => Some(Answer::Yes); "the first button")]
#[test_case(Some(1) => Some(Answer::No); "the second button")]
#[test_case(Some(2) => Some(Answer::Other); "the third button")]
#[test_case(Some(3) => Some(Answer::Cancel); "cancel")]
#[test_case(None => Some(Answer::Cancel); "closed")]
fn questions_with_four_buttons_get_their_answer(button: Option<usize>) -> Option<Answer> {
    // Arrange
    let mut queue = MessageQueue::default();
    let answer = Rc::new(Cell::new(None));
    let given = answer.clone();
    let labels = ["Back Up", "Keep", "Delete", "Cancel"];
    queue.push(Message::choice4("Back them up?", labels, 0, move |answer| given.set(Some(answer))));

    // Act
    let (answered, _) = queue.answer(button);
    if let Some((answered, reply)) = answered {
        answered(reply);
    }

    // Assert, with the expected value checked by test_case
    answer.get()
}

fn devices() -> Vec<DeviceInfo> {
    vec![DeviceInfo { index: 0, name: "Webcam".into() }, DeviceInfo { index: 3, name: "OBS Virtual Camera".into() }]
}

#[test_case(SettingEdit::FpsLimit(19) => false; "fps below 20")]
#[test_case(SettingEdit::FpsLimit(241) => false; "fps above 240")]
#[test_case(SettingEdit::FpsLimit(144) => true; "fps in range")]
#[test_case(SettingEdit::DefaultSimilarityThreshold(1.5) => false; "threshold above 1")]
#[test_case(SettingEdit::DefaultSimilarityThreshold(0.95) => true; "threshold")]
#[test_case(SettingEdit::DefaultDelayTime(-1.0) => false; "negative delay")]
#[test_case(SettingEdit::DefaultPauseTime(f64::INFINITY) => false; "endless pause")]
#[test_case(SettingEdit::LiveSplitOnePort(0.0) => false; "port 0")]
#[test_case(SettingEdit::LiveSplitOnePort(16834.0) => true; "port")]
#[test_case(SettingEdit::LiveSplitOnePort(65536.0) => false; "port above 65535")]
#[test_case(SettingEdit::CaptureDevice(-1) => false; "no device picked")]
#[test_case(SettingEdit::CaptureDevice(5) => false; "device gone")]
fn validates_settings(edit: SettingEdit) -> bool {
    // Arrange
    let mut profile = UserProfile::default();

    // Act, with the expected value checked by test_case
    apply(&mut profile, edit, &devices())
}

#[test]
fn invalid_setting_leaves_the_profile() {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    apply(&mut profile, SettingEdit::DefaultSimilarityThreshold(2.0), &devices());

    // Assert
    assert_eq!(profile, UserProfile::default());
}

#[test]
fn threshold_steps_keep_two_decimals() {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    apply(&mut profile, SettingEdit::DefaultSimilarityThreshold(0.9 + 0.01 + 0.01 + 0.01), &devices());

    // Assert
    assert_eq!(profile.default_similarity_threshold, 0.93);
}

#[test]
fn picking_a_device_saves_its_name_and_number() {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    apply(&mut profile, SettingEdit::CaptureDevice(1), &devices());

    // Assert
    assert_eq!(
        (profile.capture_device_name.as_str(), profile.capture_device_id, profile.capture_method.as_str()),
        ("OBS Virtual Camera", 3, VIDEO_CAPTURE_DEVICE)
    );
}

#[test_case("", -1, VIDEO_CAPTURE_DEVICE => Some(("OBS Virtual Camera".to_owned(), 3)); "no device")]
#[test_case("", -1, "" => Some(("OBS Virtual Camera".to_owned(), 3)); "no capture method")]
#[test_case("Elgato", -1, VIDEO_CAPTURE_DEVICE => None; "device not connected")]
#[test_case("", 3, VIDEO_CAPTURE_DEVICE => None; "device by number")]
#[test_case("", -1, "BITBLT" => None; "window capture method")]
fn listing_devices_picks_obs_for_a_profile_without_one(
    name: &str,
    id: i64,
    capture_method: &str,
) -> Option<(String, i64)> {
    // Arrange
    let mut profile = UserProfile {
        capture_device_name: name.into(),
        capture_device_id: id,
        capture_method: capture_method.into(),
        ..UserProfile::default()
    };

    // Act
    let picked = pick_default_device(&mut profile, &devices());

    // Assert, with the expected value checked by test_case
    picked.then_some((profile.capture_device_name, profile.capture_device_id))
}

#[test]
fn without_obs_the_first_device_is_picked() {
    // Arrange
    let mut profile = UserProfile::default();
    let devices = [DeviceInfo { index: 0, name: "Webcam".into() }, DeviceInfo { index: 1, name: "Elgato".into() }];

    // Act
    let picked = pick_default_device(&mut profile, &devices);

    // Assert
    assert_eq!((picked, profile.capture_device_name.as_str(), profile.capture_device_id), (true, "Webcam", 0));
}

#[test]
fn listing_no_devices_picks_none() {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    let picked = pick_default_device(&mut profile, &[]);

    // Assert
    assert_eq!((picked, profile), (false, UserProfile::default()));
}

#[test]
fn screenshot_commands_are_in_autosplits_order() {
    // Arrange
    let mut profile = UserProfile::default();
    let edit = SettingEdit::ScreenshotOn {
        start: true,
        split: true,
        reset: false,
        skip: true,
        undo: false,
        pause: true,
        dummy: false,
        below: false,
        delay: false,
    };

    // Act
    apply(&mut profile, edit, &devices());

    // Assert
    assert_eq!(profile.screenshot_on, [Command::Split, Command::Start, Command::Pause, Command::Skip]);
}

#[test_case(true, false, false => (true, false, false); "dummy")]
#[test_case(false, true, false => (false, true, false); "below threshold")]
#[test_case(false, false, true => (false, false, true); "delay")]
fn screenshot_on_dummy_below_and_delay_go_in_their_own_settings(
    dummy: bool,
    below: bool,
    delay: bool,
) -> (bool, bool, bool) {
    // Arrange: one on at a time, and none of AutoSplit's
    let mut profile = UserProfile::default();
    let edit = SettingEdit::ScreenshotOn {
        start: false,
        split: false,
        reset: false,
        skip: false,
        undo: false,
        pause: false,
        dummy,
        below,
        delay,
    };

    // Act
    apply(&mut profile, edit, &devices());

    // Assert, with the expected value checked by test_case
    assert_eq!(profile.screenshot_on, []);
    (profile.screenshot_on_dummy, profile.screenshot_on_below, profile.screenshot_on_delay)
}

#[test_case(1 => TimerConnection::LiveSplitOne; "livesplit one")]
#[cfg_attr(target_os = "linux", test_case(2 => TimerConnection::Molok; "molok"))]
#[test_case(0 => TimerConnection::Hotkeys; "hotkeys")]
fn timer_connection(index: i32) -> TimerConnection {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    apply(&mut profile, SettingEdit::TimerConnection(index), &devices());

    // Assert, with the expected value checked by test_case
    profile.timer_connection
}

#[test_case(keyboard::KeyCode::KeyA => Some(KeyCode::KeyA); "letter")]
#[test_case(keyboard::KeyCode::Numpad1 => Some(KeyCode::Numpad1); "keypad digit")]
#[test_case(keyboard::KeyCode::NumpadDecimal => Some(KeyCode::NumpadDecimal); "keypad decimal")]
#[test_case(keyboard::KeyCode::F12 => Some(KeyCode::F12); "function key")]
#[test_case(keyboard::KeyCode::PageUp => Some(KeyCode::PageUp); "named key")]
#[test_case(keyboard::KeyCode::SuperLeft => Some(KeyCode::MetaLeft); "left windows key")]
#[test_case(keyboard::KeyCode::SuperRight => Some(KeyCode::MetaRight); "right windows key")]
#[test_case(keyboard::KeyCode::ControlLeft => Some(KeyCode::ControlLeft); "control")]
fn reads_winit_keys(code: keyboard::KeyCode) -> Option<KeyCode> {
    // Act, with the expected value checked by test_case
    key_code(code)
}

#[test]
fn log_keeps_the_newest_lines() {
    // Arrange
    let mut log = LogLines::default();

    // Act
    for line in 0..LOG_LINES + 5 {
        log.push(line.to_string());
    }

    // Assert: a line each, without one after the last
    let text = log.text();
    assert_eq!((text.starts_with("5\n6\n"), text.ends_with(&format!("\n{}", LOG_LINES + 4))), (true, true));
}

#[test_case(0 => (true, VIDEO_CAPTURE_DEVICE.to_owned()); "video capture device")]
#[test_case(1 => (true, "BITBLT".to_owned()); "the unsupported method keeps the profile's")]
fn picking_a_capture_method(index: i32) -> (bool, String) {
    // Arrange
    let mut profile = UserProfile { capture_method: "BITBLT".into(), ..UserProfile::default() };

    // Act
    let applied = apply(&mut profile, SettingEdit::CaptureMethod(index), &devices());

    // Assert, with the expected value checked by test_case
    (applied, profile.capture_method)
}

#[test_case(10.004 => 10.0; "rounds down")]
#[test_case(10.126 => 10.13; "rounds up to two decimals")]
fn pause_time_keeps_two_decimals(seconds: f64) -> f64 {
    // Arrange
    let mut profile = UserProfile::default();

    // Act
    apply(&mut profile, SettingEdit::DefaultPauseTime(seconds), &devices());

    // Assert, with the expected value checked by test_case
    profile.default_pause_time
}

#[test]
fn choices_have_their_labels_and_default() {
    // Arrange
    let mut queue = MessageQueue::default();

    // Act
    let shown = queue.push(Message::choice("Delete them?", ["Delete", "Keep", "Cancel"], 1, |_| {})).unwrap();

    // Assert
    assert_eq!((shown.labels, shown.default), (["Delete", "Keep", "Cancel", ""], 1));
}

#[test]
fn a_message_shows_its_list_only_when_asked() {
    // Arrange
    let mut queue = MessageQueue::default();
    let message = Message::choice("Delete them?", ["Delete", "Keep", "Cancel"], 1, |_| {});

    // Act
    let shown = queue.push(message.with_details("2 files", "43_Ganon.png\n44_Ganon.png")).unwrap();

    // Assert
    assert_eq!((shown.details_label.as_str(), shown.details.as_str()), ("2 files", "43_Ganon.png\n44_Ganon.png"));
}

#[test]
fn choices_with_four_buttons_have_their_labels_and_default() {
    // Arrange
    let mut queue = MessageQueue::default();
    let labels = ["Back Up", "Keep", "Delete", "Cancel"];

    // Act: a default that isn't the first button, which a box gets without one
    let shown = queue.push(Message::choice4("Back them up?", labels, 2, |_| {})).unwrap();

    // Assert
    assert_eq!((shown.labels, shown.default, shown.buttons), (labels, 2, Buttons::Choice4));
}

fn shown(capture_method: &str, devices: &[DeviceInfo], scanning: bool) -> Shown {
    let profile = UserProfile {
        capture_method: capture_method.into(),
        capture_device_name: "OBS Virtual Camera".into(),
        ..UserProfile::default()
    };
    Shown::new(&profile, devices, scanning, TimerLink::Hotkeys)
}

#[test_case(VIDEO_CAPTURE_DEVICE, false, false => ""; "devices listed")]
#[test_case(VIDEO_CAPTURE_DEVICE, true, false => "Scanning for existing devices..."; "scanning")]
#[test_case(VIDEO_CAPTURE_DEVICE, false, true => "No device found."; "none found")]
#[test_case("BITBLT", false, false => "Select \"Video Capture Device\" above"; "window capture method")]
fn device_placeholder(capture_method: &str, scanning: bool, no_devices: bool) -> &'static str {
    // Arrange
    let devices = if no_devices { Vec::new() } else { devices() };

    // Act, with the expected value checked by test_case
    shown(capture_method, &devices, scanning).device_placeholder
}

#[test_case(VIDEO_CAPTURE_DEVICE => (vec!["Video Capture Device (see below)".to_owned()], 0); "video capture device")]
#[test_case("BITBLT" => (vec!["Video Capture Device (see below)".to_owned(), "BitBlt (not supported)".to_owned()], 1); "window capture method")]
fn capture_methods(capture_method: &str) -> (Vec<String>, i32) {
    // Act
    let shown = shown(capture_method, &devices(), false);

    // Assert, with the expected value checked by test_case
    (shown.capture_methods, shown.capture_method_index)
}

#[test]
fn selects_the_profiles_device() {
    // Act
    let shown = shown(VIDEO_CAPTURE_DEVICE, &devices(), false);

    // Assert
    assert_eq!(shown.device_index, 1);
}

#[test]
fn missing_device_is_listed_as_not_connected() {
    // Arrange
    let webcam = [DeviceInfo { index: 0, name: "Webcam".into() }];

    // Act
    let shown = shown(VIDEO_CAPTURE_DEVICE, &webcam, false);

    // Assert
    assert_eq!(
        (shown.device_names, shown.device_index),
        (vec!["Webcam".to_owned(), "OBS Virtual Camera (not connected)".to_owned()], 1)
    );
}

#[test_case(TimerConnection::Hotkeys => 0; "hotkeys")]
#[test_case(TimerConnection::LiveSplitOne => 1; "livesplit one")]
#[cfg_attr(target_os = "linux", test_case(TimerConnection::Molok => 2; "molok"))]
#[cfg_attr(not(target_os = "linux"), test_case(TimerConnection::Molok => 0; "molok shows hotkeys off linux"))]
fn timer_connection_index(connection: TimerConnection) -> i32 {
    // Arrange
    let profile = UserProfile { timer_connection: connection, ..UserProfile::default() };

    // Act, with the expected value checked by test_case
    Shown::new(&profile, &[], false, TimerLink::from(connection)).timer_connection
}

#[test]
fn default_comparison_method_list_names_every_method_in_index_order() {
    use slint::Model;

    // Act
    let names: Vec<String> = comparison_method_names().iter().map(|name| name.to_string()).collect();

    // Assert
    assert_eq!(names, ["L2 Norm", "Histograms", "pHash", "SSIM", "Edges"]);
}

#[test_case(4 => 4; "edges, the last method")]
#[test_case(7 => -1; "an index that names no method")]
fn default_comparison_method_index(method: i64) -> i32 {
    // Arrange
    let profile = UserProfile { default_comparison_method: method, ..UserProfile::default() };

    // Act, with the expected value checked by test_case
    Shown::new(&profile, &[], false, TimerLink::Hotkeys).comparison_method_index
}

#[test]
fn hotkeys_note_when_livesplit_controls_the_timer() {
    // Act
    let shown = Shown::new(&UserProfile::default(), &[], false, TimerLink::AutoControlled);

    // Assert
    assert_eq!(
        shown.hotkeys_note,
        "LiveSplit or LiveSplit One controls the timer, so only the screenshot, auto reset and record screenshots \
         hotkeys are used."
    );
}

fn pixels(red: u8) -> Picture {
    let mut pixels = Pixels::new(1, 1);
    pixels.make_mut_bytes().copy_from_slice(&[red, 0, 0, 255]);
    Picture::Show(pixels)
}

fn red(picture: &Picture) -> Option<u8> {
    match picture {
        Picture::Show(pixels) => Some(pixels.as_bytes()[0]),
        Picture::Clear => Some(0),
        Picture::Keep => None,
    }
}

#[test_case(pixels(1), Picture::Keep => Some(1); "keeps the older picture")]
#[test_case(pixels(1), pixels(2) => Some(2); "newer picture wins")]
fn merging_updates_keeps_the_newest_picture(older: Picture, newer: Picture) -> Option<u8> {
    // Arrange
    let older = Update { live: older, ..Update::default() };
    let newer = Update { live: newer, ..Update::default() };

    // Act
    let merged = newer.after(older);

    // Assert, with the expected value checked by test_case
    red(&merged.live)
}

#[test]
fn merging_updates_keeps_the_newest_tiles() {
    // Arrange
    let older = Update {
        texts: None,
        live: Picture::Keep,
        current: Picture::Keep,
        tiles: [pixels(1), pixels(2), pixels(3), Picture::Keep],
        ..Update::default()
    };
    let newer = Update {
        texts: None,
        live: Picture::Keep,
        current: Picture::Keep,
        tiles: [Picture::Keep, pixels(4), Picture::Clear, Picture::Keep],
        ..Update::default()
    };

    // Act
    let merged = newer.after(older);

    // Assert
    assert_eq!(merged.tiles.each_ref().map(red), [Some(1), Some(4), Some(0), None]);
}

#[test_case(1, 1 => Some(2); "same request merges")]
#[test_case(1, 2 => None; "an older request's part is dropped")]
fn merging_updates_drops_the_testers_part_of_an_older_request(older: u64, newer: u64) -> Option<u8> {
    // Arrange
    let older = TesterUpdate { live: pixels(2), request: older, ..TesterUpdate::default() };
    let newer = TesterUpdate { request: newer, ..TesterUpdate::default() };

    // Act
    let merged = newer.after(older);

    // Assert, with the expected value checked by test_case
    red(&merged.live)
}

fn kept(cleared: bool, captions: &[&str]) -> KeptFrames {
    let frame = || Some(Pixels::new(1, 1));
    KeptFrames { cleared, added: captions.iter().map(|caption| (frame(), (*caption).to_owned())).collect() }
}

#[test_case(kept(false, &["a"]), kept(false, &["b"]) => (false, "a b".to_owned()); "newer frames come after")]
#[test_case(kept(true, &["a"]), kept(false, &["b"]) => (true, "a b".to_owned()); "older clear stays")]
#[test_case(kept(false, &["a"]), kept(true, &["b"]) => (true, "b".to_owned()); "newer clear drops the older frames")]
fn merging_kept_frames(older: KeptFrames, newer: KeptFrames) -> (bool, String) {
    // Act
    let merged = newer.after(older);

    // Assert, with the expected value checked by test_case
    (merged.cleared, merged.added.into_iter().map(|(_, caption)| caption).collect::<Vec<_>>().join(" "))
}

#[test_case(TimerConnection::LiveSplitOne, TimerLink::Hotkeys => true; "switch waiting for the run")]
#[test_case(TimerConnection::Hotkeys, TimerLink::Hotkeys => false; "same connection")]
#[test_case(TimerConnection::LiveSplitOne, TimerLink::AutoControlled => false; "livesplit controls the timer")]
fn timer_connection_waiting(connection: TimerConnection, link: TimerLink) -> bool {
    // Arrange
    let profile = UserProfile { timer_connection: connection, ..UserProfile::default() };

    // Act, with the expected value checked by test_case
    Shown::new(&profile, &[], false, link).timer_connection_waiting
}

const SECOND_SCREEN: Area = Area { x: 1920, y: 0, width: 2560, height: 1440 };

#[test_case(Area { x: 2500, y: 400, width: 600, height: 500 }, None => (2600, 450); "centered over the main window")]
#[test_case(Area { x: 2500, y: 400, width: 600, height: 500 }, Some(SECOND_SCREEN) => (2600, 450); "on the main window's screen")]
#[test_case(Area { x: 1920, y: 0, width: 200, height: 100 }, Some(SECOND_SCREEN) => (1920, 0); "kept inside the top left")]
#[test_case(Area { x: 4280, y: 1240, width: 200, height: 200 }, Some(SECOND_SCREEN) => (4080, 1040); "kept inside the bottom right")]
fn opens_over_the_main_window(main: Area, screen: Option<Area>) -> (i32, i32) {
    centered_over(main, 400, 400, screen)
}

#[test]
fn window_bigger_than_the_screen_keeps_its_corner_on_it() {
    assert_eq!(centered_over(SECOND_SCREEN, 3000, 2000, Some(SECOND_SCREEN)), (1920, 0));
}

#[test_case(Area { x: 2000, y: 100, width: 800, height: 450 } => (2800, 100); "on the right")]
#[test_case(Area { x: 3600, y: 100, width: 800, height: 450 } => (2600, 100); "on the left when the right is off screen")]
#[test_case(Area { x: 2600, y: 1200, width: 800, height: 450 } => (3400, 1040); "kept inside the bottom")]
#[test_case(Area { x: 2400, y: 100, width: 1900, height: 450 } => (2850, 125); "centered when neither side fits")]
fn tester_opens_beside_the_main_window(main: Area) -> (i32, i32) {
    beside(main, 1000, 400, Some(SECOND_SCREEN))
}

fn plan(names: &[&str], existing: &[&str]) -> WritePlan {
    plan_with_sources(names, existing, &[])
}

fn plan_with_sources(names: &[&str], existing: &[&str], sources: &[&str]) -> WritePlan {
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let existing: Vec<PathBuf> = existing.iter().map(PathBuf::from).collect();
    let sources: Vec<PathBuf> = sources.iter().map(PathBuf::from).collect();
    plan_writes(&names, &names, &existing, &sources, same_name)
}

fn same_name(name: &str, path: &Path) -> bool {
    path.file_name().is_some_and(|file_name| file_name == name)
}

#[test]
fn other_split_images_compared_for_the_same_split_arent_stale() {
    // Arrange: the preset compares two images for split 2, and has two reset images
    let preset: Vec<String> =
        ["reset_(0.9).png", "reset_2_(0.9).png", "02_Boss_(0.9).png", "02_Boss Alt_(0.9).png"].map(String::from).into();
    let existing: Vec<PathBuf> = preset.iter().map(PathBuf::from).collect();

    // Act: saving only the first of each
    let plan = plan_writes(&[preset[0].clone(), preset[2].clone()], &preset, &existing, &[], same_name);

    // Assert
    assert_eq!(plan.stale, Vec::<PathBuf>::new());
}

#[test_case(8, 8, 0, 0 => "8 screenshots set, one for each split. Save All writes their split images."; "one each")]
#[test_case(8, 8, 1, 0 => "8 screenshots set, one for each split that isn't a fade split. Save All writes their split images."; "one each past fades")]
#[test_case(8, 8, 0, 2 => "8 screenshots set, one for each split that's on. Save All writes their split images."; "one each past splits that are off")]
#[test_case(8, 8, 1, 2 => "8 screenshots set, one for each split that's on and isn't a fade split. Save All writes their split images."; "one each past both")]
#[test_case(5, 8, 0, 0 => "5 screenshots for 8 splits, set in order from the first. Save All writes their split images."; "fewer")]
#[test_case(5, 8, 0, 2 => "5 screenshots for the 8 splits that are on, set in order from the first. Save All writes their split images."; "fewer past splits that are off")]
fn picked_screenshots_say_which_splits_they_went_to(picked: usize, count: usize, fades: usize, off: usize) -> String {
    // Act, with the expected value checked by test_case
    screenshots_set_status(picked, count, fades, off)
}

#[test]
fn hidden_rows_take_no_place_and_are_skipped_by_up_and_down() {
    // Arrange: hidden first and between shown ones
    let shown = [false, true, false, true, true];

    // Act
    let places = row_places(&shown);

    // Assert
    let row = |hidden, place, above, below| RowPlace { hidden, place, above, below };
    assert_eq!(
        places,
        [
            row(true, 0, None, Some(1)),
            row(false, 0, None, Some(3)),
            row(true, 1, Some(1), Some(3)),
            row(false, 1, Some(1), Some(4)),
            row(false, 2, Some(3), None),
        ]
    );
}

#[test_case(0, 0 => "Every split is on."; "none off")]
#[test_case(1, 0 => "1 split is off."; "one off")]
#[test_case(3, 0 => "3 splits are off."; "several off")]
#[test_case(3, 1 => "3 splits are off, 1 still compared."; "one off still compared")]
fn the_strip_says_how_many_splits_are_off_and_still_compared(off: usize, kept: usize) -> String {
    // Act, with the expected value checked by test_case
    choice_summary(off, kept)
}

#[test]
fn images_of_splits_turned_off_are_found_by_number_and_name() {
    // Arrange: split 3 compares Boss and Boss Alt, under names from other settings too, among
    // others, like 03_Other from before a split was added above, and 03_Boss_2 of a split named
    // Boss_2
    let existing: Vec<PathBuf> = [
        "03_Boss_(0.9).png",
        "3_Boss.png",
        "03_Boss Alt_[1].png",
        "03_Bosses.png",
        "03_Boss_2.png",
        "03_Other.png",
        "04_Boss.png",
        "13_Boss.png",
        "003_SplitImage.png",
        "03_Boss.txt",
        "03_reset.png",
        "notes.png",
    ]
    .map(PathBuf::from)
    .into();

    // Act
    let images = images_of_splits(&existing, &[(3, "Boss"), (3, "Boss Alt")]);

    // Assert
    let expected = ["03_Boss_(0.9).png", "3_Boss.png", "03_Boss Alt_[1].png"].map(PathBuf::from);
    assert_eq!(images, expected);
}

#[test]
fn images_of_splits_are_found_by_their_contents_not_their_extension() {
    // Arrange: a PNG without an extension, and a file named like a PNG that isn't one
    let folder = tempfile::tempdir().unwrap();
    let image = folder.path().join("05_Boss");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();
    let not_image = folder.path().join("05_Boss.png");
    std::fs::write(&not_image, "not an image").unwrap();

    // Act
    let images = images_of_splits(&[image.clone(), not_image], &[(5, "Boss")]);

    // Assert
    assert_eq!(images, [image]);
}

#[test]
fn images_of_splits_match_names_in_either_unicode_form() {
    // Arrange: the split is named with a composed é, the file with e and a combining accent,
    // like a name made on a Mac
    let folder = tempfile::tempdir().unwrap();
    let image = folder.path().join("05_Cafe\u{301}_(0.9).png");
    std::fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();

    // Act
    let images = images_of_splits(std::slice::from_ref(&image), &[(5, "Caf\u{e9}")]);

    // Assert
    assert_eq!(images, [image]);
}

#[test]
fn saving_replaces_files_with_the_same_name() {
    // Act
    let plan = plan(&["05_Bottle_(0.93).png"], &["05_Bottle_(0.93).png", "06_Boss_(0.9).png"]);

    // Assert
    assert_eq!(plan, WritePlan { overwrites: vec!["05_Bottle_(0.93).png".into()], stale: vec![] });
}

#[test_case(&["05_Bottle_(0.93).png"], &["05_Bottle_(0.9).png"] => vec![PathBuf::from("05_Bottle_(0.9).png")]; "another threshold")]
#[test_case(&["05_Bottle_(0.93).png"], &["5_Bottle_(0.93).png"] => vec![PathBuf::from("5_Bottle_(0.93).png")]; "fewer digits")]
#[test_case(&["reset_(0.96).png"], &["reset_(0.9)_[1].png"] => vec![PathBuf::from("reset_(0.9)_[1].png")]; "reset image")]
#[test_case(&["05_Bottle_(0.93).png"], &["06_Boss_(0.9).png", "notes.txt", "base"] => Vec::<PathBuf>::new(); "other splits and files")]
fn saving_finds_older_images_of_the_same_splits(names: &[&str], existing: &[&str]) -> Vec<PathBuf> {
    // Act, with the expected value checked by test_case
    plan(names, existing).stale
}

#[test_case(&["05_Bottle_(0.93).png"] => vec![PathBuf::from("05_Bottle_(0.9).png")]; "its new image was written")]
#[test_case(&["06_Boss_(0.9).png"] => Vec::<PathBuf>::new(); "only another split's was")]
fn only_written_splits_lose_their_older_images(written: &[&str]) -> Vec<PathBuf> {
    // Arrange
    let stale = [PathBuf::from("05_Bottle_(0.9).png")];
    let written: Vec<PathBuf> = written.iter().map(PathBuf::from).collect();

    // Act
    stale_to_delete(&stale, &written)
}

#[test]
fn a_name_differing_only_in_case_is_replaced_or_stale_as_the_file_system_has_it() {
    // Arrange: an older image whose name only differs in the case of an accented letter
    let folder = tempfile::tempdir().unwrap();
    let old = folder.path().join("05_BOSSÉ_(0.9).png");
    std::fs::write(&old, b"old").unwrap();
    let name = "05_Bossé_(0.9).png";
    // Windows and macOS treat the names as one file, Linux usually as two
    let one_file = folder.path().join(name).exists();

    // Act
    let names = [name.to_owned()];
    let plan = plan_writes(&names, &names, std::slice::from_ref(&old), &[], |name, path| {
        writes_over(folder.path(), name, path)
    });

    // Assert
    if one_file {
        assert_eq!(plan, WritePlan { overwrites: vec!["05_BOSSÉ_(0.9).png".into()], stale: vec![] });
    } else {
        assert_eq!(plan, WritePlan { overwrites: vec![], stale: vec![old] });
    }
}

#[test]
fn the_image_written_is_never_deleted_as_stale() {
    // Arrange: written under a name the file system treats as the stale image's, or the same
    let folder = tempfile::tempdir().unwrap();
    let stale = folder.path().join("05_BOSSÉ_(0.9).png");
    std::fs::write(&stale, b"old").unwrap();
    std::fs::write(folder.path().join("05_Bossé_(0.9).png"), b"new").unwrap();
    let one_file = std::fs::read(&stale).unwrap() == b"new";
    let written = [folder.path().join("05_Bossé_(0.9).png")];

    // Act
    let deleted = stale_to_delete(std::slice::from_ref(&stale), &written);

    // Assert: deleted only when it's another file
    assert_eq!(deleted, if one_file { vec![] } else { vec![stale] });
}

#[test]
fn a_save_of_every_split_finds_old_images_whatever_their_number() {
    // Arrange: 43_Ganon is past the preset's last split, and 44_Ganon.bak is a PNG too, which
    // a folder load reads as a split image. notes.png isn't one
    let folder = tempfile::tempdir().unwrap();
    let png = b"\x89PNG\r\n\x1a\n";
    let files: [(&str, &[u8]); 7] = [
        ("42_Ganon_(0.69)_#300#_^1^_{b}.png", png),
        ("43_Ganon_(0.69)_#300#_^1^_{b}.png", png),
        ("44_Ganon.bak", png),
        ("001_SplitImage.png", png),
        ("picked.png", png),
        ("notes.png", b"not an image"),
        ("notes.txt", png),
    ];
    for (name, bytes) in files {
        std::fs::write(folder.path().join(name), bytes).unwrap();
    }
    let existing: Vec<PathBuf> = files.iter().map(|(name, _)| folder.path().join(name)).collect();
    let preset: Vec<String> = ["42_Ganon_(0.69)_#300#_^1^_{b}.png".to_owned()].into();

    // Sources are canonical, like `\\?\C:\...` on Windows, where the folder's own paths aren't
    let source = std::fs::canonicalize(folder.path().join("picked.png")).unwrap();

    // Act
    let old = old_images(&preset, &existing, &[source], same_name);

    // Assert: the preset's image, the screenshot, the source and files that aren't images stay
    let expected = ["43_Ganon_(0.69)_#300#_^1^_{b}.png", "44_Ganon.bak"].map(|name| folder.path().join(name));
    assert_eq!(old, expected);
}

/// `05_Bo?ss.png` with a `?` that isn't text: a Latin-1 byte on Linux, a lone surrogate on
/// Windows, which both allow in file names. macOS refuses such names, so there's none there.
#[cfg(not(target_os = "macos"))]
fn name_not_text() -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(b"05_Bo\xF6ss.png".to_vec())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let name: Vec<u16> = "05_Bo".encode_utf16().chain([0xD800]).chain("ss.png".encode_utf16()).collect();
        std::ffi::OsString::from_wide(&name)
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_backed_up_image_keeps_a_name_that_isnt_text() {
    // Arrange
    let folder = tempfile::tempdir().unwrap();
    let name = name_not_text();
    let image = folder.path().join(&name);
    std::fs::write(&image, "old").unwrap();

    // Act
    let (backup, moved, error) = move_to_backup(folder.path(), &[image], "2026-11-27_120000_UTC");

    // Assert
    assert_eq!((moved, error), (1, None));
    assert_eq!(std::fs::read_to_string(backup.join(&name)).unwrap(), "old");
}

#[test]
fn deleting_old_images_skips_ones_already_gone_and_says_why_others_failed() {
    // Arrange: one to delete, one deleted by hand meanwhile, then a folder, which can't be
    // deleted as a file
    let folder = tempfile::tempdir().unwrap();
    let old = folder.path().join("43_Ganon.png");
    std::fs::write(&old, "old").unwrap();
    let gone = folder.path().join("19_Hookshot.png");
    let stuck = folder.path().join("20_Stuck.png");
    std::fs::create_dir(&stuck).unwrap();

    // Act
    let (deleted, errors) = delete_images(&[old.clone(), gone, stuck.clone()]);

    // Assert
    assert_eq!((deleted, old.exists(), errors.len()), (1, false, 1));
    assert!(errors[0].starts_with(&format!("Couldn't delete {}: ", stuck.display())), "{errors:?}");
}

#[cfg(unix)]
#[test]
fn a_link_among_old_images_is_backed_up_not_the_file_it_points_to() {
    // Arrange: an old image kept outside the folder, linked into it under an older name
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("boss.png");
    std::fs::write(&target, b"\x89PNG\r\n\x1a\n").unwrap();
    let folder = tempfile::tempdir().unwrap();
    let link = folder.path().join("07_Boss_(0.9).png");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let existing = autosplit_core::split_folder::user_files(folder.path()).unwrap();
    let preset = ["07_Boss_(0.95).png".to_owned()];

    // Act
    let old = old_images(&preset, &existing, &[], same_name);
    let (backup, moved, error) = move_to_backup(folder.path(), &old, "2026-11-27_120000_UTC");

    // Assert: the link moved, and the file it points to is still where it was
    assert_eq!((old, moved, error), (vec![link], 1, None));
    assert!(std::fs::symlink_metadata(backup.join("07_Boss_(0.9).png")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read(&target).unwrap(), b"\x89PNG\r\n\x1a\n");
}

#[test_case(&[] => vec!["05_Boss_(0.9).png", "05_Other.png", "19_Hookshot_(0.93).png", "reset_(0.9).png"]; "every split saved")]
#[test_case(&[("05_Boss_(0.95).png", "Boss")] => vec!["05_Other.png", "19_Hookshot_(0.93).png", "reset_(0.9).png"]; "a numbered split keeps its image under an older name")]
#[test_case(&[("reset_(0.98)_[0].png", "reset")] => vec!["05_Boss_(0.9).png", "05_Other.png", "19_Hookshot_(0.93).png"]; "a reset split keeps the older reset images")]
fn splits_left_unsaved_keep_their_older_images(kept: &[(&str, &str)]) -> Vec<&'static str> {
    // Arrange: 05_Other has split 5's number but another name
    let old = ["05_Boss_(0.9).png", "05_Other.png", "19_Hookshot_(0.93).png", "reset_(0.9).png"].map(PathBuf::from);

    // Act
    let cleared = images_to_clear(&old, kept);

    // Assert: as names, checked by test_case
    let names = ["05_Boss_(0.9).png", "05_Other.png", "19_Hookshot_(0.93).png", "reset_(0.9).png"];
    names.into_iter().filter(|name| cleared.contains(&PathBuf::from(name))).collect()
}

#[test_case(&["03_EnterDeku_(0.97).png"] => vec!["reset.png", "start_auto_splitter.png"]; "the preset has neither")]
#[test_case(&["reset_(0.98)_[0].png", "03_EnterDeku_(0.97).png"] => vec!["start_auto_splitter.png"]; "the preset has its own reset image")]
fn reset_and_start_images_the_preset_has_none_of_are_named(preset: &[&str]) -> Vec<&'static str> {
    // Arrange: a numbered image is never one of them
    let old = ["03_Other.png", "reset.png", "start_auto_splitter.png"].map(PathBuf::from);
    let preset: Vec<String> = preset.iter().map(|name| (*name).to_owned()).collect();

    // Act
    let lone = lone_keyword_images(&old, &preset);

    // Assert: as names, checked by test_case
    ["03_Other.png", "reset.png", "start_auto_splitter.png"]
        .into_iter()
        .filter(|name| lone.contains(&PathBuf::from(name)))
        .collect()
}

#[test]
fn old_images_move_into_a_backup_folder_of_their_own() {
    // Arrange: a backup from earlier that second, and an image deleted since it was listed
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("backup_2026-11-26_143005_UTC")).unwrap();
    std::fs::write(folder.path().join("backup_2026-11-26_143005_UTC").join("43_Ganon.png"), "earlier").unwrap();
    let old = folder.path().join("43_Ganon.png");
    std::fs::write(&old, "old").unwrap();
    let gone = folder.path().join("19_Hookshot.png");

    // Act
    let (backup, moved, error) = move_to_backup(folder.path(), &[gone, old.clone()], "2026-11-26_143005_UTC");

    // Assert
    assert_eq!((&backup, moved, error), (&folder.path().join("backup_2026-11-26_143005_UTC (1)"), 1, None));
    assert!(!old.exists());
    assert_eq!(std::fs::read_to_string(backup.join("43_Ganon.png")).unwrap(), "old");
    let earlier = folder.path().join("backup_2026-11-26_143005_UTC").join("43_Ganon.png");
    assert_eq!(std::fs::read_to_string(earlier).unwrap(), "earlier");
}

#[test_case(&["001.png"], &[], &[] => vec![PathBuf::from("001.png")]; "written from")]
#[test_case(&["001.png"], &["001.png"], &[] => Vec::<PathBuf>::new(); "also a failed one's")]
#[test_case(&["05_Boss.png"], &[], &["05_Boss.png"] => Vec::<PathBuf>::new(); "a split image of the preset")]
#[test_case(&["001.png", "001.png"], &[], &[] => vec![PathBuf::from("001.png")]; "once for two splits")]
fn moves_screenshots_only_of_written_split_images(done: &[&str], failed: &[&str], keep: &[&str]) -> Vec<PathBuf> {
    // Arrange
    let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();

    // Act
    screenshots_to_move(&paths(done), &paths(failed), &paths(keep))
}

#[test_case(&[false, false, false], 0 => Some(1); "the next split when none has a screenshot")]
#[test_case(&[false, true, true, false], 0 => Some(3); "past the splits made from their screenshot")]
#[test_case(&[false, true, true], 0 => None; "none left after it")]
fn a_grab_goes_on_to_the_next_split_left_to_grab(from_preset: &[bool], after: usize) -> Option<usize> {
    // Act, with the expected value checked by test_case
    next_to_grab(from_preset, after)
}

#[test_case(0, 3 => None; "a preset without screenshots says nothing")]
#[test_case(3, 0 => Some("3 splits have a screenshot. Click Save All.".to_owned()); "none left to grab")]
#[test_case(12, 13 => Some("12 splits have a screenshot for Save All, 13 left to grab.".to_owned()); "some left to grab")]
#[test_case(1, 2 => Some("1 split has a screenshot for Save All, 2 left to grab.".to_owned()); "one split with a screenshot")]
fn a_chosen_preset_says_which_splits_need_no_grab(with: usize, without: usize) -> Option<String> {
    // Act, with the expected value checked by test_case
    screenshots_status(with, without)
}

#[test_case(Some("picked/boss.png"), Some("preset/screenshots/Boss.png") => Some(PathBuf::from("preset/screenshots/Boss.png")); "the same screenshot, copied into the preset")]
#[test_case(Some("picked/other.png"), Some("picked/boss.png") => None; "another screenshot that gets the old one's name")]
#[test_case(Some("picked/boss.png"), None => None; "the screenshot removed")]
fn a_saved_mark_follows_its_screenshot_through_a_preset_save(old: Option<&str>, new: Option<&str>) -> Option<PathBuf> {
    // Arrange: a split image saved from picked/boss.png, the preset's screenshot at the time
    let saved_from = Path::new("picked/boss.png");

    // Act, with the expected value checked by test_case
    saved_from_after_preset_save(saved_from, old.map(Path::new), new.map(Path::new))
}

#[test]
fn moving_to_base_keeps_screenshots_already_there() {
    // Arrange: a screenshot number used again after the first one moved
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("base")).unwrap();
    std::fs::write(folder.path().join("base").join("001_SplitImage.png"), "first").unwrap();
    let shot = folder.path().join("001_SplitImage.png");
    std::fs::write(&shot, "second").unwrap();

    // Act
    let (moves, error) = move_to_base(folder.path(), std::slice::from_ref(&shot));

    // Assert
    let moved_to = folder.path().join("base").join("001_SplitImage (1).png");
    assert_eq!((moves, error), (vec![(shot, moved_to.clone())], None));
    assert_eq!(std::fs::read_to_string(folder.path().join("base").join("001_SplitImage.png")).unwrap(), "first");
    assert_eq!(std::fs::read_to_string(moved_to).unwrap(), "second");
}

#[test]
fn moving_to_base_leaves_screenshots_from_other_folders() {
    // Arrange
    let folder = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let shot = elsewhere.path().join("001_SplitImage.png");
    std::fs::write(&shot, "shot").unwrap();

    // Act
    let (moves, error) = move_to_base(folder.path(), std::slice::from_ref(&shot));

    // Assert
    assert_eq!((moves, error), (Vec::new(), None));
    assert!(shot.is_file());
}

#[test]
fn screenshots_saved_from_are_not_older_images() {
    // Arrange: screenshots count from 001, so 002 looks like split 02's
    let names = ["01_Deku_(0.95).png", "02_Bottle_(0.93).png"];
    let existing = ["001_shot.png", "002_shot.png", "02_Bottle_(0.9).png"];

    // Act
    let plan = plan_with_sources(&names, &existing, &["001_shot.png", "002_shot.png"]);

    // Assert
    assert_eq!(plan.stale, vec![PathBuf::from("02_Bottle_(0.9).png")]);
}

#[test]
fn screenshots_are_not_older_images() {
    // Act
    let plan = plan(&["02_Bottle_(0.93).png"], &["002_SplitImage.png"]);

    // Assert
    assert_eq!(plan.stale, Vec::<PathBuf>::new());
}

#[test]
fn thumbnails_are_the_whole_shot_shrunk_and_opaque() {
    // Arrange: blue on the left, green on the right, half transparent
    let shot = autosplit_core::image::BgraImage::from_raw(
        4,
        2,
        (0..8).flat_map(|i| if i % 4 < 2 { [255, 0, 0, 128] } else { [0, 255, 0, 128] }).collect(),
    );

    // Act
    let thumb = thumbnail(shot.view());

    // Assert: the corners keep their colors, nothing's masked away
    let pixels = thumb.as_slice();
    let (width, height) = THUMB_SIZE;
    let rgba = |index: usize| [pixels[index].r, pixels[index].g, pixels[index].b, pixels[index].a];
    assert_eq!(
        ((thumb.width() as usize, thumb.height() as usize), rgba(0), rgba(width * height - 1)),
        (THUMB_SIZE, [0, 0, 255, 255], [0, 255, 0, 255])
    );
}

#[test_case("001_SplitImage.png" => false; "screenshot")]
#[test_case("013_SplitImage - Kopi.png" => false; "copied screenshot")]
#[test_case("boss fight.png" => false; "any picture")]
#[test_case("Bottle_(0.93).png" => true; "a threshold")]
#[test_case("reset.png" => true; "reset image")]
#[test_case("Dummy_{d}.png" => true; "flags only")]
#[test_case("03_EnterDeku.png" => true; "number and name, default threshold")]
#[test_case("Copy of 000_SplitImage(1).png" => false; "numbered copy, which reads as a threshold")]
#[test_case("000_SplitImage (2) [3].png" => false; "copy with more brackets")]
fn screenshots_dont_look_like_split_images(name: &str) -> bool {
    // Act, with the expected value checked by test_case
    looks_made(name)
}

#[test]
fn saved_marks_come_back_when_a_name_changes_back() {
    // Arrange: two saved split images
    let folder = tempfile::tempdir().unwrap();
    let saved: Vec<Option<PathBuf>> = ["00_A_(0.95).png", "01_B_(0.95).png"]
        .map(|name| {
            std::fs::write(folder.path().join(name), "png").unwrap();
            Some(folder.path().join(name))
        })
        .into();
    let names = |names: [&str; 2]| names.map(String::from).to_vec();

    // Act: a split is added in front, then removed again
    let added = saves_in_place(&saved, &names(["01_A_(0.95).png", "02_B_(0.95).png"]), Some(folder.path()));
    let removed = saves_in_place(&saved, &names(["00_A_(0.95).png", "01_B_(0.95).png"]), Some(folder.path()));

    // Assert
    assert_eq!((added, removed), (vec![false, false], vec![true, true]));
}

#[test]
fn saved_marks_only_count_in_the_split_image_folder() {
    // Arrange
    let (folder, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let path = folder.path().join("00_A_(0.95).png");
    std::fs::write(&path, "png").unwrap();
    let names = vec!["00_A_(0.95).png".to_owned()];

    // Act
    let marks = [Some(folder.path()), Some(other.path()), None]
        .map(|folder| saves_in_place(&[Some(path.clone())], &names, folder));

    // Assert
    assert_eq!(marks, [vec![true], vec![false], vec![false]]);
}

#[test_case(&["MM", "OoT", "OoT", "SM"], "OoT", 1, 1 => 2; "the one that took its place")]
#[test_case(&["MM", "OoT", "OoT", "SM"], "OoT", 2, 1 => 2; "the game's last when it was last")]
#[test_case(&["MM", "SM", "SM"], "OoT", 0, 1 => 1; "the next game when the game is empty")]
#[test_case(&["MM", "OoT"], "SM", 0, 2 => 1; "the last game when it was the last game")]
#[test_case(&[], "OoT", 0, 0 => 0; "nothing left")]
fn after_a_delete_the_preset_next_to_it_shows(games: &[&str], game: &str, place: usize, game_place: usize) -> usize {
    // Act, with the expected value checked by test_case
    preset_after_delete(games, &DeletedPreset { game: game.into(), place, game_place })
}

/// Presets in folders named after them, of the games `games`, in that order.
fn preset_list(presets: &[(&str, &str)]) -> PresetList {
    let loaded = presets.iter().map(|&(game, name)| LoadedPreset {
        folder: PathBuf::from(format!("presets/{name}")),
        preset: Preset { name: name.into(), game: game.into(), ..Preset::default() },
    });
    PresetList::new(loaded.collect())
}

#[test]
fn games_spelled_differently_are_listed_once() {
    // Arrange
    let presets = preset_list(&[("Mario", "Any%"), ("Zelda", "Any%"), ("zelda ", "100%"), ("Zelda", "MST")]);

    // Act
    let games = presets.games();

    // Assert
    assert_eq!(
        (games, presets.presets_of("ZELDA"), presets.game_index("zelda")),
        (vec!["Mario", "Zelda"], vec![1, 2, 3], Some(1))
    );
}

#[test]
fn a_deleted_presets_neighbor_shows_after_reading_them_again() {
    // Arrange: the second of Zelda's presets is deleted
    let before = preset_list(&[("Mario", "Any%"), ("Zelda", "Any%"), ("Zelda", "MST"), ("Zelda", "NMS")]);
    let deleted = before.place(2);
    let after = preset_list(&[("Mario", "Any%"), ("Zelda", "Any%"), ("Zelda", "NMS")]);

    // Act
    let next = after.after_delete(&deleted);

    // Assert: the one that took its place
    assert_eq!((deleted.place, deleted.game_place, next), (1, 1, 2));
}

#[test_case(None => vec!["Any%", "MST"]; "a new preset")]
#[test_case(Some("presets/MST") => vec!["Any%"]; "one saved again in its folder")]
fn names_taken_are_the_games_other_presets(except: Option<&str>) -> Vec<String> {
    // Arrange
    let presets = preset_list(&[("Mario", "Any%"), ("Zelda", "Any%"), ("Zelda", "MST")]);

    // Act
    let taken = presets.taken_names("zelda", except.map(Path::new));

    // Assert, with the expected value checked by test_case
    taken.into_iter().map(String::from).collect()
}

#[test]
fn a_picker_that_couldnt_open_says_why() {
    // Arrange: rfd logs why, then answers like the picker was cancelled
    autosplit::gui::picker::catch_errors();
    autosplit::gui::picker::clear_error();
    log::error!(target: "winit", "not about the picker");
    assert_eq!(autosplit::gui::picker::take_error(), None);
    log::error!(target: "rfd::backend::xdg_desktop_portal", "Failed to pick folder with zenity: not found");

    // Act
    let error = autosplit::gui::picker::take_error();

    // Assert: said once
    assert!(error.is_some_and(|error| error.contains("Failed to pick folder with zenity: not found")));
    assert_eq!(autosplit::gui::picker::take_error(), None);
}
