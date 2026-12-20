//! The tabs under the main profile's card: its Board, Activity and
//! Wishlist as the profile will show them, in the editor's words.

use icebreak_core::{
    application::{Action, ProfileEditor},
    chat::Wishlist,
    i18n::{self, tr},
};
use rune::{El, col, row, text};

use super::EditorUi;
use crate::areas::people::profile_tabs::{activity_cards, board_cards, note, wishlist_cards};
use icebreak_rune_kit::{
    look::{Look, type_},
    profile_look::{Tab, wishlist_note},
    window::Window,
};

/// The editor's tabs, as the profile shows them for its owner.
const TABS: [Tab; 3] = [Tab::Board, Tab::Activity, Tab::Wishlist];

fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.secondary)
}

fn toggle(w: &mut Window, index: usize) {
    let expanded = &mut w.areas.profile.editor.expanded;
    if !expanded.remove(&index) {
        expanded.insert(index);
    }
}

/// The board's note while the profile being edited loads, or after it
/// failed to.
fn board_note(core: &ProfileEditor) -> Option<&'static str> {
    if core.loading() {
        Some(tr("Loading the board..."))
    } else if core.profile.is_none() {
        Some(tr("Couldn't load the board."))
    } else {
        None
    }
}

/// The tab heads, and the page of the one chosen.
pub(super) fn tabs(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let Some(profile) = core.profile.as_ref().map(|own| &own.fallback) else {
        return note(look, tr("Loading the board..."));
    };
    let tab = ui.tab_page;
    let mut heads = row().w_full().gap(24.0);
    for entry in TABS {
        let (label, key) = match entry {
            Tab::Board => (tr("Board"), "board"),
            Tab::Activity => (tr("Activity"), "activity"),
            _ => (tr("Wishlist"), "wishlist"),
        };
        heads = heads.child(
            col()
                .key(format!("profile-editor/tab/{key}"))
                .role("button")
                .label(label)
                .focusable(true)
                .gap(4.0)
                .on_press(move |w: &mut Window| {
                    w.areas.profile.editor.tab_page = entry;
                    if entry == Tab::Wishlist {
                        w.dispatch(Action::OpenWishlist);
                    }
                })
                .child(
                    text(label.to_owned())
                        .font(if entry == tab {
                            type_::NAME
                        } else {
                            type_::ROW
                        })
                        .color(if entry == tab { look.text } else { look.muted }),
                )
                .child(rune::el().w_full().h(2.0).fill(if entry == tab {
                    look.accent
                } else {
                    look.chat.alpha(0.0)
                })),
        );
    }
    let soon = || note(look, tr("Adding more from Icebreak is coming soon."));
    let mut page = col().key("profile-editor/tab-page").w_full().gap(12.0);
    match tab {
        Tab::Activity => {
            page = page.child(heading(look, tr("Current activity")));
            let cards = activity_cards(w, profile, false);
            if cards.is_empty() {
                page = page.child(note(look, tr("Nothing going on right now.")));
            }
            for card in cards {
                page = page.child(card);
            }
        }
        Tab::Board => {
            match board_note(core) {
                Some(words) => page = page.child(note(look, words)),
                None => {
                    page = page.child(if profile.widgets.is_empty() {
                        note(look, tr("Nothing on your board yet."))
                    } else {
                        heading(look, tr("Your Widgets"))
                    });
                    page = page.child(soon());
                }
            }
            for card in board_cards(w, profile, &ui.expanded, "profile-editor", true, toggle) {
                page = page.child(card);
            }
        }
        _ => {
            let items = match &profile.wishlist {
                Wishlist::Loaded(items) => items.as_slice(),
                _ => &[],
            };
            if !items.is_empty() {
                page = page.child(heading(
                    look,
                    &i18n::trn("{n} Item", "{n} Items", items.len()),
                ));
            }
            let words = wishlist_note(profile);
            if !words.is_empty() {
                page = page.child(note(look, words));
            } else if items.is_empty() {
                page = page.child(note(look, tr("Nothing on your wishlist yet.")));
            }
            if words.is_empty() || !items.is_empty() {
                page = page.child(soon());
            }
            for cards in wishlist_cards(w, items) {
                page = page.child(cards);
            }
        }
    }
    col().w_full().gap(12.0).child(heads).child(page)
}
