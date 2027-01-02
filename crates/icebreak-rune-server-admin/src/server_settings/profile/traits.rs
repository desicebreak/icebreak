//! Up to five traits, each an emoji and a word or two, and the emoji to
//! choose from under them while one's button is pressed.

use icebreak_app_state::{ProfileInput, ProfilePage, TRAITS};
use icebreak_model::emoji;
use icebreak_rune_kit::{
    emoji_fonts::draws,
    form, icons,
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, TextStyle, col, el, row, text, text_input};

use super::send;
use crate::server_settings::state::Typed;

/// The narrowest a trait's field is beside another.
const NARROWEST: f32 = 200.0;
const BETWEEN: f32 = 8.0;
/// A tile of the emoji to choose from, and how many show at most.
const TILE: f32 = 38.0;
const TILES: usize = 120;

pub(super) fn traits(w: &Window, page: &ProfilePage, width: f32, ready: bool) -> El {
    let look = &w.look;
    let across = (((width + BETWEEN) / (NARROWEST + BETWEEN)) as usize).clamp(1, 3);
    let cell = (width - (across - 1) as f32 * BETWEEN) / across as f32;
    let fields = (0..TRAITS).map(|at| field(w, page, at, ready).w(cell));
    let mut group = form::group([
        form::heading(look, tr("Traits")),
        form::note(
            look,
            tr("Add up to 5 traits to show off your server's interests and personality."),
        ),
        row().w_full().gap(BETWEEN).flex_wrap().children(fields),
    ]);
    if let Some(at) = w.server_settings_ui.trait_emoji.filter(|_| ready) {
        group = group.child(choices(w, page, at));
    }
    group
}

/// A trait's field, its emoji's button at its start.
fn field(w: &Window, page: &ProfilePage, at: usize, ready: bool) -> El {
    let look = &w.look;
    let number = at + 1;
    let open = w.server_settings_ui.trait_emoji == Some(at);
    let label = i18n::fill(tr("Emoji for trait {}"), &[&number]);
    let shown = match page.traits[at].emoji.as_deref() {
        Some(emoji) => text(emoji.to_owned()).font(TextStyle::new(18.0, 400.0)),
        None => icons::draw(&icons::SMILE, 18.0, look.muted),
    };
    let mut button = row()
        .key(format!("server-settings/trait/{at}/emoji"))
        .role("button")
        .label(label.as_str())
        .help(label.as_str())
        .focusable(ready)
        .size(32.0, 32.0)
        .center()
        .radius(6.0)
        .fill(if open { look.active } else { look.field })
        .child(shown);
    if ready {
        button = button
            .hover(look.hover)
            .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                let ui = &mut w.server_settings_ui;
                ui.trait_emoji = (ui.trait_emoji != Some(at)).then_some(at);
                ui.emoji_search = Typed::default();
                if ui.trait_emoji.is_some() {
                    tx.focus_when_shown("server-settings/trait-emoji/search", false);
                }
            });
    }
    row()
        .h(40.0)
        .pl(4.0)
        .items_center()
        .radius(6.0)
        .fill(look.field)
        .child(button)
        .child(
            text_input(&w.server_settings_ui.traits[at].edit, type_::ROW)
                .key(format!("server-settings/trait/{at}"))
                .label(i18n::fill(tr("Trait {}"), &[&number]))
                .align_y(Align::Center)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .h(40.0)
                .px(8.0)
                .on_edit(move |w: &mut Window| &mut w.server_settings_ui.traits[at].edit),
        )
}

/// The emoji to choose from: Discord takes only Unicode ones here.
fn choices(w: &Window, page: &ProfilePage, at: usize) -> El {
    let look = &w.look;
    let query = w
        .server_settings_ui
        .emoji_search
        .edit
        .text
        .trim()
        .to_lowercase();
    let groups = emoji::picker::groups(draws);
    // With nothing typed, some of each kind.
    let most = if query.is_empty() {
        TILES / groups.len().max(1)
    } else {
        TILES
    };
    let found: Vec<&str> = groups
        .iter()
        .flat_map(|group| {
            let entries = group.entries.iter().filter(|emoji| emoji.matches(&query));
            entries.take(most)
        })
        .map(|emoji| emoji.glyph())
        .take(TILES)
        .collect();
    let mut top = row().w_full().gap(8.0).items_center().child(
        form::field(
            look,
            &w.server_settings_ui.emoji_search.edit,
            "server-settings/trait-emoji/search",
            tr("Search emoji"),
            tr("Search emoji"),
            |w| &mut w.server_settings_ui.emoji_search.edit,
        )
        .grow(1.0)
        .min_w(0.0),
    );
    if page.traits[at].emoji.is_some() {
        top = top.child(small_button(
            look,
            "server-settings/trait-emoji/remove",
            tr("Remove Emoji"),
            Kind::Plain,
            move |w| choose(w, at, None),
        ));
    }
    let list = if found.is_empty() {
        form::note(look, tr("No emoji match your search"))
    } else {
        let tiles = found.into_iter().map(|glyph| {
            let name = emoji::shortcode(glyph);
            el().key(format!("server-settings/trait-emoji/{glyph}"))
                .role("button")
                .label(name.as_str())
                .help(name.as_str())
                .focusable(true)
                .size(TILE, TILE)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .child(text(glyph).font(TextStyle::new(22.0, 400.0)))
                .on_press(move |w: &mut Window| choose(w, at, Some(glyph.to_owned())))
        });
        row().w_full().flex_wrap().children(tiles)
    };
    col()
        .key("server-settings/trait-emoji")
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.panel)
        .border(1.0, look.line)
        .child(top)
        .child(
            col()
                .key("server-settings/trait-emoji/list")
                .w_full()
                .max_h(5.0 * TILE)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
}

fn choose(w: &mut Window, at: usize, emoji: Option<String>) {
    w.server_settings_ui.trait_emoji = None;
    send(w, ProfileInput::TraitEmoji(at, emoji));
}
