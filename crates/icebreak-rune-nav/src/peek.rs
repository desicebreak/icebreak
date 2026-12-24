//! Peeking at a channel or a DM without opening it: with Peek at channels on
//! (Settings → Messages), holding Alt alone over a row of the sidebar shows
//! the room's newest messages beside the list. Nothing is opened or read;
//! letting go of Alt or leaving the row closes it. The core holds the
//! messages (`AppState::peek`).
//!
//! Only rows' hover and pointer hooks, and the modifiers, feed it, and only
//! while the setting is on; a row asks once the pointer has stayed on it a
//! moment, so sweeping down the list asks for none of those it passes.

use icebreak_rune_kit::icons;
use icebreak_rune_kit::times::WindowTimes;
use std::time::Duration;

use icebreak_app_state::Action;
use icebreak_model::chat::ChatMessage;
use icebreak_text::i18n::tr;
use rune::{El, Mods, Tx, WakeKey, col, el, row, text};

use super::{channels, rail};
use icebreak_rune_kit::widgets::initials;
use icebreak_rune_kit::{look::type_, window::Window};

/// How long the pointer stays on a row before its messages are asked for.
const SETTLE: Duration = Duration::from_millis(120);
/// How long it stays before the room loads ahead of a click: less than a
/// person takes to press, and more than sweeping past takes.
const WARM_AFTER: Duration = Duration::from_millis(60);
const WAKE: WakeKey = WakeKey::new(0x0070_6565_6b00);
const FOLLOW: WakeKey = WakeKey::new(0x0070_6565_6b01);
const WARM: WakeKey = WakeKey::new(0x0070_6565_6b02);
const WIDTH: f32 = 420.0;
const RADIUS: f32 = 10.0;
const HEAD: f32 = 44.0;
/// From the sidebar's edge, and from the window's top and bottom.
const GAP: f32 = 8.0;
/// A card's text at its most.
const TEXT_MOST: f32 = 160.0;
const AVATAR: f32 = 24.0;

/// Alt by itself: not with Ctrl, Shift or the logo key, which layouts and
/// shortcuts use.
fn alt_only(mods: Mods) -> bool {
    mods.alt && !mods.ctrl && !mods.shift && !mods.logo
}

/// `item`, a sidebar room's row, hearing the pointer: a room it rests on
/// loads ahead of a click, and with the setting on it can be peeked at.
pub fn track(w: &Window, item: El, id: std::rc::Rc<str>) -> El {
    let enabled = w.prefs.flag("peek_channels", false);
    // Row actions also use this pointer state with peeking off.
    let item = item.on_hover_change(move |w: &mut Window, over: bool, tx: &mut Tx| {
        let peek = &mut w.areas.server_admin.peek;
        if over {
            peek.row = Some(id.to_string());
            peek.at = None;
            peek.warm = Some((id.to_string(), tx.clock() + WARM_AFTER.as_secs_f64()));
            tx.wake_after_key(WARM, WARM_AFTER);
        } else if peek.row.as_deref() == Some(id.as_ref()) {
            peek.row = None;
            peek.warm = None;
        }
        if !enabled {
            return;
        }
        // Looked at once the frame is through: a rebuild that moves the
        // row leaves and enters it in one go.
        peek.dirty = true;
        tx.wake_after_key(FOLLOW, Duration::from_millis(1));
    });
    if !enabled {
        return item;
    }
    item.on_pointer_move_local(|w: &mut Window, event, tx: &mut Tx| {
        let peek = &mut w.areas.server_admin.peek;
        if peek.at.is_none() {
            peek.at = Some(event.window_y);
        } else {
            // Moving along the row changes nothing the view shows.
            tx.live_only();
        }
    })
}

pub trait WindowPeek {
    /// The modifier keys changed: Alt held alone opens a peek, letting go
    /// closes it.
    fn on_modifiers(&mut self, mods: Mods, tx: &mut Tx);
    /// The room to peek at now: the sidebar's row under the pointer while
    /// Alt alone is held and the window has the focus, unless it's the open
    /// one, locked or a forum, whose messages are its posts'.
    fn peek_wanted(&self) -> Option<String>;
    /// After Alt, the focus or the row under the pointer changed: the peek
    /// follows. A new row is asked for once the pointer settles on it; one
    /// left closes at once.
    fn peek_follow(&mut self, tx: &mut Tx);
}

impl WindowPeek for Window {
    fn on_modifiers(&mut self, mods: Mods, tx: &mut Tx) {
        let alt = alt_only(mods);
        let peek = &mut self.areas.server_admin.peek;
        if peek.alt != alt {
            peek.alt = alt;
            self.peek_follow(tx);
        } else {
            tx.live_only();
        }
    }

    fn peek_wanted(&self) -> Option<String> {
        let peek = &self.areas.server_admin.peek;
        if !peek.alt || !self.around.focused || !self.prefs.flag("peek_channels", false) {
            return None;
        }
        let id = peek.row.as_deref()?;
        let state = self.client.state();
        if state.selected.as_deref() == Some(id) {
            return None;
        }
        let room = state.rooms.iter().find(|room| room.id == id)?;
        (!room.locked && !room.forum).then(|| id.to_owned())
    }

    fn peek_follow(&mut self, tx: &mut Tx) {
        let now = self.peek_wanted();
        let peek = &mut self.areas.server_admin.peek;
        if now == peek.wanted {
            return;
        }
        match now {
            Some(id) => {
                peek.wanted = Some(id);
                peek.due = Some(tx.clock() + SETTLE.as_secs_f64());
                tx.wake_after_key(WAKE, SETTLE);
            }
            None => {
                peek.wanted = None;
                peek.due = None;
                peek.made_for = None;
                tx.cancel_wake(WAKE);
                if self.client.state().peek.is_some() {
                    self.dispatch(Action::Peek(None));
                }
            }
        }
    }
}

