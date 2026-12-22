//! Unicode and server emoji share the same picker and account shortcuts.
use super::{
    PickerTarget, WindowPicker, WindowPicker2,
    grid::{self, Grid},
};
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, PickerAction};
use icebreak_model::{chat::CustomEmoji, emoji as names, ids};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    pictures,
    widgets::initials,
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, Tx, col, el, row, text, text_input};
use std::{collections::HashMap, sync::Arc};

type Favorites = HashMap<String, Arc<str>>;

pub fn view(w: &Window) -> (El, El) {
    let look = &w.look;
    let state = w.client.state();
    let search = super::search(
        w,
        text_input(&w.picker.emoji_query, type_::ROW)
            .key("picker/emoji/search")
            .label(tr("Find an emoji"))
            .placeholder(tr("Find the perfect emoji"), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.picker.emoji_query),
    );
    let tone = w.prefs.get::<u8>("emoji_skin_tone").unwrap_or_default();
    let search = super::tools::emoji_bar(w, search, tone);
    let query = w.picker.emoji_query.text.trim().to_ascii_lowercase();
    let sets = w.client.app.emoji_sets();
    let by_id: HashMap<_, _> = sets
        .iter()
        .flat_map(|s| &s.emoji)
        .map(|e| (e.id.as_str(), e))
        .collect();
    let account_state = state.discord();
    let account = &account_state.emojis;
    let mut favorites = Favorites::new();
    let mut ordered = Vec::new();
    for stored in &account.favorites {
        if let Some(key) = names::discord_key(stored, &by_id)
            .map(|v| v.0)
            .or_else(|| names::unicode_glyph(stored).map(str::to_owned))
            && !favorites.contains_key(&key)
        {
            favorites.insert(key.clone(), Arc::from(stored.as_str()));
            ordered.push(key);
        }
    }
    let favorites = Arc::new(favorites);
    let mut grid = Grid::new(w);
    // What the footer shows until a tile is pointed at.
    let mut first = None::<String>;
    if query.is_empty() {
        // The open server's most used emoji come first, those of them the
        // account's sets hold.
        if w.picker.target != PickerTarget::Status
            && let Some(id) = state.selected.as_deref().and_then(ids::server_of)
            && let Some(top) = account_state.top_emojis.get(id)
            && let Some(server) = state.servers.iter().find(|server| server.id == id)
        {
            let mut cells = row().w_full().flex_wrap();
            let mut shown = false;
            for emoji in top.iter().filter_map(|id| by_id.get(id.as_str())) {
                first.get_or_insert_with(|| format!("custom/{}", emoji.id));
                cells = cells.child(custom_tile(w, emoji, &favorites, "top"));
                shown = true;
            }
            if shown {
                grid = grid.add(
                    w,
                    &i18n::fill(tr("Top Emojis in {}"), &[&server.name]),
                    |size, ink| icons::draw(&icons::TROPHY, size.min(grid::ICON), ink),
                    cells,
                );
            }
        }
        let used = match w.picker.target {
            PickerTarget::React(_) => &account.reactions,
            _ => &account.frequent,
        };
        let mut frequent: Vec<_> = names::discord_keys(used, &by_id)
            .into_iter()
            .map(|v| v.0)
            .collect();
        for key in w
            .client
            .app
            .frequent_reactions_in(state.selected.as_deref(), 16)
        {
            if !frequent.contains(&key) {
                frequent.push(key);
            }
        }
        for (prefix, title, keys, icon) in [
            ("fav", tr("Favorites"), ordered, &icons::STAR_FILLED),
            ("freq", tr("Frequently Used"), frequent, &icons::CLOCK),
        ] {
            let mut cells = row().w_full().flex_wrap();
            let mut shown = false;
            for key in &keys {
                let tile = if let Some(glyph) = names::unicode_glyph(key) {
                    first.get_or_insert_with(|| describe(names::with_tone(glyph, tone), None));
                    unicode_tile(look, glyph, glyph, &favorites, prefix, tone)
                } else if let Some(e) = key.rsplit_once(':').and_then(|(_, id)| by_id.get(id)) {
                    first.get_or_insert_with(|| format!("custom/{}", e.id));
                    custom_tile(w, e, &favorites, prefix)
                } else {
                    continue;
                };
                shown = true;
                cells = cells.child(tile);
            }
            if shown {
                grid = grid.add(
                    w,
                    title,
                    |size, ink| icons::draw(icon, size.min(grid::ICON), ink),
                    cells,
                );
            }
        }
    }

    let mut matched = false;
    for set in &sets {
        let mut cells = row().w_full().flex_wrap();
        let mut shown = false;
        for emoji in &set.emoji {
            if !query.is_empty() && !emoji.text.to_ascii_lowercase().contains(&query) {
                continue;
            }
            first.get_or_insert_with(|| format!("custom/{}", emoji.id));
            cells = cells.child(custom_tile(w, emoji, &favorites, "custom"));
            shown = true;
        }
        if shown {
            matched = true;
            grid = grid.add(
                w,
                &set.server,
                |size, _| {
                    w.icon(set.icon.as_deref(), size, size / 2.)
                        .unwrap_or_else(|| initials(look, &set.server, size))
                },
                cells,
            );
        }
    }
    let width = super::panel_width(w);
    let columns = ((width - 2. - 48. - 16.) / 48.).floor().max(1.) as usize;
    let mut sections = Vec::new();
    let mut count = 0;
    let before = grid.sections();
    for (at, group) in names::picker::groups().iter().enumerate() {
        let entries = group.matching(&query);
        if entries.is_empty() {
            continue;
        }
        if let Some(entry) = entries.first() {
            first.get_or_insert_with(|| {
                describe(names::with_tone(entry.glyph, tone), Some(entry.name))
            });
        }
        let icon = icons::draw(grid::category_icon(at), grid::ICON, grid.ink(w));
        grid = grid.shortcut(w, tr(group.title), icon, format!("picker/unicode/{count}"));
        let start = count;
        count += 1;
        if !grid::folded(w, tr(group.title)) {
            count += entries.len().div_ceil(columns);
        }
        sections.push((start, at, group, entries));
    }
    if count > 0 {
        matched = true;
        // A single virtual list shares the viewport budget across categories.
        let starts: Vec<usize> = sections.iter().map(|section| section.0).collect();
        let body = col()
            .key("picker/unicode")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                48.,
                |_: &Window, index| format!("picker/unicode/{index}").into(),
                move |w: &Window, index| {
                    let nth = sections.partition_point(|section| section.0 <= index) - 1;
                    let (start, at, group, entries) = &sections[nth];
                    if *start == index {
                        // The list keys its rows itself, so the head sits in one.
                        return row().w_full().child(grid::heading(
                            w,
                            tr(group.title),
                            icons::draw(grid::category_icon(*at), 14.0, w.look.text),
                        ));
                    }
                    let mut line = row().w_full().h(48.);
                    let offset = (index - start - 1) * columns;
                    for e in entries.iter().skip(offset).take(columns) {
                        line = line.child(unicode_tile(
                            &w.look, e.glyph, e.name, &favorites, "uni", tone,
                        ));
                    }
                    line
                },
            )
            .on_visible_rows(move |w: &mut Window, range| {
                let nth = starts.partition_point(|start| *start <= range.start);
                let section = (!range.is_empty()).then(|| before + nth.saturating_sub(1));
                let changed = w.picker.row_section != section;
                w.picker.row_section = section;
                changed
            });
        grid = grid.append(body);
    }
    if !query.is_empty() && !matched {
        return (
            search,
            col().px(12.).child(
                text(i18n::fill(
                    tr("No emoji match \"{}\"."),
                    &[&w.picker.emoji_query.text.trim()],
                ))
                .font(type_::ROW)
                .color(look.muted)
                .wrap(),
            ),
        );
    }
    let foot = match w.picker.target {
        PickerTarget::Composer => tr("Pick an emoji for your message."),
        PickerTarget::React(_) => tr("Pick an emoji to react with."),
        PickerTarget::Status => tr("Pick an emoji for your status."),
    };
    // A reaction's or status's picker says what the pick is for until then.
    let shown = w.picker.hovered.as_deref().or(first
        .as_deref()
        .filter(|_| w.picker.target == PickerTarget::Composer));
    let preview = shown.map(|hovered| {
        if let Some(id) = hovered.strip_prefix("custom/") {
            if let Some(emoji) = by_id.get(id) {
                let origin = sets
                    .iter()
                    .find(|set| set.emoji.iter().any(|e| e.id == id))
                    .map(|set| set.server.as_str());
                let image = state
                    .pictures
                    .get(&emoji.picture)
                    .and_then(|pic| pictures::image_as(pic, pictures::Kind::Emoji));
                return grid::preview(w, image, &emoji.text, origin, None);
            }
            return grid::preview(w, None, foot, None, None);
        }
        // A Unicode emoji's description is its glyph and its name.
        match hovered.split_once("  ") {
            Some((glyph, name)) => {
                let image = text(glyph)
                    .font(rune::TextStyle::new(24., 400.))
                    .color(look.text);
                grid::preview(w, Some(image), name, None, None)
            }
            None => grid::preview(w, None, hovered, None, None),
        }
    });
    (search, grid.finish(w, foot, preview))
}

