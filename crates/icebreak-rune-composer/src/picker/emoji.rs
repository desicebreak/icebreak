//! Emoji tab inside the Expression Picker: search box, Favorites, Frequently
//! Used, each server's custom emoji grid (using `AppState::pictures` bitmaps),
//! and Unicode emoji groups.

use crate::picker::WindowPicker2;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, PickerAction};
use icebreak_model::{
    chat::{CustomEmoji, EmojiSet},
    emoji as names,
};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, Tx, col, row, text, text_input};

use super::PickerTarget;

use icebreak_rune_kit::{
    look::{Look, type_},
    pictures,
    window::Window,
};

const UNICODE_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Smileys",
        &[
            ("😀", "grinning"),
            ("😂", "joy"),
            ("🥹", "holding back tears"),
            ("😊", "blush"),
            ("😍", "heart eyes"),
            ("😎", "sunglasses"),
            ("🤔", "thinking"),
            ("😅", "sweat smile"),
            ("😭", "sob"),
            ("😡", "angry"),
            ("😴", "sleeping"),
            ("🤯", "mind blown"),
            ("🥳", "partying"),
            ("😇", "innocent"),
            ("🙃", "upside down"),
            ("🫡", "salute"),
        ],
    ),
    (
        "Gestures & Hearts",
        &[
            ("👍", "thumbsup"),
            ("👎", "thumbsdown"),
            ("👋", "wave"),
            ("👏", "clap"),
            ("🙏", "pray"),
            ("🤝", "handshake"),
            ("💪", "muscle"),
            ("👀", "eyes"),
            ("❤️", "heart"),
            ("🧡", "orange heart"),
            ("💛", "yellow heart"),
            ("💚", "green heart"),
            ("💙", "blue heart"),
            ("💜", "purple heart"),
            ("💔", "broken heart"),
            ("💯", "100"),
        ],
    ),
    (
        "Objects & Symbols",
        &[
            ("🔥", "fire"),
            ("🎉", "tada"),
            ("✨", "sparkles"),
            ("⭐", "star"),
            ("🚀", "rocket"),
            ("💡", "bulb"),
            ("📌", "pushpin"),
            ("🎵", "music"),
            ("☕", "coffee"),
            ("🍕", "pizza"),
            ("✅", "check"),
            ("❌", "cross"),
            ("⚠️", "warning"),
            ("❓", "question"),
            ("💬", "speech"),
            ("🧵", "thread"),
        ],
    ),
];

