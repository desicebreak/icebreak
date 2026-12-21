//! Settings' choices the window applies: the text size in chat, the space
//! between message groups, the font files, how glyphs are smoothed, how
//! pictures play, the see-through window, the tray's icon and whether typing
//! is shared. Each is changed as Settings keeps it and shows on the next
//! frame, with no restart (the wheel's line, which Rune takes at the start,
//! is the exception).

use crate::desktop::WindowDesktop;
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use icebreak_protocol::desktop::{Desktop, IconChoice, IconTarget, Tell, Tray};
use rune::{FontSmoothing, Runtime, WindowBackdrop};

use super::preview;
use crate::{desktop::Around, window::Window};
use icebreak_rune_kit::look::Look;

const FONT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/atkinson-hyperlegible-next/AtkinsonHyperlegibleNext-Regular.ttf"
);

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..8 {
        runtime.frame(1.0 / 60.0);
    }
}

/// The height of each message row drawn.
fn heights(runtime: &Runtime<Window>) -> Vec<f32> {
    runtime
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| key.starts_with("general-") && e.path.ends_with(key))
        })
        .map(|e| e.rect[3])
        .collect()
}

/// The size of the first message text drawn.
fn body_size(runtime: &Runtime<Window>) -> f32 {
    let body = runtime
        .state
        .client
        .state()
        .messages
        .iter()
        .find(|m| !m.formatted && !m.body.is_empty())
        .map(|m| m.body.clone())
        .expect("the preview has a plain message");
    runtime
        .elements()
        .iter()
        .find(|e| e.text.as_deref() == Some(body.as_str()))
        .and_then(|e| e.text_style.as_ref().map(|style| style.size))
        .expect("its text is drawn")
}

#[test]
fn the_text_size_in_chat_changes_the_rows_and_survives_a_theme() {
    let mut runtime = preview();
    settle(&mut runtime);
    let rows = heights(&runtime);
    assert!(!rows.is_empty(), "the preview draws messages");
    assert_eq!(body_size(&runtime), 16.0);

    runtime.state.prefs.put("chat_text_size", &24u8);
    settle(&mut runtime);
    assert_eq!(body_size(&runtime), 24.0, "the text is drawn larger");
    let taller = heights(&runtime);
    assert!(
        taller.iter().sum::<f32>() / taller.len() as f32
            > rows.iter().sum::<f32>() / rows.len() as f32,
        "a message row grows with its text: {rows:?} then {taller:?}"
    );

    // A theme's colours replace the look; the size stays.
    let (_, other) = Look::from_id(Some("bonfire"));
    runtime.state.look = other;
    settle(&mut runtime);
    assert_eq!(body_size(&runtime), 24.0);

    runtime.state.prefs.put("chat_text_size", &12u8);
    settle(&mut runtime);
    assert_eq!(body_size(&runtime), 12.0);
}

#[test]
fn the_space_between_message_groups_moves_the_rows() {
    let mut runtime = preview();
    settle(&mut runtime);
    let first = |runtime: &Runtime<Window>| heights(runtime)[0];
    let before = first(&runtime);
    runtime.state.prefs.put("message_group_spacing", &24u8);
    settle(&mut runtime);
    assert_eq!(first(&runtime), before + 8.0, "16 px becomes 24 px");
}

#[test]
fn font_files_are_read_off_the_window_and_put_in_front_of_the_sans() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert_eq!(runtime.state.sans_slot(), "DM Sans");

    runtime.state.prefs.put("ui_font_files", &[FONT.to_owned()]);
    wait(&mut runtime, |window| window.sans_slot() != "DM Sans");
    assert!(
        runtime.state.sans_slot().contains("Atkinson")
            && runtime.state.sans_slot().ends_with("DM Sans"),
        "the family the file carries comes first: {}",
        runtime.state.sans_slot()
    );

    runtime
        .state
        .prefs
        .put("ui_font_files", &Vec::<String>::new());
    settle(&mut runtime);
    assert_eq!(runtime.state.sans_slot(), "DM Sans", "Reset to default");
}

#[test]
fn a_file_that_is_not_a_font_says_so_and_changes_nothing() {
    let mut runtime = preview();
    let dir = runtime.state.client.root().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let junk = dir.join("junk.ttf");
    std::fs::write(&junk, b"not a font").unwrap();
    runtime
        .state
        .prefs
        .put("ui_font_files", &[junk.to_string_lossy().into_owned()]);
    wait(&mut runtime, |window| window.areas.themes.note.is_some());
    let (note, wrong) = runtime.state.areas.themes.note.clone().unwrap();
    assert!(wrong && note.starts_with("junk.ttf"), "{note}");
    assert_eq!(runtime.state.sans_slot(), "DM Sans");
}