/// After the core's events or a wake: asks for the room once the pointer has
/// settled on it, and for the pictures of what came. True when the view has
/// something new.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    if std::mem::take(&mut w.areas.server_admin.peek.dirty) {
        w.peek_follow(tx);
    }
    if let Some((room, _)) = w
        .areas
        .server_admin
        .peek
        .warm
        .take_if(|(_, due)| tx.clock() >= *due)
    {
        w.dispatch(Action::Prefetch(room));
    }
    let peek = &mut w.areas.server_admin.peek;
    if peek.wanted.is_none() && w.client.state().peek.is_none() {
        return false;
    }
    let mut changed = false;
    if let (Some(due), Some(id)) = (peek.due, peek.wanted.clone())
        && tx.clock() >= due
    {
        peek.due = None;
        w.dispatch(Action::Peek(Some(id)));
        changed = true;
    }
    let state = w.client.state();
    let Some(shown) = state.peek.as_ref() else {
        return changed;
    };
    let Some(Ok(messages)) = shown.messages.as_ref() else {
        return changed;
    };
    if w.areas.server_admin.peek.made_for.as_deref() == Some(shown.room.as_str()) {
        return changed;
    }
    let room = shown.room.clone();
    let urls = w.missing(messages.iter().filter_map(|m| m.avatar.as_deref()));
    w.areas.server_admin.peek.made_for = Some(room);
    w.load(urls);
    true
}

/// The room's newest messages beside the sidebar, newest at the bottom, or
/// what to say while they come. It takes no clicks: the pointer stays on the
/// row.
pub fn view(w: &Window) -> Option<El> {
    let peek = &w.areas.server_admin.peek;
    let id = peek.wanted.as_ref()?;
    let state = w.client.state();
    let shown = state.peek.as_ref().filter(|shown| shown.room == *id)?;
    let room = state.rooms.iter().find(|room| room.id == shown.room)?;
    let look = &w.look;
    let name = if room.direct {
        room.name.clone()
    } else {
        format!("#{}", room.name)
    };
    let note = match &shown.messages {
        None => Some(tr("Loading messages...").to_owned()),
        Some(Err(error)) => Some(error.clone()),
        Some(Ok(messages)) if messages.is_empty() => Some(tr("No messages yet.").to_owned()),
        Some(Ok(_)) => None,
    };
    let body = match (note, &shown.messages) {
        (Some(note), _) => el()
            .padding(16.0)
            .child(text(note).font(type_::ROW).color(look.muted)),
        (None, Some(Ok(messages))) => {
            let mut cards = col().w_full().gap(8.0).padding(12.0);
            for message in messages {
                cards = cards.child(card(w, message));
            }
            // Newest at the foot: when the cards are taller than the room,
            // the older ones go under the top.
            cards
        }
        _ => el(),
    };
    let head = row()
        .w_full()
        .h(HEAD)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .child(rune::icon(&icons::EYE, 18.0).color(look.secondary))
        .child(text(name).font(type_::HEADING).color(look.text).truncate());
    let layout = w.mobile.layout();
    let left = rail::WIDTH + channels::WIDTH + GAP;
    let top =
        (peek.at.unwrap_or(0.0) - HEAD).clamp(GAP, (layout.height - 2.0 * HEAD - GAP).max(GAP));
    let panel = col()
        .key("peek")
        .w_full()
        .max_h_full()
        .radius(RADIUS)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .clip_soft(RADIUS)
        .child(head)
        .child(el().w_full().h(1.0).fill(look.line))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec { stick_bottom: true })
                .child(body),
        );
    Some(
        col()
            .absolute(left, 0.0)
            .w(WIDTH.min((layout.width - left - GAP).max(0.0)))
            .h_full()
            .pt(top)
            .pb(GAP)
            .child(panel),
    )
}

/// A message peeked at: its author's avatar, name in their role colour and
/// when it was sent, its text (eight lines at most), its first pictures and
/// the names of its other files.
fn card(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let face = w
        .icon(message.avatar.as_deref(), AVATAR, AVATAR / 2.0)
        .unwrap_or_else(|| initials(look, &message.author, AVATAR));
    let ink = message
        .color
        .map_or(look.text, icebreak_rune_kit::look::rgb);
    let mut card = col().w_full().gap(4.0).child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(face)
            .child(
                text(message.author.clone())
                    .font(type_::NAME)
                    .color(ink)
                    .truncate(),
            )
            .child(
                text(w.sent_time(message))
                    .font(w.look.size.small())
                    .color(look.faint),
            ),
    );
    if !message.body.is_empty() {
        card = card.child(el().w_full().max_h(TEXT_MOST).clip_soft(0.0).child(
            icebreak_rune_kit::markdown::field(
                w,
                format!("peek-body/{}", message.item),
                &message.body,
            ),
        ));
    }
    let mut files = Vec::new();
    for file in &message.attachments {
        match file
            .preview
            .as_ref()
            .and_then(|picture| icebreak_rune_kit::pictures::image(picture))
        {
            Some(image) if files.len() < icebreak_model::chat::FOUND_PICTURES => {
                files.push(image.max_w(300.0).max_h(160.0).radius(6.0));
            }
            _ => {
                card = card.child(text(file.name.clone()).font(type_::SMALL).color(look.muted));
            }
        }
    }
    if !files.is_empty() {
        let mut gallery = row().w_full().gap(4.0).flex_wrap();
        for image in files {
            gallery = gallery.child(image);
        }
        card = card.child(gallery);
    }
    if let Some(poll) = &message.poll {
        card = card.child(icebreak_rune_kit::poll::found_view(w, message, poll));
    }
    card
}
