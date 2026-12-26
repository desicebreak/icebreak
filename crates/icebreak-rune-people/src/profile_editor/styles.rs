//! What the editor customizes beside the card: the avatar, decoration,
//! effect, nameplate and banner tiles, the theme, and the name's styles.

use crate::profile_editor::WindowProfileEditor;
use icebreak_app_state::{ProfileEditor, ProfileText};
use icebreak_protocol::chat::ProfilePicture;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text};

use super::{
    card::{LOCKED, SHOP, needs_nitro},
    parse_colour,
};
use crate::name_style;
use icebreak_rune_kit::{
    fonts,
    look::{Look, rgb, type_},
    widgets::line,
    window::Window,
};

/// The styles column's width.
pub(super) const SIDE: f32 = 241.0;
/// A tile's width, two to a row.
const TILE: f32 = (SIDE - 32.0 - 8.0) / 2.0;

/// What a tile does when pressed.
type Press = Box<dyn Fn(&mut Window, &mut rune::Tx)>;

/// A tile of the column: raised, lit under the pointer while it does
/// something, filled with a colour where it has one. `locked` greys one this
/// account can't use.
fn cell(
    look: &Look,
    key: &str,
    label: &str,
    content: El,
    height: f32,
    fill: Option<rune::Color>,
    press: Option<Press>,
) -> El {
    let mut cell = row()
        .key(key.to_owned())
        .w_full()
        .h(height)
        .center()
        .radius(6.0)
        .fill(fill.unwrap_or(look.raised))
        .child(content);
    if let Some(press) = press {
        cell = cell
            .role("button")
            .label(label)
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window, tx: &mut rune::Tx| press(w, tx));
    }
    cell
}

fn plus(look: &Look) -> El {
    text("+").font(type_::TITLE).color(look.text)
}

fn shop() -> Option<Press> {
    Some(Box::new(|_, tx| {
        let _ = tx.open_url(SHOP);
    }))
}

fn group(look: &Look, title: &str, body: El) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(text(title.to_owned()).font(type_::NAME).color(look.text))
        .child(body)
}

/// A group whose controls Nitro sets: greyed with a line saying so where
/// this account has none.
fn nitro_group(look: &Look, title: &str, body: El, key: &str, locked: bool) -> El {
    if !locked {
        return group(look, title, body);
    }
    group(look, title, body.dim(LOCKED)).child(needs_nitro(look, key))
}

