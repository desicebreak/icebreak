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
use rune::{Align, Color, El, SurfaceFit, Tx, col, el, row, text, text_input};

use super::{
    PickerTarget, WindowPicker2,
    emoji_cache::{self, EmojiPlan, Favorites, MixedItem, SectionIcon, SectionItems, describe},
    grid::{self, Grid},
    playing::Tile,
    rows::{self, Rows},
    width::{list_width, spread},
};

fn plan(w: &Window) -> Arc<EmojiPlan> {
    let query = w.picker.emoji_query.text.trim().to_lowercase();
    emoji_cache::get_or_build(w, &query, w.prefs.emoji_skin_tone())
}

fn rows_of(w: &Window, plan: &EmojiPlan, columns: usize) -> Rows {
    Rows::new(
        columns,
        plan.sections
            .iter()
            .map(|section| rows::unfolded(w, &section.title, section.items.len())),
    )
}

/// The pictures of the custom emoji on screen and near it, once for each
/// place the list is at.
pub(super) fn near(w: &mut Window) -> Option<Vec<String>> {
    let plan = plan(w);
    let (columns, _) = spread(list_width(w), 48., 0.);
    rows::to_ask(w, plan.stamp, columns).then(|| {
        let rows = rows_of(w, &plan, columns);
        rows::once(
            rows.near(&w.picker.rows)
                .flat_map(|(nth, first)| plan.sections[nth].items.pictures(first, columns)),
        )
    })
}

/// The custom emoji's tiles between `from` and `to`, down the list.
pub(super) fn tiles(w: &Window, from: f32, to: f32, each: &mut dyn FnMut(Tile<'_>)) {
    let plan = plan(w);
    let (columns, _) = spread(list_width(w), 48., 0.);
    for (nth, first, y) in rows_of(w, &plan, columns).between(from, to, 48.) {
        let pictures = plan.sections[nth].items.pictures(first, columns);
        for (at, src) in pictures.enumerate() {
            each(Tile {
                at: (nth << 32) + first + at,
                y,
                height: 48.,
                src,
            });
        }
    }
}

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
    let plan = plan(w);

    if !w.picker.emoji_query.text.trim().is_empty() && !plan.matched {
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

    let (columns, gap) = spread(list_width(w), 48., 0.);
    let mut grid = Grid::new(w);
    let rows = Arc::new(rows_of(w, &plan, columns));
    for (nth, section) in plan.sections.iter().enumerate() {
        let icon = section_icon(w, &section.icon, grid::RAIL, grid.ink(w));
        let key = format!("picker/emoji-row/{}", rows.start(nth));
        grid = grid.shortcut(w, &section.title, icon, key);
    }
    if rows.count > 0 {
        let row_of = Arc::clone(&rows);
        let row_plan = Arc::clone(&plan);
        let body = col()
            .key("picker/emoji-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                rows.count,
                48.,
                |_: &Window, index| format!("picker/emoji-row/{index}").into(),
                move |w: &Window, index| {
                    let (nth, first) = row_of.at(index);
                    let section = &row_plan.sections[nth];
                    let Some(offset) = first else {
                        let face = section_icon(w, &section.icon, grid::HEAD, w.look.text);
                        return row().w_full().child(grid::heading(w, &section.title, face));
                    };
                    let mut line = row().w_full().h(48.).gap(gap);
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
            .on_visible_rows(move |w: &mut Window, range| rows::seen(w, &rows, range));
        grid = grid.append(body);
    }

    let foot = match w.picker.target {
        PickerTarget::Composer | PickerTarget::Aside => tr("Pick an emoji for your message."),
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

/// A custom emoji's tile, whose picture moves while it's on screen.
fn custom_tile(w: &Window, e: &CustomEmoji, favorites: &Favorites, prefix: &str) -> El {
    let look = &w.look;
    let key = names::custom_key(e);
    let active = favorites.contains_key(key.as_str());
    let pic = w
        .client
        .state()
        .pictures
        .get(&e.picture)
        .and_then(|p| pictures::image_in_list(p, SurfaceFit::Fit, pictures::Kind::Emoji));
    let face = match pic {
        Some(img) => img.size(40., 40.),
        // Blank until its picture comes, as Discord's is.
        None => el(),
    };
    let mut button = row()
        .key(format!("picker/emoji/{prefix}/{}", e.id))
        .label(&e.text)
        .focusable(e.usable)
        .child(face);
    if e.usable {
        button = button.on_press(move |w: &mut Window, tx: &mut Tx| w.pick_emoji(&key, tx));
    } else {
        button = button.child(super::locked(look).absolute(0., 0.));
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
    tile(look, button, star, format!("custom/{}", e.id))
}
