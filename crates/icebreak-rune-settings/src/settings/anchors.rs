//! A page's groups under its row in the list, as Discord's settings list
//! them: a press scrolls the page to one, and the one being read is marked.

use std::{cell::Cell, rc::Rc};

use icebreak_text::i18n::tr;
use rune::{El, Tx, col, el, row, text};

use super::{
    Section,
    catalog::{CATALOG, Card},
    search,
};
use icebreak_rune_kit::{look::type_, window::Window};

/// The list of the open page's parts, under its row.
pub(super) const LIST: &str = "settings/parts";
/// The page's scrolling part, which a press moves.
const BODY: &str = "settings/body";
/// What stays above the title a press scrolls to.
const ABOVE: f32 = 16.0;

/// The key of `card` on its page.
pub(super) fn key(card: Card) -> String {
    format!("settings/anchor/{}", format!("{card:?}").to_lowercase())
}

/// The cards of the open page that have a row here, in its order. Themes
/// shows its own on one of its tabs only, so it lists none.
fn cards(w: &Window) -> Vec<Card> {
    let section = w.settings.section;
    let mut cards = Vec::new();
    if section == Section::Themes {
        return cards;
    }
    for entry in CATALOG {
        if entry.card.section() == section
            && !cards.contains(&entry.card)
            && search::offers(w, entry.key)
        {
            cards.push(entry.card);
        }
    }
    cards
}

/// `head`, a card's title, telling the list while it shows.
pub(super) fn watch(card: Card, head: El) -> El {
    head.on_visible(move |w: &mut Window, visible: bool, _: &mut Tx| {
        let ui = &mut w.areas.settings;
        ui.showing.retain(|shown| *shown != card);
        if visible {
            ui.showing.push(card);
        }
        // Scrolled deep into a long card, none shows: the last stays.
        if let Some(top) = ui.showing.iter().min_by_key(|shown| **shown as u8) {
            ui.anchor = Some(*top);
        }
    })
}

/// The open page's groups, where it has more than one.
pub(super) fn list(w: &Window) -> Option<El> {
    let cards = cards(w);
    if cards.len() < 2 {
        return None;
    }
    let look = &w.look;
    let current = w
        .areas
        .settings
        .anchor
        .filter(|card| cards.contains(card))
        .unwrap_or(cards[0]);
    let mut list = col().key(LIST).w_full();
    for card in cards {
        let here = card == current;
        let title = tr(card.title());
        list = list.child(
            row()
                .key(format!(
                    "settings/part/{}",
                    format!("{card:?}").to_lowercase()
                ))
                .role("button")
                .label(title)
                .focusable(true)
                .w_full()
                .h(w.tap(36.0))
                .pl(18.0)
                .gap(17.0)
                .items_center()
                .radius(8.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.areas.settings.anchor = Some(card);
                    // On a phone the list and the page are two screens.
                    w.mobile.detail = true;
                    scroll_to(tx, key(card));
                })
                .child(
                    el().w(2.0)
                        .h_full()
                        .fill(if here { look.text } else { look.line }),
                )
                .child(
                    text(title)
                        .font(type_::MENU)
                        .color(if here { look.text } else { look.muted })
                        .truncate(),
                ),
        );
    }
    Some(list)
}

/// Scrolls the page until the element keyed `target` is at its top.
fn scroll_to(tx: &mut Tx, target: String) {
    // All three are asked for at once: they are read in this order, before
    // the next frame, and the last one has what the first two found.
    let body = Rc::new(Cell::new(None));
    let found = Rc::new(Cell::new(None));
    let into = body.clone();
    tx.read_layout(BODY, move |_: &mut Window, rect, _| into.set(rect));
    let into = found.clone();
    tx.read_layout(target, move |_: &mut Window, rect, _| into.set(rect));
    tx.read_scroll_offset(BODY, move |_: &mut Window, at, tx| {
        if let (Some([_, body, ..]), Some([_, found, ..]), Some(at)) = (body.get(), found.get(), at)
        {
            tx.scroll_to_y(BODY, (at.offset[1] + found - body - ABOVE).max(0.0));
        }
    });
}