/// What the main profile wears, down the card's left, in the order
/// Discord's editor has it; what only Discord's shop sets opens it.
pub(super) fn column(w: &Window, core: &ProfileEditor) -> El {
    let look = &w.look;
    let ready = !core.loading() && !core.saving && core.reading.is_none();
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let name = if core.name.trim().is_empty() {
        own.map(|own| own.name.clone()).unwrap_or_default()
    } else {
        core.name.clone()
    };
    let avatar_enabled = ready && core.may_picture(ProfilePicture::Avatar);
    let banner_enabled = ready && core.may_picture(ProfilePicture::Banner);
    let look_enabled = core.may_write(ProfileText::ThemeTop);
    let face = |side: f32| {
        super::picture(w, core, ProfilePicture::Avatar, (side, side), side / 2.0)
            .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &name, side))
    };
    // What the account wears shows on its tile, over the plus that gets one.
    let worn = w.client.state().discord();
    let plate = worn.nameplate.as_ref().map_or_else(
        || {
            row()
                .gap(8.0)
                .px(8.0)
                .items_center()
                .child(face(26.0))
                .child(plus(look))
        },
        |plate| {
            let ground = row()
                .w_full()
                .h(42.0)
                .px(8.0)
                .gap(8.0)
                .items_center()
                .radius(6.0);
            crate::members::nameplate(w, plate, ground, 42.0, look.raised, false)
                .child(face(26.0))
                .child(text(name.clone()).font(type_::NAME).color(look.text))
        },
    );
    let nameplate = cell(
        look,
        "profile-editor/nameplate",
        tr("Nameplate"),
        plate,
        42.0,
        None,
        shop(),
    );
    let avatar = cell(
        look,
        "profile-editor/tile-avatar",
        tr("Change Avatar"),
        face(64.0),
        100.0,
        None,
        avatar_enabled.then(|| {
            Box::new(|w: &mut Window, _: &mut rune::Tx| {
                w.pick_profile_picture(ProfilePicture::Avatar);
            }) as Press
        }),
    );
    let decoration = cell(
        look,
        "profile-editor/tile-decoration",
        tr("Avatar & Decoration"),
        w.icon(worn.decoration.as_deref(), 76.0, 0.0)
            .unwrap_or_else(|| plus(look)),
        100.0,
        None,
        shop(),
    );
    let styled = core.name_style();
    let font = styled.map_or(11, |style| style.font);
    let ink = styled
        .and_then(|style| style.colors().first().copied())
        .map_or(look.text, |color| look.name(color, look.raised));
    let style = cell(
        look,
        "profile-editor/tile-style",
        tr("Display Name Style"),
        fonts::name_text(font, &name, type_::NAME)
            .color(ink)
            .truncate(),
        42.0,
        None,
        look_enabled.then(|| {
            Box::new(|w: &mut Window, tx: &mut rune::Tx| {
                fonts::name_fonts(tx);
                name_style::open(w);
            }) as Press
        }),
    );
    let theme_fill = core
        .theme()
        .ok()
        .flatten()
        .map(|theme| rgb(theme[0]))
        .or_else(|| parse_colour(&core.theme_top).map(rgb));
    let theme = cell(
        look,
        "profile-editor/tile-theme",
        tr("Theme & Banner"),
        el(),
        100.0,
        theme_fill,
        None,
    );
    let accent = core
        .accent()
        .ok()
        .flatten()
        .or_else(|| core.profile.as_ref().and_then(|profile| profile.accent))
        .or_else(|| own.and_then(|own| own.accent))
        .map(rgb);
    let banner_face = match super::picture(w, core, ProfilePicture::Banner, (TILE, 100.0), 6.0) {
        Some(picture) => picture,
        None if accent.is_none() => text(tr("No banner")).font(type_::SMALL).color(look.muted),
        None => el(),
    };
    let banner = cell(
        look,
        "profile-editor/tile-banner",
        tr("Change Banner"),
        banner_face,
        100.0,
        accent,
        banner_enabled.then(|| {
            Box::new(|w: &mut Window, _: &mut rune::Tx| {
                w.pick_profile_picture(ProfilePicture::Banner);
            }) as Press
        }),
    );
    let effect = cell(
        look,
        "profile-editor/tile-effect",
        tr("Profile Effect & Frame"),
        if own.is_some_and(|own| own.effect.is_some()) {
            text(tr("Effect on")).font(type_::SMALL).color(look.text)
        } else {
            plus(look)
        },
        100.0,
        None,
        shop(),
    );
    let frame = cell(
        look,
        "profile-editor/tile-frame",
        tr("Profile Effect & Frame"),
        plus(look),
        100.0,
        None,
        shop(),
    );
    // Each tile is held to its half of the row, however wide its picture.
    let half = |tile: El| el().w(0.0).grow(1.0).child(tile);
    let tiles = |a: El, b: El| row().w_full().gap(8.0).child(half(a)).child(half(b));
    let list = col()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .child(group(look, tr("Nameplate"), nameplate))
        .child(group(
            look,
            tr("Avatar & Decoration"),
            tiles(avatar, decoration),
        ))
        .child(nitro_group(
            look,
            tr("Display Name Style"),
            style,
            "profile-editor/style-nitro",
            !core.nitro(),
        ))
        .child(nitro_group(
            look,
            tr("Theme & Banner"),
            tiles(theme, banner),
            "profile-editor/banner-nitro",
            !core.nitro(),
        ))
        .child(group(
            look,
            tr("Profile Effect & Frame"),
            tiles(effect, frame),
        ));
    // A phone shows them under the card, in its scroll.
    if w.compact() {
        return col()
            .key("profile-editor/styles")
            .w_full()
            .fill(look.sidebar)
            .child(list);
    }
    col()
        .key("profile-editor/styles")
        .w(SIDE)
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .h(50.0)
                .pl(16.0)
                .pr(8.0)
                .items_center()
                .child(
                    text(tr("Main Profile"))
                        .font(type_::NAME)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(
                    row()
                        .key("profile-editor/hide-styles")
                        .role("button")
                        .label(tr("Hide Styles"))
                        .focusable(true)
                        .size(30.0, 30.0)
                        .center()
                        .radius(6.0)
                        .hover(look.hover)
                        .on_press(|w: &mut Window| w.areas.profile.editor.side = false)
                        .child(text("»").font(type_::TITLE).color(look.secondary)),
                ),
        )
        .child(line(look))
        .child(
            col()
                .key("profile-editor/styles-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
}

/// Show Styles: a tab on the card's edge once the column has gone.
pub(super) fn show(w: &Window) -> El {
    let look = &w.look;
    row()
        .key("profile-editor/show-styles")
        .role("button")
        .label(tr("Show Styles"))
        .focusable(true)
        .w(30.0)
        .h(36.0)
        .center()
        .radius(6.0)
        .fill(look.sidebar)
        .hover(look.hover)
        .on_press(|w: &mut Window| w.areas.profile.editor.side = true)
        .child(rune::icon(&icons::BRUSH, 16.0).color(look.text))
}