/// Frames until `done`, giving the loading thread its time.
fn wait(runtime: &mut Runtime<Window>, done: impl Fn(&Window) -> bool) {
    for _ in 0..200 {
        settle(runtime);
        if done(&runtime.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("the font files were not read");
}

#[test]
fn smoothing_follows_settings_with_no_restart() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert_eq!(runtime.state.smoothing(), FontSmoothing::WindfoilChromium);
    runtime.state.prefs.put("font_smoothing", &"subpixel");
    settle(&mut runtime);
    assert_eq!(runtime.state.smoothing(), FontSmoothing::WindfoilRgb);
    runtime.state.prefs.put("font_smoothing", &"none");
    settle(&mut runtime);
    assert_eq!(runtime.state.smoothing(), FontSmoothing::Hinted);
}

#[test]
fn reduced_motion_and_the_animation_choice_hold_pictures_still() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert!(!runtime.state.motion_reduced());
    assert!(!runtime.state.pictures_still());

    runtime.state.prefs.put("reduce_motion", &true);
    settle(&mut runtime);
    assert!(runtime.state.motion_reduced());
    assert!(runtime.state.pictures_still());

    runtime.state.prefs.put("reduce_motion", &false);
    runtime.state.prefs.put("animate", &"never");
    settle(&mut runtime);
    assert!(!runtime.state.motion_reduced());
    assert!(runtime.state.pictures_still());

    runtime.state.prefs.put("animate", &"always");
    settle(&mut runtime);
    assert!(!runtime.state.pictures_still());
}

#[test]
fn typing_is_shared_unless_turned_off() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert!(runtime.state.client.share_typing);
    runtime.state.prefs.put("share_typing", &false);
    settle(&mut runtime);
    assert!(!runtime.state.client.share_typing);
}

#[test]
fn a_see_through_change_asks_rune_for_a_transparent_window_at_once() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert_eq!(runtime.state.around.backdrop, (false, WindowBackdrop::None));
    runtime.state.prefs.put(
        "see_through",
        &serde_json::json!({"amount": 40, "look": "blurred"}),
    );
    settle(&mut runtime);
    let (transparent, backdrop) = runtime.state.around.backdrop;
    assert!(transparent, "the window turns transparent");
    assert_ne!(
        backdrop,
        WindowBackdrop::None,
        "and the desktop blurs behind it"
    );
    runtime
        .state
        .prefs
        .put("see_through", &serde_json::json!({"amount": 0}));
    settle(&mut runtime);
    assert_eq!(runtime.state.around.backdrop, (false, WindowBackdrop::None));
}

/// A desktop whose tray records the icons it's given.
#[derive(Clone, Default)]
struct Icons(Arc<Mutex<Vec<(IconTarget, IconChoice)>>>);

struct IconTray(Icons);

impl Tray for IconTray {
    fn available(&self) -> bool {
        true
    }

    fn show(&self, _: bool, _: bool) {}

    fn set_icon(&self, _: &Path, source: IconTarget, choice: &IconChoice) {
        (self.0).0.lock().unwrap().push((source, choice.clone()));
    }
}

impl Desktop for Icons {
    fn start(&self, _: Tell) {}

    fn tray(&self, _: Tell, _: &Path, _: IconTarget, _: &IconChoice) -> Option<Box<dyn Tray>> {
        Some(Box::new(IconTray(self.clone())))
    }
}

#[test]
fn the_tray_icon_changes_as_it_is_chosen_and_not_again_while_it_stays() {
    let mut runtime = preview();
    let icons = Icons::default();
    runtime.state.around = Around::for_tests(Arc::new(icons.clone()));
    runtime.state.start_desktop();
    settle(&mut runtime);
    assert!(
        icons.0.lock().unwrap().is_empty(),
        "the start's icon isn't set again"
    );

    let choice = IconChoice::Theme("bonfire".into());
    runtime.state.prefs.tray_icon = Some(choice.clone());
    runtime.state.prefs.tray_uses_application_icon = Some(false);
    runtime.state.prefs.put("tray_icon", &choice);
    settle(&mut runtime);
    assert_eq!(
        *icons.0.lock().unwrap(),
        vec![(IconTarget::Tray, choice)],
        "the tray draws its own"
    );
    settle(&mut runtime);
    assert_eq!(
        icons.0.lock().unwrap().len(),
        1,
        "idle frames tell it nothing"
    );
}