pub fn view(w: &Window) -> (El, El) {
    let look = &w.look;
    let state = w.client.state();
    let search = text_input(&w.picker.emoji_query, type_::ROW)
        .key("picker/emoji/search")
        .label(tr("Find an emoji"))
        .placeholder(tr("Find an emoji"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(34.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.picker.emoji_query);

    let query = w.picker.emoji_query.text.trim().to_ascii_lowercase();
    let mut sections = col().w_full().gap(12.0);

    // Favorites
    let favorites = &state.discord().emojis.favorites;
    if query.is_empty() && !favorites.is_empty() {
        let mut grid = row().w_full().gap(4.0).flex_wrap();
        for key in favorites.iter().take(24) {
            if let Some(glyph) = names::unicode_glyph(key) {
                grid = grid.child(unicode_tile(look, glyph, glyph, true, "fav"));
            }
        }
        sections = sections.child(section(look, tr("Favorites"), grid));
    }

    let sets: Vec<EmojiSet> = w.client.app.emoji_sets();
    let used = match w.picker.target {
        PickerTarget::React(_) => &state.discord().emojis.reactions,
        _ => &state.discord().emojis.frequent,
    };
    if query.is_empty() {
        let frequent = frequent_keys(w, used, &sets);
        if !frequent.is_empty() {
            let mut grid = row().w_full().gap(4.0).flex_wrap();
            for key in frequent.iter().take(24) {
                let is_fav = favorites.iter().any(|f| f == key);
                if let Some(glyph) = names::unicode_glyph(key) {
                    grid = grid.child(unicode_tile(look, glyph, glyph, is_fav, "freq"));
                } else if let Some(emoji) = sets
                    .iter()
                    .flat_map(|set| &set.emoji)
                    .find(|emoji| names::custom_key(emoji) == *key)
                {
                    let pic = state
                        .pictures
                        .get(&emoji.picture)
                        .and_then(|p| pictures::image_as(p, pictures::Kind::Emoji));
                    grid = grid.child(custom_tile(
                        look,
                        emoji,
                        (key.clone(), "freq-custom"),
                        is_fav,
                        pic,
                    ));
                }
            }
            sections = sections.child(section(look, tr("Frequently Used"), grid));
        }
    }

    // Server custom emoji sets
    let mut matched = false;
    for set in &sets {
        let filtered: Vec<&CustomEmoji> = set
            .emoji
            .iter()
            .filter(|e| query.is_empty() || e.text.to_ascii_lowercase().contains(&query))
            .collect();
        if filtered.is_empty() {
            continue;
        }
        matched = true;
        let mut grid = row().w_full().gap(6.0).flex_wrap();
        for emoji in filtered {
            let key = names::custom_key(emoji);
            let is_fav = favorites.iter().any(|f| f == &key);
            let pic = state
                .pictures
                .get(&emoji.picture)
                .and_then(|p| pictures::image_as(p, pictures::Kind::Emoji));
            grid = grid.child(custom_tile(look, emoji, (key, "custom"), is_fav, pic));
        }
        sections = sections.child(section(look, &set.server, grid));
    }

    // Unicode groups
    for &(group_name, items) in UNICODE_GROUPS {
        let matches: Vec<(&str, &str)> = items
            .iter()
            .copied()
            .filter(|(glyph, name)| {
                query.is_empty() || glyph.contains(&query) || name.contains(&query)
            })
            .collect();
        if matches.is_empty() {
            continue;
        }
        matched = true;
        let mut grid = row().w_full().gap(4.0).flex_wrap();
        for (glyph, name) in matches {
            let is_fav = favorites.iter().any(|f| f == glyph);
            grid = grid.child(unicode_tile(look, glyph, name, is_fav, "uni"));
        }
        sections = sections.child(section(look, group_name, grid));
    }

    if !query.is_empty() && !matched {
        sections = sections.child(
            text(i18n::fill(
                tr("No emoji match \"{}\"."),
                &[&w.picker.emoji_query.text.trim()],
            ))
            .font(type_::ROW)
            .color(look.muted)
            .wrap(),
        );
    }
    let foot = match w.picker.target {
        PickerTarget::Composer => tr("Pick an emoji for your message."),
        PickerTarget::React(_) => tr("Pick an emoji to react with."),
        PickerTarget::Status => tr("Pick an emoji for your status."),
    };
    sections = sections.child(text(foot).font(type_::SMALL).color(look.muted));
    (search, sections)
}

/// The keys of the emoji used most, from Discord's lists and this account's
/// own reactions, each once.
fn frequent_keys(w: &Window, used: &[String], sets: &[EmojiSet]) -> Vec<String> {
    let by_id: std::collections::HashMap<&str, &CustomEmoji> = sets
        .iter()
        .flat_map(|set| &set.emoji)
        .map(|emoji| (emoji.id.as_str(), emoji))
        .collect();
    let mut keys: Vec<String> = names::discord_keys(used, &by_id)
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let room = w.client.state().selected.as_deref();
    for key in w.client.app.frequent_reactions_in(room, 16) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn section(look: &Look, title: &str, body: El) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(
            text(title.to_owned())
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(body)
}

fn unicode_tile(look: &Look, glyph: &'static str, name: &str, is_fav: bool, prefix: &str) -> El {
    let fav_key = glyph.to_owned();
    row()
        .key(format!("picker/emoji/{prefix}/{name}"))
        .gap(2.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(
            row()
                .role("button")
                .label(name)
                .focusable(true)
                .size(38.0, 38.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| w.pick_emoji(glyph, tx))
                .child(text(glyph).font(type_::TITLE).color(look.text)),
        )
        .child(
            row()
                .key(format!("picker/emoji/star/{prefix}/{name}"))
                .role("button")
                .label(if is_fav {
                    tr("Remove from Favorites")
                } else {
                    tr("Add to Favorites")
                })
                .focusable(true)
                .size(18.0, 38.0)
                .center()
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Picker(PickerAction::FavoriteEmoji(fav_key.clone())));
                })
                .child(
                    rune::icon(
                        if is_fav {
                            &icons::STAR_FILLED
                        } else {
                            &icons::STAR
                        },
                        14.0,
                    )
                    .color(if is_fav { look.accent } else { look.faint }),
                ),
        )
}

fn custom_tile(
    look: &Look,
    emoji: &CustomEmoji,
    (key, prefix): (String, &str),
    is_fav: bool,
    pic: Option<El>,
) -> El {
    let pick = key.clone();
    let fav_key = key;
    let label = emoji.text.clone();
    let face = match pic {
        Some(img) => img.size(32.0, 32.0).radius(4.0).label(&label),
        None => text(if emoji.usable {
            label.clone()
        } else {
            format!("🔒 {label}")
        })
        .font(type_::SMALL)
        .color(if emoji.usable { look.text } else { look.muted })
        .truncate(),
    };
    row()
        .key(format!("picker/emoji/{prefix}/{}", emoji.id))
        .h(40.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(
            row()
                .role("button")
                .label(&label)
                .focusable(true)
                .h(36.0)
                .px(4.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| w.pick_emoji(&pick, tx))
                .child(face),
        )
        .child(
            row()
                .key(format!("picker/emoji/{prefix}-star/{}", emoji.id))
                .role("button")
                .label(if is_fav {
                    tr("Remove from Favorites")
                } else {
                    tr("Add to Favorites")
                })
                .focusable(true)
                .size(18.0, 36.0)
                .center()
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Picker(PickerAction::FavoriteEmoji(fav_key.clone())));
                })
                .child(
                    rune::icon(
                        if is_fav {
                            &icons::STAR_FILLED
                        } else {
                            &icons::STAR
                        },
                        14.0,
                    )
                    .color(if is_fav { look.accent } else { look.faint }),
                ),
        )
}
