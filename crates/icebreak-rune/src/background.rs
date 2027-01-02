//! A phone with Icebreak behind another app, on a locked screen or swiped
//! away (docs/client/background.md). Rune neither draws nor polls its window
//! then, so what arrives is taken here: the core counts it and the
//! notifications show. What only a visible window needs is let go. None of
//! this runs on a computer, whose desktop has no [`Background`].
//!
//! [`Background`]: icebreak_protocol::desktop::background::Background

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use icebreak_app_state::Action;
use icebreak_model::network::Network;
use icebreak_protocol::{
    chat::Alert,
    desktop::background::{Notice, Talk, TalkWords},
};
use icebreak_text::i18n::tr;
use rune::Tx;

use crate::{
    away::{self, WindowAway},
    desktop::WindowDesktop,
    memory::WindowMemory,
    reminders::WindowReminders,
    window::{Window, WindowWindow},
};

/// How long a clicked notification waits for its conversation to be listed,
/// which a start from cold takes as long as signing in.
const OPENING: Duration = Duration::from_secs(30);

pub(crate) trait WindowBackground {
    /// Meets the phone's side of running in the background, once Rune has
    /// given the waker.
    fn start_background(&mut self);
    /// The window went out of sight, or came back.
    fn background_focus(&mut self, focused: bool, tx: &mut Tx);
    /// Takes what arrived while the window doesn't run.
    fn quiet_poll(&mut self, tx: &mut Tx);
    /// Tells the phone whether to keep the connection, when that changed.
    fn sync_background(&mut self);
    /// Opens a clicked notification's conversation, now or once it's listed.
    fn open_notified(&mut self, room: String);
    /// Opens the conversation a click still waits for, once it can.
    fn open_waiting(&mut self);
    /// How `alert` sounds as a phone's notification, which the system plays
    /// while Icebreak isn't in front: not at all with its sound turned off.
    fn phone_alert(&self, alert: &mut Alert);
    /// Adds a message's `alert` to its conversation's notification; false for
    /// one that isn't a message's, or where the system has no such.
    fn talk(&mut self, alert: &Alert) -> bool;
    /// Takes the notifications of conversations that were read, here or on
    /// another device.
    fn sync_talks(&mut self);
}

/// Whether a phone keeps the connection in the background: the person wants
/// it and its notifications, someone is signed in, and the system lets them
/// show. Without all of that it would cost battery for nothing.
pub(crate) fn keeps(wanted: bool, notify: bool, signed_in: bool, allowed: bool) -> bool {
    wanted && notify && signed_in && allowed
}

