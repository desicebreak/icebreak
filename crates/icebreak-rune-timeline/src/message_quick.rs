//! The quick reactions at the head of a message's menu: the four reactions
//! this account uses most, one press each. With "Reaction digits" on
//! (`reaction_digits`) each carries its number, 1 to 4, in its corner, and
//! that key reacts from the menu.

use icebreak_app_account::prelude::*;
use std::{collections::HashSet, sync::Arc};

use icebreak_app_state::Action;
use rune::{El, Tx, row, text};

use icebreak_rune_composer::picker::{PickerTarget, WindowPicker2};
pub use icebreak_rune_kit::ui::message_quick::Quick;
use icebreak_rune_kit::{icons, look::type_, window::Window};
use icebreak_text::i18n::tr;

/// How many quick reactions the menu offers.
pub(super) const QUICK: usize = 4;
const SIDE: f32 = 44.0;
const FACE: f32 = 24.0;

pub trait WindowMessageQuick {
    /// The reactions to offer on `item`'s menu, if it may be reacted to with
    /// any, with their pictures asked for.
    fn quick_reactions(&mut self, item: &str) -> Vec<Quick>;
    /// Cached shared quick reactions for `item`, avoiding recomputation across
    /// hovered message rows in the same room.
    fn quick_reactions_shared(&mut self, item: &str) -> Arc<[Quick]>;
    /// The quick reaction a digit key picks, when digits are on.
    fn quick_for_digit<'a>(&self, quick: &'a [Quick], text: &str) -> Option<&'a Quick>;
}

impl WindowMessageQuick for Window {
    fn quick_reactions(&mut self, item: &str) -> Vec<Quick> {
        self.quick_reactions_shared(item).to_vec()
    }

    fn quick_reactions_shared(&mut self, item: &str) -> Arc<[Quick]> {
        let state = self.client.state();
        let Some(room) = state.selected.clone() else {
            return Arc::from([]);
        };
        let reacts = state.message(item).is_some_and(|message| {
            message.can_react && state.reacts_in(&room) == icebreak_model::chat::Reacts::Any
        });
        if !reacts {
            return Arc::from([]);
        }
        if let Some((cached_room, cached)) = &self.areas.messages.quick_cache
            && cached_room == &room
        {
            return Arc::clone(cached);
        }
        let keys = self.client.app.frequent_reactions_in(Some(&room), QUICK);
        let ids: HashSet<&str> = keys
            .iter()
            .filter_map(|key| key.split_once(':').map(|(_, id)| id))
            .collect();
        let custom = self.client.app.emoji_by_id_in(Some(&room), &ids);
        let quick: Arc<[Quick]> = keys
            .into_iter()
            .map(|key| {
                let picture = key
                    .split_once(':')
                    .and_then(|(_, id)| custom.iter().find(|emoji| emoji.id == id))
                    .map(|emoji| emoji.picture.clone());
                Quick { key, picture }
            })
            .collect::<Vec<_>>()
            .into();
        let urls = self.missing(quick.iter().filter_map(|q| q.picture.as_deref()));
        self.load(urls);
        self.areas.messages.quick_cache = Some((room, Arc::clone(&quick)));
        quick
    }

    fn quick_for_digit<'a>(&self, quick: &'a [Quick], text: &str) -> Option<&'a Quick> {
        if !self.prefs.flag("reaction_digits", false) {
            return None;
        }
        let digit: usize = text
            .parse()
            .ok()
            .filter(|digit| (1..=QUICK).contains(digit))?;
        quick.get(digit - 1)
    }
}

/// The row of buttons, or none when the message takes no reaction.
pub(super) fn view(w: &Window, item: &str, quick: &[Quick]) -> Option<El> {
    if quick.is_empty() {
        return None;
    }
    let look = &w.look;
    let digits = w.prefs.flag("reaction_digits", false);
    let compact = w.compact();
    let mut line = row()
        .key("message-menu/quick")
        .w_full()
        .justify_center()
        .gap(4.0)
        .py(8.0);
    for (place, entry) in quick.iter().enumerate() {
        let face = entry
            .picture
            .as_deref()
            .and_then(|address| w.icon(Some(address), FACE, 3.0))
            .unwrap_or_else(|| {
                let glyph = match entry.key.split_once(':') {
                    Some((name, _)) => format!(":{name}:"),
                    None => entry.key.clone(),
                };
                text(glyph)
                    .font(rune::TextStyle::new(FACE, 400.0))
                    .color(look.text)
            });
        let (item, key) = (item.to_owned(), entry.key.clone());
        let name = icebreak_model::emoji::shortcode(&key);
        let mut button = row()
            .key(format!("message-menu/quick/{}", place + 1))
            .role("button")
            .label(&name)
            .help(name)
            .focusable(true)
            .size(SIDE, SIDE)
            .center()
            .radius(8.0)
            .fill(look.active)
            .hover(look.lift(look.active))
            .child(face)
            .on_press(move |w: &mut Window, tx: &mut Tx| react(w, tx, &item, &key));
        if digits {
            button = button.child(
                text((place + 1).to_string())
                    .font(type_::SMALL)
                    .color(look.muted)
                    .absolute(SIDE - 12.0, SIDE - 16.0),
            );
        }
        line = line.child(if compact {
            // Across the sheet, as wide as each other.
            button.w(0.0).grow(1.0)
        } else {
            button
        });
    }
    if compact {
        let item = item.to_owned();
        line = line.child(
            row()
                .key("message-menu/add-reaction")
                .role("button")
                .label(tr("Add Reaction"))
                .focusable(true)
                .h(SIDE)
                .w(0.0)
                .grow(1.0)
                .center()
                .radius(8.0)
                .fill(look.active)
                .hover(look.lift(look.active))
                .child(icons::draw(&icons::SMILE_PLUS, FACE, look.secondary))
                .on_press(move |w: &mut Window| {
                    w.areas.messages.menu = None;
                    w.open_emoji_picker_for(PickerTarget::React(item.clone()));
                }),
        );
    }
    Some(line)
}

/// Reacts to `item` with `key` and closes the menu.
pub(super) fn react(w: &mut Window, tx: &mut Tx, item: &str, key: &str) {
    w.felt(tx);
    w.areas.messages.menu = None;
    w.areas.messages.quick_cache = None;
    w.dispatch(Action::React {
        item: item.to_owned(),
        key: key.to_owned(),
    });
}
