//! Where the timeline is scrolled to, and where the core sends it
//! (docs/client/timeline.md): whether the newest message is being read, the
//! jumps to a message, to the first unread one and to the end (which sending
//! a message makes too), and the same
//! reading for the thread beside it.

use std::time::Duration;

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::Delivery;
use icebreak_rune_kit::{window::Window, window_mobile::Pane};
use rune::{El, ScrollPos, Tx};

use crate::timeline_edges;

/// The timeline's scroll viewport.
pub const KEY: &str = "timeline";
/// The padding under the last message: a view within it is at the end.
const END: f32 = 8.0;
/// How long the message jumped to stays tinted, in seconds.
const TINT: f64 = 2.0;

fn ends(at: ScrollPos) -> bool {
    at.offset[1] + END >= at.max[1]
}

/// `timeline`, telling the window as its end comes into view or leaves it.
pub fn follow(timeline: El) -> El {
    timeline.on_scroll_offset_state(|w: &mut Window, at, tx| {
        let end = ends(at);
        if w.areas.messages.place.at_end == end {
            tx.live_only();
            return;
        }
        w.areas.messages.place.at_end = end;
        w.sync_reading();
    })
}

/// The same for the thread beside the timeline.
pub fn follow_aside(list: El) -> El {
    list.on_scroll_offset_state(|w: &mut Window, at, tx| {
        let end = ends(at);
        if w.areas.messages.place.aside_at_end == end {
            tx.live_only();
            return;
        }
        w.areas.messages.place.aside_at_end = end;
        w.sync_aside_reading();
    })
}

/// `row`, the message's, tinted while it was just jumped to.
pub fn tinted(w: &Window, item: &str, row: El) -> El {
    match &w.areas.messages.place.tint {
        Some((tinted, _)) if tinted == item => row.fill(w.look.accent.alpha(0.16)),
        _ => row,
    }
}

pub trait WindowTimelinePlace {
    /// Whether someone reads the open conversation: its newest message is in
    /// view and the window is in front. What comes while this is false stays
    /// unread.
    fn reads(&self) -> bool;
    /// Tells the core when that changed.
    fn sync_reading(&mut self);
    /// Tells the core which message ends the thread beside, while it's in
    /// view.
    fn sync_aside_reading(&mut self);
    /// Follows the core's jumps; true when what shows changed.
    fn sync_place(&mut self, tx: &mut Tx) -> bool;
}

impl WindowTimelinePlace for Window {
    fn reads(&self) -> bool {
        let place = &self.areas.messages.place;
        place.at_end
            && !place.settling
            && self.around.focused
            && !self.settings.open
            && self.client.state().shows_text()
            // A phone shows one page at a time.
            && (!self.compact() || self.mobile.pane == Pane::Conversation)
    }

    fn sync_reading(&mut self) {
        let reads = self.reads();
        // Compared with the core's, which it clears as it places the "New"
        // divider.
        if self.client.state().reading != reads {
            self.dispatch(Action::Reading(reads));
        }
    }

    fn sync_aside_reading(&mut self) {
        let state = self.client.state();
        let newest = state
            .aside
            .as_ref()
            .filter(|_| self.areas.messages.place.aside_at_end)
            .and_then(|aside| Some((&aside.room, &aside.messages.last()?.item)));
        let told = self.areas.messages.place.aside_told.as_ref();
        if newest == told.map(|(room, item)| (room, item)) {
            return;
        }
        let told = newest.map(|(room, item)| (room.clone(), item.clone()));
        let report = state.aside.as_ref().map(|aside| {
            Action::Overlay(OverlayAction::VisibleMessages {
                room: aside.room.clone(),
                // The panel draws them all.
                items: aside
                    .messages
                    .iter()
                    .map(|message| message.item.clone())
                    .collect(),
                at_end: told.is_some(),
            })
        });
        self.areas.messages.place.aside_told = told;
        if let Some(report) = report {
            self.dispatch(report);
        }
    }

    fn sync_place(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if self.areas.messages.place.settling {
            // The frame between placed the jump.
            tx.read_scroll_offset(KEY, |w: &mut Window, at, _| {
                let place = &mut w.areas.messages.place;
                place.settling = false;
                if let Some(at) = at {
                    place.at_end = ends(at);
                }
                w.sync_reading();
            });
        }
        let state = self.client.state();
        let place = &mut self.areas.messages.place;
        let mut jumped = false;
        if place.jump != state.jump {
            place.jump.clone_from(&state.jump);
            if let Some((item, _)) = &state.jump {
                tx.scroll_center_in_instant(KEY, item.clone());
                place.tint = Some((item.clone(), tx.clock() + TINT));
                tx.wake_after(Duration::from_secs_f64(TINT));
                jumped = true;
            }
        }
        if place.unread_jump != state.unread_jump {
            place.unread_jump = state.unread_jump;
            if let Some(first) = &state.first_unread {
                tx.scroll_key_to(first.clone(), timeline_edges::UNREAD_BAR);
                jumped = true;
            }
        }
        let newest = state.messages.last();
        if place.newest.as_deref() != newest.map(|message| message.item.as_str()) {
            place.newest = newest.map(|message| message.item.clone());
            // One's own message on its way shows, wherever the view was. One
            // sent from another device comes as sent, and leaves the view.
            place.to_end |= newest.is_some_and(|message| {
                message.own && !matches!(message.delivery, Delivery::Sent | Delivery::Failed)
            });
        }
        if std::mem::take(&mut place.to_end) {
            tx.scroll_to_bottom_instant(KEY);
            jumped = true;
        }
        if jumped {
            place.settling = true;
            tx.wake_after(Duration::from_millis(16));
            changed = true;
        }
        if place
            .tint
            .as_ref()
            .is_some_and(|(_, until)| tx.clock() >= *until)
        {
            place.tint = None;
            changed = true;
        }
        self.sync_reading();
        self.sync_aside_reading();
        changed
    }
}
