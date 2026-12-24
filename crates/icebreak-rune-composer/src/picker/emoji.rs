//! Unicode and server emoji share the same picker and account shortcuts.

use std::sync::Arc;

use icebreak_app_state::{Action, PickerAction};
use icebreak_model::{chat::CustomEmoji, emoji as names};
use icebreak_rune_kit::{
    emoji_fonts, icons,
    look::{Look, type_},
    pictures,
    widgets::initials,
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{Align, Color, El, Tx, col, el, row, text, text_input};

use super::{
    PickerTarget, WindowPicker, WindowPicker2,
    emoji_cache::{self, Favorites, MixedItem, SectionIcon, SectionItems, describe},
    grid::{self, Grid},
};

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
    let tone = w.prefs.emoji_skin_tone();
    let search = super::tools::emoji_bar(w, search, tone);
    let query = w.picker.emoji_query.text.trim().to_lowercase();
    let plan = emoji_cache::get_or_build(w, &query, tone);

    if !query.is_empty() && !plan.matched {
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

    let width = super::panel_width(w);
    let columns = ((width - 2. - 48. - 16.) / 48.).floor().max(1.) as usize;
    let mut grid = Grid::new(w);
    let mut starts = Vec::with_capacity(plan.sections.len());
    let mut count = 0usize;
    for section in &plan.sections {
        let icon = section_icon(w, &section.icon, grid::RAIL, grid.ink(w));
        grid = grid.shortcut(w, &section.title, icon, format!("picker/emoji-row/{count}"));
        starts.push(count);
        count += 1;
        if !grid::folded(w, &section.title) {
            count += section.items.len().div_ceil(columns);
        }
    }
    if count > 0 {
        let starts = Arc::new(starts);
        let row_starts = Arc::clone(&starts);
        let row_plan = Arc::clone(&plan);
        let body = col()
            .key("picker/emoji-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                48.,
                |_: &Window, index| format!("picker/emoji-row/{index}").into(),
                move |w: &Window, index| {
                    let nth = row_starts.partition_point(|&start| start <= index) - 1;
                    let start = row_starts[nth];
                    let section = &row_plan.sections[nth];
                    if start == index {
                        let face = section_icon(w, &section.icon, grid::HEAD, w.look.text);
                        return row().w_full().child(grid::heading(w, &section.title, face));
                    }
                    let offset = (index - start - 1) * columns;
                    let mut line = row().w_full().h(48.);
                    match &section.items {
                        SectionItems::Custom { prefix, items } => {
                            for emoji in items.iter().skip(offset).take(columns) {
                                line =
                                    line.child(custom_tile(w, emoji, &row_plan.favorites, prefix));
                            }
                        }
                        SectionItems::Mixed { prefix, items } => {
                            for item in items.iter().skip(offset).take(columns) {
                                line = line.child(match item {
                                    MixedItem::Unicode(glyph) => unicode_tile(
                                        &w.look,
                                        glyph,
                                        glyph,
                                        &row_plan.favorites,
                                        prefix,
                                        tone,
                                    ),
                                    MixedItem::Custom(emoji) => {
                                        custom_tile(w, emoji, &row_plan.favorites, prefix)
                                    }
                                });
                            }
                        }
                        SectionItems::Unicode { entries } => {
                            for e in entries.iter().skip(offset).take(columns) {
                                let (glyph, name) = (e.glyph(), e.name());
                                line = line.child(unicode_tile(
                                    &w.look,
                                    glyph,
                                    name,
                                    &row_plan.favorites,
                                    "uni",
                                    tone,
                                ));
                            }
                        }
                    }
                    line
                },
            )
            .on_visible_rows(move |w: &mut Window, range| {
                let nth = starts.partition_point(|&start| start <= range.start);
                let section = (!range.is_empty()).then(|| nth.saturating_sub(1));
                let changed = w.picker.row_section != section;
                w.picker.row_section = section;
                changed
            });
        grid = grid.append(body);
    }

    let foot = match w.picker.target {
        PickerTarget::Composer => tr("Pick an emoji for your message."),
        PickerTarget::React(_) => tr("Pick an emoji to react with."),
        PickerTarget::Status => tr("Pick an emoji for your status."),
    };
    let shown = w.picker.hovered.as_deref().or(plan
        .first
        .as_deref()
        .filter(|_| w.picker.target == PickerTarget::Composer));
    let preview = shown.map(|hovered| {
        if let Some(id) = hovered.strip_prefix("custom/") {
            if let Some((emoji, origin)) = plan.by_id.get(id) {
                let image = state
                    .pictures
                    .get(&emoji.picture)
                    .and_then(|pic| pictures::image_as(pic, pictures::Kind::Emoji));
                return grid::preview(w, image, &emoji.text, Some(origin.as_str()), None);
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

fn section_icon(w: &Window, icon: &SectionIcon, size: f32, ink: Color) -> El {
    match icon {
        SectionIcon::Glyph(glyph) => icons::draw(glyph, size.min(grid::ICON), ink),
        SectionIcon::Server { name, icon } => w
            .icon(icon.as_deref(), size, size / 2.)
            .unwrap_or_else(|| initials(&w.look, name, size)),
        SectionIcon::Category(at) => {
            icons::draw(grid::category_icon(*at), size.min(grid::ICON), ink)
        }
    }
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
    let glyph = emoji_fonts::toned(glyph, tone);
    let shown = names::shortcode(glyph);
    let button = row()
        .key(format!("picker/emoji/{prefix}/{name}"))
        .label(shown.as_str())
        .help(shown.as_str())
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
    tile(look, button, star, describe(glyph))
}

fn custom_tile(w: &Window, e: &CustomEmoji, favorites: &Favorites, prefix: &str) -> El {
    let look = &w.look;
    let key = names::custom_key(e);
    let active = favorites.contains_key(key.as_str());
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