/// The permanent notification's words.
fn notice() -> Notice {
    Notice {
        channel: tr("Background connection").into(),
        title: tr("Icebreak is connected").into(),
        text: tr("For message notifications. Turn it off in Settings.").into(),
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

impl WindowBackground for Window {
    fn start_background(&mut self) {
        let Some(phone) = self.around.desktop.background() else {
            return;
        };
        let background = &mut self.around.phone;
        background.allowed = phone.notifications_allowed();
        background.system = Some(phone.clone());
        let Some(handle) = self.around.handle.clone() else {
            return;
        };
        let hidden = background.hidden.clone();
        // One run at a time waits on the window's thread, however much
        // arrives before it gets there.
        let queued = Arc::new(AtomicBool::new(false));
        self.pump.set_quiet(Arc::new(move || {
            if !hidden.load(Ordering::Acquire) {
                return;
            }
            if !queued.swap(true, Ordering::AcqRel) {
                let queued = queued.clone();
                handle.update(move |w, tx| {
                    queued.store(false, Ordering::Release);
                    w.quiet_poll(tx);
                });
            }
            // Every time: a run still waiting may have lost its wake as the
            // activity went.
            phone.pump();
        }));
    }

    fn background_focus(&mut self, focused: bool, tx: &mut Tx) {
        let background = &mut self.around.phone;
        if background.system.is_none() || background.hidden.load(Ordering::Acquire) != focused {
            return;
        }
        background.hidden.store(!focused, Ordering::Release);
        if let Some(phone) = &background.system {
            phone.hidden(!focused);
        }
        let now = tx.clock();
        if focused {
            // Asked again: the permission may have changed, and a start the
            // system refused from the background can go now.
            background.told = None;
            background.allowed = background
                .system
                .as_ref()
                .is_some_and(|phone| phone.notifications_allowed());
            away::mark_used();
            self.set_inactive(false, 0, now, tx);
        } else {
            // Discord then shows this device idle and still notifies the
            // person's others.
            self.set_inactive(true, unix_ms(), now, tx);
            // What's on screen stays, so coming back draws at once.
            self.give_memory_back();
            icebreak_memory::release_heap();
            // What arrived just before, whose wake went with the window.
            self.quiet_poll(tx);
        }
        self.sync_background();
    }

    fn quiet_poll(&mut self, tx: &mut Tx) {
        while let Some(inbound) = self.pump.next() {
            self.take_inbound(inbound, tx);
        }
        self.sync_reminders(tx.clock(), tx);
        self.sync_desktop();
        self.sync_background();
    }

    fn sync_background(&mut self) {
        let Some(phone) = &self.around.phone.system else {
            return;
        };
        // Fluxer notifies nothing, so an account of its alone keeps nothing.
        let signed_in = self.client.state().accounts.iter().any(|account| {
            account.network != Network::Fluxer && (account.signed_in.is_some() || account.linked)
        });
        let keep = keeps(
            self.prefs.background_connection,
            self.prefs.notifications,
            signed_in,
            self.around.phone.allowed,
        );
        if self.around.phone.told == Some(keep) {
            return;
        }
        let notice = keep.then(notice);
        phone.keep(notice.as_ref());
        self.around.phone.told = Some(keep);
    }

    fn open_notified(&mut self, room: String) {
        self.around.phone.opening = Some((room, Instant::now()));
        self.open_waiting();
    }

    fn open_waiting(&mut self) {
        let Some((room, since)) = &self.around.phone.opening else {
            return;
        };
        let state = self.client.state();
        // A thread no list has opens once Discord can be asked for it; another
        // network's conversation waits until its list has it.
        let listed = state.rooms.iter().any(|listed| listed.id == *room);
        let askable = Network::of(room) == Network::Discord && state.discord().online;
        if !listed && !askable {
            if since.elapsed() > OPENING {
                self.around.phone.opening = None;
            }
            return;
        }
        if let Some((room, _)) = self.around.phone.opening.take() {
            self.settings.open = false;
            self.dispatch(Action::OpenChat(room));
        }
    }

    fn phone_alert(&self, alert: &mut Alert) {
        if self.around.phone.system.is_none() {
            return;
        }
        let sound = if alert.mention {
            icebreak_audio::sounds::Sound::Mention
        } else {
            icebreak_audio::sounds::Sound::Message
        };
        alert.quiet |= self.prefs.sounds.gain(sound) <= 0.0;
    }

    fn talk(&mut self, alert: &Alert) -> bool {
        let (Some(phone), Some(from), None) =
            (&self.around.phone.system, &alert.from, &alert.plugin)
        else {
            return false;
        };
        let shown = phone.talk(&Talk {
            room: alert.room.clone(),
            author: from.author.clone(),
            place: from.place.clone(),
            body: if self.prefs.notification_text {
                alert.body.clone()
            } else {
                tr("New message").into()
            },
            picture: alert.picture.clone(),
            quiet: alert.quiet,
            words: TalkWords {
                channel: tr("Messages").into(),
                quiet_channel: tr("Silent messages").into(),
                reply: tr("Reply").into(),
                read: tr("Mark as Read").into(),
                you: tr("You").into(),
                unsent: tr("Not sent. Open Icebreak to send it.").into(),
            },
        });
        let talks = &mut self.around.phone.talks;
        if shown && !talks.iter().any(|(room, _)| *room == alert.room) {
            talks.push((alert.room.clone(), false));
        }
        shown
    }

    fn sync_talks(&mut self) {
        let background = &mut self.around.phone;
        let Some(phone) = &background.system else {
            return;
        };
        let rooms = &self.client.state().rooms;
        background.talks.retain_mut(|(room, was_unread)| {
            let unread = rooms
                .iter()
                .find(|listed| listed.id == *room)
                .is_some_and(|listed| listed.unread > 0);
            // A notification can come before its room's count.
            let read = *was_unread && !unread;
            *was_unread |= unread;
            if read {
                phone.talk_read(room);
            }
            !read
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_kept_only_when_it_can_notify_someone_signed_in() {
        assert!(keeps(true, true, true, true));
        for [wanted, notify, signed_in, allowed] in [
            [false, true, true, true],
            [true, false, true, true],
            [true, true, false, true],
            [true, true, true, false],
        ] {
            assert!(!keeps(wanted, notify, signed_in, allowed));
        }
    }
}
