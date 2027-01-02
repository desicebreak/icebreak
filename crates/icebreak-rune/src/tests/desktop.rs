//! The desktop around the window, with a fake desktop in the root crate's
//! place: notifications as the settings and the focus allow, a click on
//! one opening its conversation, the tray told only of changes, and the
//! Notifications and Window pages.

use crate::desktop::WindowDesktop;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use icebreak_protocol::{
    chat::Alert,
    desktop::{Desktop, Heard, IconChoice, IconTarget, Notifier, Tell, Tray},
};

use super::{press, preview};
use crate::{desktop::Around, window::Window};

/// What the window asked of the fake desktop.
#[derive(Default)]
pub(super) struct Seen {
    tell: Option<Tell>,
    /// Each notification's room, and whether it said what the message says.
    pub(super) notified: Vec<(String, bool)>,
    /// Each time the tray was told (unread, in a call).
    tray: Vec<(bool, bool)>,
}

#[derive(Clone, Default)]
pub(super) struct Fake(Arc<Mutex<Seen>>);

impl Fake {
    pub(super) fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap()
    }
}

struct FakeTray(Fake);

impl Tray for FakeTray {
    fn available(&self) -> bool {
        true
    }

    fn show(&self, unread: bool, call: bool) {
        self.0.seen().tray.push((unread, call));
    }
}

struct FakeNotifier(Fake);

impl Notifier for FakeNotifier {
    fn show(&self, alert: Alert, text: bool) {
        self.0.seen().notified.push((alert.room, text));
    }
}

impl Desktop for Fake {
    fn start(&self, tell: Tell) {
        self.seen().tell = Some(tell);
    }

    fn tray(&self, _: Tell, _: &Path, _: IconTarget, _: &IconChoice) -> Option<Box<dyn Tray>> {
        Some(Box::new(FakeTray(self.clone())))
    }

    fn notifier(&self, _: &Path, _: Tell) -> Option<Box<dyn Notifier>> {
        Some(Box::new(FakeNotifier(self.clone())))
    }
}

/// The preview with the fake desktop around it.
pub(super) fn with_fake() -> (rune::Runtime<Window>, Fake) {
    let mut runtime = preview();
    let fake = Fake::default();
    runtime.state.around = Around::for_tests(Arc::new(fake.clone()));
    runtime.state.start_desktop();
    runtime.frame(1.0 / 60.0);
    (runtime, fake)
}

fn alert(room: &str) -> Alert {
    Alert {
        room: room.to_owned(),
        title: "Someone".into(),
        body: "hello".into(),
        picture: None,
        call: false,
        from: None,
        mention: false,
        quiet: false,
        volume: None,
        plugin: None,
    }
}

#[test]
fn a_message_notifies_only_while_away_and_as_the_settings_say() {
    let (mut runtime, fake) = with_fake();
    let window = &mut runtime.state;

    window.around.focused = true;
    window.alert(alert("a"));
    assert!(fake.seen().notified.is_empty(), "nothing while looking");

    window.around.focused = false;
    window.alert(alert("b"));
    assert_eq!(fake.seen().notified, [("b".to_owned(), true)]);

    window.prefs.notification_text = false;
    window.alert(alert("c"));
    assert_eq!(fake.seen().notified[1], ("c".to_owned(), false));

    window.prefs.notifications = false;
    window.alert(alert("d"));
    assert_eq!(fake.seen().notified.len(), 2, "none once turned off");
}

#[test]
fn a_notification_click_opens_its_conversation() {
    let (mut runtime, fake) = with_fake();
    let state = runtime.state.client.state();
    let other = state
        .rooms
        .iter()
        .find(|room| Some(&room.id) != state.selected.as_ref() && !room.locked)
        .expect("another room")
        .id
        .clone();
    runtime.state.settings.open = true;
    let tell = fake.seen().tell.clone().expect("the desktop was started");
    tell(Heard::Opened(other.clone()));
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.client.state().selected.as_ref(), Some(&other));
    assert!(!runtime.state.settings.open, "Settings closes over it");
}

