//! Updates: the desktop's `Updates` looks at the releases and installs one
//! (the root crate's `src/desktop.rs`); this asks for a look when the check
//! is turned on, on Check now and the tray's Check for updates, once at
//! start with the check on and every six hours after, and tells of a newer
//! release once in a notification that opens About. Nothing installs unless
//! Update and restart is pressed; once the update is ready, the window ends
//! with [`Exit::Update`] so `main` can finish it. About shows it
//! (`view/settings/about.rs`).

use std::{sync::Mutex, time::Duration};

use icebreak_protocol::{
    chat::Alert,
    desktop::{ABOUT, Offered, UpdateChoices, UpdateStatus, UpdatesShown},
};
use icebreak_text::i18n::{self, tr};
use rune::{Tx, WakeKey};

pub use icebreak_rune_kit::ui::updates::Build;
use icebreak_rune_kit::window::Window;

/// How long between looks while Icebreak runs. GitHub allows an address 60
/// requests an hour without an account.
pub const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// How often About shows an update's progress while it downloads.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// How long Copy version says Copied.
const COPIED_FOR: f64 = 2.0;

const LOOK: WakeKey = WakeKey::new(0x7570_6c6f_6f6b);
const PROGRESS: WakeKey = WakeKey::new(0x7570_7072_6f67);
const COPIED: WakeKey = WakeKey::new(0x7570_636f_7079);

/// How the window ended, for `main`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Exit {
    #[default]
    Closed,
    /// An update was downloaded and checked; `main` finishes it.
    Update,
    /// Restart Icebreak, from the tray: `main` starts it again.
    Restart,
}

/// How the window ended, set as it ends.
static EXIT: Mutex<Exit> = Mutex::new(Exit::Closed);

pub fn exit_for(exit: Exit) {
    *EXIT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = exit;
}

/// How the window ended, read once it has.
pub fn exit() -> Exit {
    std::mem::take(
        &mut *EXIT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

pub trait WindowUpdates {
    fn with_build(self, build: Build) -> Self;
    /// What the person chose of updates: nightlies or not, and the release
    /// skipped.
    fn update_choices(&self) -> UpdateChoices;
    /// What About shows of the updates, where the desktop offers them.
    fn updates_shown(&self) -> Option<UpdatesShown>;
    /// Looks at the releases; `announce` tells of a newer one in a
    /// notification, as a look nobody asked for does.
    fn look_for_updates(&mut self, announce: bool);
    /// The look or the update went further: a release to tell of, or an
    /// update ready to finish.
    fn updates_heard(&mut self);
    /// Tells of the newest release in a notification, once for each
    /// release, unless notifications are off or the person skipped it.
    fn announce_update(&mut self, offered: Option<Offered>);
    /// Each frame: a timed look once it's due while the check is on,
    /// About's progress while an update downloads, and Copy version's
    /// Copied going. True when About shows something else.
    fn sync_updates(&mut self, now: f64, tx: &mut Tx) -> bool;
    /// Copy version: the build's line on the clipboard, and Copied for a
    /// moment.
    fn copy_version(&mut self, tx: &mut Tx);
    fn install_update(&mut self);
    fn cancel_update(&mut self);
    /// Skip this version: About offers it no more, nor tells of it.
    fn skip_update(&mut self);
    /// The offered release's page, in the browser.
    fn view_update(&mut self);
    /// Check for updates turned on or off; on looks at once.
    fn set_check_for_updates(&mut self, on: bool);
}

impl WindowUpdates for Window {
    fn with_build(mut self, build: Build) -> Self {
        self.updates.build = build;
        self
    }

    fn update_choices(&self) -> UpdateChoices {
        UpdateChoices {
            nightlies: self.prefs.update_nightlies,
            skipped: self.prefs.skipped_update.clone(),
        }
    }

    fn updates_shown(&self) -> Option<UpdatesShown> {
        let choices = self.update_choices();
        Some(self.around.desktop().updates()?.shown(&choices))
    }

    fn look_for_updates(&mut self, announce: bool) {
        let Some(updates) = self.around.desktop().updates() else {
            return;
        };
        self.updates.announce |= announce;
        updates.look();
    }

    fn updates_heard(&mut self) {
        let choices = self.update_choices();
        let Some(updates) = self.around.desktop().updates() else {
            return;
        };
        if updates.ready() {
            tracing::info!("the update is ready; ending to finish it");
            exit_for(Exit::Update);
            self.around.quit();
            return;
        }
        if self.updates.announce && updates.shown(&choices).status != UpdateStatus::Checking {
            self.updates.announce = false;
            let offered = updates.offered(&choices);
            self.announce_update(offered);
        }
    }

    fn announce_update(&mut self, offered: Option<Offered>) {
        let Some(offered) = offered.filter(|offered| !offered.skipped) else {
            return;
        };
        if self.prefs.announced_update.as_deref() == Some(offered.tag.as_str()) {
            return;
        }
        self.prefs.set_announced_update(&offered.tag);
        if !self.prefs.notifications {
            return;
        }
        self.around.notify(Alert {
            room: ABOUT.into(),
            title: i18n::fill(tr("Icebreak {} is available"), &[&offered.tag]),
            body: tr("Click to see what's new.").into(),
            picture: None,
            call: false,
            from: None,
            mention: false,
            quiet: false,
            volume: None,
            plugin: None,
        });
    }

    fn sync_updates(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.updates.copied_until.is_some_and(|until| now >= until) {
            self.updates.copied_until = None;
            changed = true;
        }
        if self.around.desktop().updates().is_none() {
            return changed;
        }
        if self.prefs.check_for_updates {
            let due = self.updates.next_look.is_none_or(|due| now >= due);
            if due {
                self.look_for_updates(true);
                self.updates.next_look = Some(now + EVERY.as_secs_f64());
            }
            if let Some(due) = self.updates.next_look {
                tx.wake_at_key(LOOK, due);
            }
        } else if self.updates.next_look.take().is_some() {
            tx.cancel_wake(LOOK);
        }
        let installing = self.settings.open
            && self
                .around
                .desktop()
                .updates()
                .is_some_and(|updates| updates.installing());
        if installing {
            tx.wake_after_key(PROGRESS, PROGRESS_EVERY);
        }
        changed || installing
    }

    fn copy_version(&mut self, tx: &mut Tx) {
        tx.copy(self.updates.build.summary.clone());
        let until = tx.clock() + COPIED_FOR;
        self.updates.copied_until = Some(until);
        tx.wake_at_key(COPIED, until);
    }

    fn install_update(&mut self) {
        let choices = self.update_choices();
        if let Some(updates) = self.around.desktop().updates() {
            updates.install(&choices);
        }
    }

    fn cancel_update(&mut self) {
        if let Some(updates) = self.around.desktop().updates() {
            updates.cancel();
        }
    }

    fn skip_update(&mut self) {
        let choices = self.update_choices();
        let offered = self
            .around
            .desktop()
            .updates()
            .and_then(|updates| updates.offered(&choices))
            .filter(|offered| !offered.skipped);
        if let Some(offered) = offered {
            self.prefs.set_skipped_update(&offered.tag);
        }
    }

    fn view_update(&mut self) {
        let choices = self.update_choices();
        if let Some(offered) = self
            .around
            .desktop()
            .updates()
            .and_then(|updates| updates.offered(&choices))
        {
            self.client.queue_open_url(offered.page);
        }
    }

    fn set_check_for_updates(&mut self, on: bool) {
        self.prefs.set_check_for_updates(on);
        if !on {
            self.updates.announce = false;
        }
    }
}
