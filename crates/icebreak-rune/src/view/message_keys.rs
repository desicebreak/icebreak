//! The keyboard's way through the messages (docs/client/timeline.md): Alt+Up
//! in the composer moves into the messages at the newest, lit with its hover
//! bar and an edge as the pointer would; the arrows, Page Up and Down, Home
//! and End step; Enter (or the Menu key, or Shift+F10) opens its menu, the
//! menu's letters do what its rows do (A or + reacts, R replies, E edits, P
//! pins, Delete deletes, C copies, L copies its link, F forwards, T opens or
//! starts a thread, U or Alt+Enter marks it unread), and Escape goes back to
//! the composer. While it steps the window's focus is on nobody, so the keys
//! come to the window.

use icebreak_core::chat::Delivery;
use rune::{El, Key, KeyEvent, PointerEvent, Tx};

use crate::window::Window;

/// Where the keys are in the messages.
#[derive(Default)]
pub struct Keys {
    /// The message stepped on.
    item: Option<String>,
    /// Where its row is, for the menu to open at.
    at: (f32, f32),
    /// How many rows the list shows, for Page Up and Down.
    pub page: usize,
}

/// The letters that leave the messages for what they open; the rest (copy,
/// pin, mark unread, the link) leave the keys where they are.
const STAYS: [&str; 4] = ["C", "L", "P", "U"];

/// The edge down the left of the message stepped on.
const EDGE: f32 = 3.0;

/// Whether `item` is the message stepped on.
pub fn keyed(w: &Window, item: &str) -> bool {
    w.areas.messages.keys.item.as_deref() == Some(item)
}

/// `row`, the message's, lit with its edge when it's stepped on: the place
/// the menu opens at is kept as it is laid out, and nothing is for the rest.
pub fn light(w: &Window, item: &str, row: El) -> El {
    if !keyed(w, item) {
        return row;
    }
    row.fill(w.look.hover.alpha(0.5))
        .child(
            rune::el()
                .size(EDGE, 24.0)
                .fill(w.look.accent)
                .absolute(0.0, 0.0),
        )
        .on_layout(|w: &mut Window, [x, y, width, _]: [f32; 4]| {
            w.areas.messages.keys.at = (x + width * 0.3, y + 24.0);
        })
}

/// The timeline, taking the keys from the messages when a press lands
/// outside it: what was pressed has them now.
pub fn follow_press(w: &Window, timeline: El) -> El {
    if w.areas.messages.keys.item.is_none() {
        return timeline;
    }
    timeline.on_any_press(
        |w: &mut Window, _: rune::PointerButton, press: PointerEvent, _: &mut Tx| {
            let inside = (0.0..=press.w).contains(&press.x) && (0.0..=press.h).contains(&press.y);
            if !inside {
                w.leave_messages();
            }
        },
    )
}

impl Window {
    /// Alt+Up in the composer: the newest message is the one stepped on.
    pub(crate) fn step_into_messages(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key != Key::Up || !event.mods.alt || event.mods.primary() {
            return false;
        }
        let Some(last) = self.client.state().messages.len().checked_sub(1) else {
            return false;
        };
        tx.blur();
        self.step_to(last, tx);
        true
    }

    /// Stops stepping, as Escape or a press elsewhere does.
    pub(crate) fn leave_messages(&mut self) {
        self.areas.messages.keys.item = None;
    }

    /// The row at `index` is the one stepped on, and shows.
    fn step_to(&mut self, index: usize, tx: &mut Tx) {
        let messages = &self.client.state().messages;
        let Some(message) = messages.get(index.min(messages.len().saturating_sub(1))) else {
            return;
        };
        let item = message.item.clone();
        tx.scroll_into_view_in("timeline", item.clone());
        self.areas.messages.keys.item = Some(item);
    }

    /// The index of the message stepped on, while it's there.
    fn keyed_index(&self) -> Option<usize> {
        let item = self.areas.messages.keys.item.as_deref()?;
        self.client
            .state()
            .messages
            .iter()
            .position(|message| message.item == item)
    }

    /// Whether another layer has the keys over the messages.
    fn layer_over_messages(&self) -> bool {
        let state = self.client.state();
        self.settings.open
            || self.picker.open
            || self.areas.messages.menu.is_some()
            || state.viewer.is_some()
            || state.switcher.is_some()
            || state.confirm_delete.is_some()
    }

    /// A key while stepping through the messages; false for one it leaves.
    pub(crate) fn message_keys(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(index) = self.keyed_index() else {
            return false;
        };
        if self.layer_over_messages() {
            return false;
        }
        let last = self.client.state().messages.len().saturating_sub(1);
        let page = self.areas.messages.keys.page.saturating_sub(1).max(1);
        let to = match event.key {
            Key::Up => Some(index.saturating_sub(1)),
            Key::Down => Some((index + 1).min(last)),
            Key::PageUp => Some(index.saturating_sub(page)),
            Key::PageDown => Some((index + page).min(last)),
            Key::Home => Some(0),
            Key::End => Some(last),
            _ => None,
        };
        if let Some(to) = to {
            self.step_to(to, tx);
            return true;
        }
        if event.key == Key::Escape {
            self.leave_messages();
            tx.focus("composer", false);
            return true;
        }
        let Some(item) = self.areas.messages.keys.item.clone() else {
            return false;
        };
        let Some(message) = self.client.state().message(&item) else {
            return false;
        };
        if message.deleted || message.delivery != Delivery::default() {
            return false;
        }
        let menu = match event.key {
            Key::ContextMenu => true,
            Key::Function(10) => event.mods.shift,
            Key::Enter if event.mods.alt => {
                return self.message_key_act(&item, "U", tx);
            }
            Key::Enter => true,
            _ => false,
        };
        if menu {
            let at = self.areas.messages.keys.at;
            self.open_message_menu(&item, at);
            return true;
        }
        if event.mods.primary() || event.mods.alt {
            return false;
        }
        let wanted = match &event.key {
            Key::Text(text) if matches!(text.as_str(), "+" | "=") => "A".to_owned(),
            Key::Text(text) => text.to_uppercase(),
            Key::Delete | Key::Backspace => "Del".to_owned(),
            _ => return false,
        };
        if let Key::Text(text) = &event.key {
            let quick = self.quick_reactions(&item);
            if let Some(chosen) = self.quick_for_digit(&quick, text) {
                let key = chosen.key.clone();
                super::message_quick::react(self, tx, &item, &key);
                return true;
            }
        }
        if !self.message_key_act(&item, &wanted, tx) {
            return false;
        }
        if !STAYS.contains(&wanted.as_str()) {
            self.leave_messages();
        }
        true
    }

    /// Keeps `page` as the list reports its rows.
    pub(crate) fn note_page(&mut self, rows: usize) {
        self.areas.messages.keys.page = rows;
    }

    /// Steps off a message that is gone.
    pub(crate) fn sync_keys(&mut self) -> bool {
        let gone = self.areas.messages.keys.item.is_some() && self.keyed_index().is_none();
        if gone {
            self.leave_messages();
        }
        gone
    }

    /// The composer's key: Alt+Up steps into the messages.
    pub(crate) fn composer_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.emoji_key(event, tx) || self.step_into_messages(event, tx)
    }
}