#[test]
fn the_tray_is_told_once_until_something_changes() {
    let (mut runtime, fake) = with_fake();
    let told = fake.seen().tray.len();
    assert_eq!(told, 1, "the tray is told as the desktop starts");
    for _ in 0..5 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(fake.seen().tray.len(), told, "idle frames tell it nothing");
}

#[test]
fn notifications_and_closing_into_the_tray_are_kept() {
    let (mut runtime, _fake) = with_fake();
    runtime.state.open_settings();
    runtime.invalidate();
    press(&mut runtime, "settings/nav/notifications");
    press(&mut runtime, "settings/notification-text");
    assert!(!runtime.state.prefs.notification_text);
    press(&mut runtime, "settings/notifications");
    assert!(!runtime.state.prefs.notifications);
    press(&mut runtime, "settings/notification-text");
    assert!(
        !runtime.state.prefs.notification_text,
        "what they say rests with them"
    );

    super::settings_catalog::tap(&mut runtime, "settings/nav/window");
    press(&mut runtime, "settings/close-to-tray");
    assert!(!runtime.state.prefs.close_to_tray);
    assert!(
        runtime.find("settings/open-on-startup").is_none(),
        "a desktop that can't start Icebreak at sign-in offers no switch"
    );

    let kept = icebreak_rune_kit::prefs::Prefs::load(runtime.state.client.root());
    assert!(!kept.notifications && !kept.notification_text && !kept.close_to_tray);
}

#[test]
fn a_long_status_leaves_the_panes_their_width() {
    let mut runtime = super::title_bar::with_bar(false, true);
    let state = &mut runtime.state.client.app.state;
    // Out of the preview, which says "Local only" there.
    state.preview = false;
    state.primary_mut().signed_in = Some("1".to_owned());
    state.online = true;
    state.discord_mut().custom_status = Some(icebreak_model::chat::CustomStatus {
        text: "a status much longer than the sidebar is wide ".repeat(6),
        emoji: None,
        emoji_id: None,
        expires_at_ms: None,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let elements = runtime.elements();
    let rect = |key: &str| {
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    };
    assert_eq!(rect("navigation")[2], 376.0);
    assert_eq!(rect("sidebar/account"), [8.0, 694.0, 360.0, 58.0]);
}

#[test]
fn desktop_chat_and_overlays_align_with_the_window_and_input() {
    let mut runtime = super::title_bar::with_bar(false, true);
    let bounds = |rt: &rune::Runtime<crate::window::Window>, key: &str| {
        rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    };
    assert_eq!(
        bounds(&runtime, "conversation/header"),
        [376.0, 32.0, 744.0, 49.0]
    );
    assert_eq!(bounds(&runtime, "members"), [856.0, 82.0, 264.0, 678.0]);
    let input = bounds(&runtime, "composer/input-row");
    assert_eq!(input, [384.0, 694.0, 463.0, 58.0]);
    assert_eq!(bounds(&runtime, "sidebar/account")[1], input[1]);
    super::press(&mut runtime, "composer/emoji-toggle");
    super::at_rest(&mut runtime);
    let [x, y, width, height] = bounds(&runtime, "picker/modal");
    assert_eq!([width, height], [498.0, 486.0]);
    assert_eq!(x + width, input[0] + input[2] - 24.0);
    assert_eq!(y + height, input[1] - 8.0);
    assert!(runtime.find("picker/close").is_none());
    let [sx, sy, sw, sh] = bounds(&runtime, "picker/search-box");
    assert_eq!([sx, sy, sh], [x + 17., y + 59., 40.]);
    assert!(sw <= width - 34.);
    runtime.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::default(),
    });
    runtime.frame(1. / 60.);
    super::press(&mut runtime, "account/settings");
    super::at_rest(&mut runtime);
    assert_eq!(bounds(&runtime, "settings"), [40.0, 40.0, 1040.0, 680.0]);
}