fn tile(look: &Look, button: El, star: El, name: String) -> El {
    row()
        .size(48., 48.)
        .center()
        .hover_group()
        .on_hover_change(grid::describe(name))
        .hover(look.active)
        .radius(8.)
        .child(button.size(48., 48.).center().role("button"))
        .child(star.absolute(30., 0.))
}

fn unicode_tile(
    look: &Look,
    glyph: &'static str,
    name: &str,
    favorites: &Favorites,
    prefix: &str,
    tone: u8,
) -> El {
    let stored = favorites.get(glyph).cloned();
    let unnamed = name == glyph;
    let glyph = names::with_tone(glyph, tone);
    let button = row()
        .key(format!("picker/emoji/{prefix}/{name}"))
        .label(name)
        .help(name)
        .focusable(true)
        .on_press(move |w: &mut Window, tx: &mut Tx| w.pick_emoji(glyph, tx))
        .child(
            text(glyph)
                .font(rune::TextStyle::new(38., 400.))
                .color(look.text),
        );
    let star = grid::favorite(
        look,
        format!("picker/emoji/star/{prefix}/{name}"),
        stored.is_some(),
        move |w| {
            if let Some(name) = stored
                .as_deref()
                .map(str::to_owned)
                .or_else(|| names::discord_name(glyph))
            {
                w.dispatch(Action::Picker(PickerAction::FavoriteEmoji(name)));
            }
        },
    );
    tile(
        look,
        button,
        star,
        describe(glyph, (!unnamed).then_some(name)),
    )
}

