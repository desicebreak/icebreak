//! The `:name` word the composer's caret is in, suggested as the emoji it
//! may be: a bar over the composer like the mentions', its heading
//! "EMOJI MATCHING :name", ten at most, a server's custom emoji first. Up
//! and Down light one, Tab and Enter take it, Escape closes the bar until
//! the word changes, a click takes one.

use icebreak_core::application::prelude::*;
use icebreak_core::{
    emoji::{self, Found},
    i18n::{self, tr},
};
use rune::{El, Key, KeyEvent, Tx, col, row, text};

use crate::{look::type_, window::Window};

/// The most emoji a `:name` suggests.
const MOST: usize = 10;
/// A suggested emoji's picture, in its slot.
const SIDE: f32 = 20.0;

/// The composer's `:name` word and what it suggests.
#[derive(Default)]
pub struct Suggest {
    /// Where the word starts, and what's typed of it after the colon.
    word: Option<(usize, String)>,
    /// The word Escape closed, by where it starts.
    dismissed: Option<usize>,
    found: Vec<Found>,
    /// Each one's picture address, for a custom emoji.
    pictures: Vec<Option<String>>,
    lit: usize,
}

impl Suggest {
    /// Whether the bar shows.
    pub fn shown(&self) -> bool {
        !self.found.is_empty()
    }

    fn clear(&mut self) {
        self.word = None;
        self.found.clear();
        self.pictures.clear();
        self.lit = 0;
    }
}

impl Window {
    /// The caret moved or the composer's words changed: the `:name` word at
    /// it is found, unless Escape closed its suggestions. True when what
    /// shows changed.
    pub(crate) fn sync_emoji(&mut self) -> bool {
        let cursor = self.composer.focus.min(self.composer.text.len());
        let word = emoji::query(&self.composer.text, cursor);
        let ui = &mut self.areas.chrome.emoji;
        if word.is_none() {
            ui.dismissed = None;
        }
        let word = word
            .filter(|(at, _)| ui.dismissed != Some(*at))
            .map(|(at, name)| (at, name.to_owned()));
        if ui.word == word {
            return false;
        }
        ui.clear();
        let Some((at, name)) = word else {
            return true;
        };
        let sets = self.client.app.chat_usable_emoji();
        let found = emoji::suggestions(&name, &sets, |_| true, MOST);
        let pictures: Vec<Option<String>> = found
            .iter()
            .map(|found| {
                let (_, id) = found.key.split_once(':')?;
                sets.iter()
                    .flat_map(|set| &set.emoji)
                    .find(|emoji| emoji.id == id)
                    .map(|emoji| emoji.picture.clone())
            })
            .collect();
        let wanted = self.missing(pictures.iter().flatten().map(String::as_str));
        let ui = &mut self.areas.chrome.emoji;
        ui.word = Some((at, name));
        ui.found = found;
        ui.pictures = pictures;
        self.load(wanted);
        true
    }

    /// The emoji at `index` written in the composer in place of its word.
    pub(crate) fn insert_emoji(&mut self, index: usize) {
        let ui = &mut self.areas.chrome.emoji;
        let Some((at, name)) = ui.word.clone() else {
            return;
        };
        let Some(chosen) = ui.found.get(index).cloned() else {
            return;
        };
        ui.clear();
        let end = at + 1 + name.len();
        let text = &self.composer.text;
        if text.get(at..end) != Some(format!(":{name}").as_str()) {
            return;
        }
        let inserted = format!("{} ", emoji::composer_text(&chosen.key));
        let caret = at + inserted.len();
        let next = format!("{}{inserted}{}", &text[..at], &text[end..]);
        self.composer.replace_text(next);
        self.composer.anchor = caret;
        self.composer.focus = caret;
    }

    /// The composer's keys while the bar shows: arrows light a row, Tab and
    /// Enter take it, Escape closes the bar.
    pub(crate) fn emoji_key(&mut self, event: &KeyEvent, _: &mut Tx) -> bool {
        let ui = &mut self.areas.chrome.emoji;
        if !ui.shown() {
            return false;
        }
        let count = ui.found.len();
        match event.key {
            Key::Down => ui.lit = (ui.lit + 1) % count,
            Key::Up => ui.lit = (ui.lit + count - 1) % count,
            Key::Tab | Key::Enter => {
                let lit = ui.lit;
                self.insert_emoji(lit);
            }
            Key::Escape => {
                ui.dismissed = ui.word.as_ref().map(|(at, _)| *at);
                ui.clear();
            }
            _ => return false,
        }
        true
    }
}

/// The bar over the composer, when the word at the caret suggests any.
pub fn bar(w: &Window) -> Option<El> {
    let ui = &w.areas.chrome.emoji;
    let (_, name) = ui.word.as_ref().filter(|_| ui.shown())?;
    let look = &w.look;
    let mut rows = col().w_full().gap(2.0).child(
        row().px(10.0).child(
            text(i18n::fill(tr("EMOJI MATCHING :{}"), &[name]))
                .font(type_::SMALL)
                .color(look.muted),
        ),
    );
    for (index, found) in ui.found.iter().enumerate() {
        let lit = index == ui.lit;
        let face = match ui.pictures.get(index).and_then(Option::as_deref) {
            Some(url) => w.icon(Some(url), SIDE, 4.0),
            None => None,
        }
        .unwrap_or_else(|| {
            text(
                emoji::unicode_glyph(&found.key)
                    .unwrap_or(&found.key)
                    .to_owned(),
            )
            .font(type_::ROW)
            .color(look.text)
        });
        rows = rows.child(
            row()
                .key(format!("emoji/item/{index}"))
                .role("button")
                .label(found.name.as_str())
                .focusable(true)
                .w_full()
                .h(30.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .fill(if lit { look.active } else { look.raised })
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.insert_emoji(index);
                    tx.focus_when_shown("composer", false);
                })
                .child(row().w(24.0).center().child(face))
                .child(
                    text(found.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                ),
        );
    }
    Some(
        col().key("composer/emoji").w_full().px(16.0).pb(6.0).child(
            col()
                .w_full()
                .padding(6.0)
                .radius(8.0)
                .fill(look.raised)
                .child(rows),
        ),
    )
}
