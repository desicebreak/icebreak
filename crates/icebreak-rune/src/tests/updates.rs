//! Updates, with a fake desktop that offers a release: a look at start and
//! from the tray, the release told of once in a notification that opens
//! About, About's buttons, and the window ending once an update is ready.

use crate::desktop::WindowDesktop;
use crate::view::settings::WindowSettings;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use icebreak_core::{
    chat::Alert,
    desktop::{
        ABOUT, Desktop, Heard, Notifier, Offered, Tell, TrayChoice, UpdateChoices, UpdateStatus,
        Updates, UpdatesShown,
    },
};

use super::{press, preview};
use crate::{
    desktop::Around,
    prefs::Prefs,
    updates::{self, Exit},
    view::settings::Section,
    window::Window,
};

#[derive(Default)]
struct Seen {
    tell: Option<Tell>,
    notified: Vec<String>,
    looks: usize,
    installs: usize,
    status: UpdateStatus,
    ready: bool,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Seen>>);

impl Fake {
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap()
    }
}

struct FakeNotifier(Fake);

impl Notifier for FakeNotifier {
    fn show(&self, alert: Alert, _: bool) {
        self.0.seen().notified.push(alert.room);
    }
}

impl Updates for Fake {
    fn look(&self) {
        let mut seen = self.seen();
        seen.looks += 1;
        seen.status = UpdateStatus::Available;
    }

    fn shown(&self, choices: &UpdateChoices) -> UpdatesShown {
        let skipped = choices.skipped.as_deref() == Some("v9.0.0");
        UpdatesShown {
            status: match self.seen().status {
                UpdateStatus::Available if skipped => UpdateStatus::Skipped,
                status => status,
            },
            latest: "v9.0.0".into(),
            notes: "Faster.".into(),
            can_install: true,
            ..UpdatesShown::default()
        }
    }

    fn installing(&self) -> bool {
        false
    }

    fn offered(&self, choices: &UpdateChoices) -> Option<Offered> {
        (self.seen().status == UpdateStatus::Available).then(|| Offered {
            tag: "v9.0.0".into(),
            page: "https://example.invalid/v9.0.0".into(),
            skipped: choices.skipped.as_deref() == Some("v9.0.0"),
        })
    }

    fn install(&self, _: &UpdateChoices) {
        self.seen().installs += 1;
    }

    fn cancel(&self) {}

    fn ready(&self) -> bool {
        self.seen().ready
    }
}

impl Desktop for Fake {
    fn start(&self, tell: Tell) {
        self.seen().tell = Some(tell);
    }

    fn notifier(&self, _: &Path, _: Tell) -> Option<Box<dyn Notifier>> {
        Some(Box::new(FakeNotifier(self.clone())))
    }

    fn updates(&self) -> Option<&dyn Updates> {
        Some(self)
    }
}

fn with_fake(check: bool) -> (rune::Runtime<Window>, Fake) {
    let mut runtime = preview();
    let fake = Fake::default();
    runtime.state.prefs.check_for_updates = check;
    runtime.state.around = Around::for_tests(Arc::new(fake.clone()));
    runtime.state.start_desktop();
    runtime.frame(1.0 / 60.0);
    (runtime, fake)
}

fn tell(runtime: &mut rune::Runtime<Window>, fake: &Fake, heard: Heard) {
    let tell = fake.seen().tell.clone().expect("the desktop was started");
    tell(heard);
    runtime.frame(1.0 / 60.0);
}

#[test]
fn a_release_found_at_start_is_told_of_once() {
    let (mut runtime, fake) = with_fake(true);
    assert_eq!(fake.seen().looks, 1, "a look at start with the check on");
    tell(&mut runtime, &fake, Heard::Updates);
    assert_eq!(fake.seen().notified, [ABOUT.to_owned()]);
    assert_eq!(
        Prefs::load(runtime.state.client.root())
            .announced_update
            .as_deref(),
        Some("v9.0.0")
    );

    tell(
        &mut runtime,
        &fake,
        Heard::Tray(TrayChoice::CheckForUpdates),
    );
    tell(&mut runtime, &fake, Heard::Updates);
    assert_eq!(fake.seen().looks, 2);
    assert_eq!(fake.seen().notified.len(), 1, "told of once a release");
}

#[test]
fn no_look_with_the_check_off_until_asked() {
    let (mut runtime, fake) = with_fake(false);
    runtime.frame(1.0);
    assert_eq!(fake.seen().looks, 0);
    tell(
        &mut runtime,
        &fake,
        Heard::Tray(TrayChoice::CheckForUpdates),
    );
    assert_eq!(fake.seen().looks, 1, "the tray's Check for updates looks");
}

#[test]
fn the_notification_opens_about_with_the_release() {
    let (mut runtime, fake) = with_fake(true);
    tell(&mut runtime, &fake, Heard::Opened(ABOUT.into()));
    assert!(runtime.state.settings.open);
    assert_eq!(runtime.state.settings.section, Section::About);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("settings/update-notice").is_some());
    assert!(runtime.find("settings/update-notes").is_some());

    press(&mut runtime, "settings/update-install");
    assert_eq!(fake.seen().installs, 1);
    press(&mut runtime, "settings/update-skip");
    assert_eq!(
        runtime.state.prefs.skipped_update.as_deref(),
        Some("v9.0.0")
    );
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.find("settings/update-skip").is_none(),
        "a skipped release offers no Skip"
    );
    assert!(runtime.find("settings/update-notice").is_none());
}

#[test]
fn turning_the_check_on_looks_at_once() {
    let (mut runtime, fake) = with_fake(false);
    runtime.state.open_settings_on(Section::About);
    runtime.invalidate();
    press(&mut runtime, "settings/check-updates");
    assert!(runtime.state.prefs.check_for_updates);
    runtime.frame(1.0 / 60.0);
    assert_eq!(fake.seen().looks, 1);
    assert!(runtime.find("settings/nightlies").is_some());
}

#[test]
fn a_ready_update_ends_the_window_for_main() {
    let (mut runtime, fake) = with_fake(false);
    fake.seen().ready = true;
    tell(&mut runtime, &fake, Heard::Updates);
    assert_eq!(updates::exit(), Exit::Update);
}

#[test]
fn copy_version_says_copied_for_a_moment() {
    let (mut runtime, _fake) = with_fake(false);
    runtime.state.open_settings_on(Section::About);
    runtime.invalidate();
    let words = |runtime: &rune::Runtime<Window>| {
        let details = runtime.element_details("settings/copy-version/words");
        details.and_then(|details| details.displayed_text().map(str::to_owned))
    };
    press(&mut runtime, "settings/copy-version");
    assert_eq!(words(&runtime).as_deref(), Some("Copied"));
    runtime.frame(2.5);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        words(&runtime).as_deref(),
        Some("Copy version"),
        "Copied goes"
    );
}