/// What the footer says of a Unicode emoji: its glyph, then its name, which
/// is looked up where the tile has none.
fn describe(glyph: &str, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{glyph}  :{name}:"),
        None => format!("{glyph}  {}", names::shortcode(glyph)),
    }
}

fn custom_tile(w: &Window, e: &CustomEmoji, favorites: &Favorites, prefix: &str) -> El {
    let look = &w.look;
    let key = names::custom_key(e);
    let active = favorites.contains_key(&key);
    let pic = w
        .client
        .state()
        .pictures
        .get(&e.picture)
        .and_then(|p| pictures::image_as(p, pictures::Kind::Emoji));
    let face = match pic {
        Some(img) => img.size(40., 40.),
        // Blank until its picture comes, as Discord's is.
        None => el(),
    };
    let mut button = row()
        .key(format!("picker/emoji/{prefix}/{}", e.id))
        .label(&e.text)
        .help(&e.text)
        .focusable(e.usable)
        .child(face);
    if e.usable {
        button = button.on_press(move |w: &mut Window, tx: &mut Tx| w.pick_emoji(&key, tx));
    } else {
        button = button.child(text("🔒").absolute(0., 0.));
    }
    let id = e.id.clone();
    let star = grid::favorite(
        look,
        format!("picker/emoji/{prefix}-star/{id}"),
        active,
        move |w| {
            w.dispatch(Action::Picker(PickerAction::FavoriteEmoji(id.clone())));
        },
    );
    let picture = e.picture.clone();
    tile(look, button, star, format!("custom/{}", e.id))
        .on_visible(move |w: &mut Window, shown, _| w.emoji_seen(&picture, shown))
}
