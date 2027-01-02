//! Server Profile, with Discord's words: what the server is called and looks
//! like, the games it plays, who may see it, and the card an invite shows,
//! live, beside them all. Each part edits the draft the bar saves. A wide
//! window spreads the parts over columns; the card stays in view as they
//! scroll.

use std::sync::Arc;

use icebreak_app_state::{
    Action, BANNER_COLORS, DESCRIPTION_LIMIT, ProfileInput, ProfilePage, ServerSettings,
    SettingsAction,
};
use icebreak_model::chat::Picture;
use icebreak_protocol::chat::ServerPicture;
use icebreak_text::i18n::{later, tr};
use rune::{El, SurfaceFit, col, el, row, text_input};

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_rune_kit::{
    form, icons,
    look::{Look, rgb, type_},
    pictures::image_fit,
    sheet,
    widgets::{Kind, server_corner, server_letters, small_button},
    window::Window,
};

mod games;
mod preview;
mod traits;

/// The room between two columns.
const BETWEEN: f32 = 40.0;
/// A column of fields at its widest.
const FIELDS: f32 = 520.0;
/// How far under the page's top the card stays as the page scrolls.
const PREVIEW_TOP: f32 = 24.0;

/// What each of [`BANNER_COLORS`] is called.
const COLOR_NAMES: [&str; BANNER_COLORS.len()] = [
    later("Brown"),
    later("Pink"),
    later("Red"),
    later("Orange"),
    later("Yellow"),
    later("Purple"),
    later("Blue"),
    later("Teal"),
    later("Green"),
    later("Graphite"),
];

/// How the page spreads over `room` points.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spread {
    /// All in one, the card first.
    Stacked,
    /// The parts in one column beside the card.
    One(f32),
    /// The fields, then the games, beside the card.
    Two(f32, f32),
    /// The fields in two columns, then the games, beside the card.
    Three(f32, f32),
}

fn spread(room: f32) -> Spread {
    if room < 720.0 {
        return Spread::Stacked;
    }
    let parts = room - preview::WIDTH - BETWEEN;
    if parts < 960.0 {
        Spread::One(parts)
    } else if parts < 1600.0 {
        let fields = ((parts - BETWEEN) * 0.45).min(FIELDS);
        Spread::Two(fields, parts - BETWEEN - fields)
    } else {
        Spread::Three(FIELDS, parts - 2.0 * (BETWEEN + FIELDS))
    }
}

pub(super) fn profile(w: &Window, core: &ServerSettings, page: &ProfilePage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let card = preview::card(w, core, page);
    let pile = |parts: Vec<El>| col().w_full().gap(28.0).children(parts);
    let column = |width: f32, parts: Vec<El>| pile(parts).w(width).min_w(0.0);
    // What it's called, then what it's like.
    let about = |w: &Window| vec![name(w), icon(w, core, page), description(w, page)];
    let character = |w: &Window, width: f32| {
        vec![
            banner(look, page, ready),
            traits::traits(w, page, width, ready),
            preview::private(w, page, width, ready),
        ]
    };
    let words = form::note(
        look,
        tr(
            "Customize how your server appears in invite links and, if enabled, in Server Discovery and Announcement Channel messages.",
        ),
    );
    let room = sheet::wide_room(w);
    let body = match spread(room) {
        Spread::Stacked => {
            let mut parts = vec![card];
            parts.extend(about(w));
            parts.extend(character(w, room));
            parts.push(games::games(w, page, room, ready));
            pile(parts)
        }
        Spread::One(width) => {
            let mut parts = about(w);
            parts.extend(character(w, width));
            parts.push(games::games(w, page, width, ready));
            beside(card, column(width, parts))
        }
        Spread::Two(fields, rest) => {
            let mut parts = about(w);
            parts.extend(character(w, fields));
            beside(
                card,
                row()
                    .gap(BETWEEN)
                    .items_start()
                    .child(column(fields, parts))
                    .child(column(rest, vec![games::games(w, page, rest, ready)])),
            )
        }
        Spread::Three(fields, rest) => beside(
            card,
            row()
                .gap(BETWEEN)
                .items_start()
                .child(column(fields, about(w)))
                .child(column(fields, character(w, fields)))
                .child(column(rest, vec![games::games(w, page, rest, ready)])),
        ),
    };
    col().w_full().gap(24.0).child(words).child(body)
}

/// The page's parts with the card beside them, which stays in view as they
/// scroll.
fn beside(card: El, parts: El) -> El {
    row()
        .w_full()
        .gap(BETWEEN)
        .items_start()
        .child(parts)
        .child(
            col()
                .key("server-settings/preview-column")
                .w(preview::WIDTH)
                .sticky_top(PREVIEW_TOP)
                .child(card),
        )
}

/// Sends something done on the page.
fn send(w: &mut Window, input: ProfileInput) {
    w.dispatch(Action::Settings(SettingsAction::ServerProfile(input)));
}

fn name(w: &Window) -> El {
    form::group([
        form::heading(&w.look, tr("Name")),
        form::field(
            &w.look,
            &w.server_settings_ui.name.edit,
            "server-settings/name",
            tr("Name"),
            "",
            |w| &mut w.server_settings_ui.name.edit,
        ),
    ])
}

/// The icon with Change and Remove.
fn icon(w: &Window, core: &ServerSettings, page: &ProfilePage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let reading = core.reading.is_some();
    let (url, new) = page.icon();
    let shown = picture_box(w, url, new, 80.0, 80.0, server_corner(80.0))
        .unwrap_or_else(|| server_letters(look, &page.name, 80.0));
    let mut buttons = row().gap(8.0).flex_wrap();
    if ready && !reading {
        buttons = buttons.child(small_button(
            look,
            "server-settings/icon-change",
            tr("Change Server Icon"),
            Kind::Plain,
            |w| w.pick_server_picture(ServerPicture::Icon),
        ));
    }
    if (url.is_some() || new.is_some()) && ready {
        buttons = buttons.child(small_button(
            look,
            "server-settings/icon-remove",
            tr("Remove Icon"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(
                    ServerPicture::Icon,
                )));
            },
        ));
    }
    let note = form::note(
        look,
        if reading {
            tr("Reading the picture...")
        } else {
            tr("We recommend an image of at least 512x512.")
        },
    );
    form::group([
        form::heading(look, tr("Icon")),
        row().w_full().gap(16.0).items_center().child(shown).child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .child(note)
                .child(buttons),
        ),
    ])
}

fn description(w: &Window, page: &ProfilePage) -> El {
    let look = &w.look;
    let left = DESCRIPTION_LIMIT as i64 - page.description.trim().chars().count() as i64;
    form::group([
        form::heading(look, tr("Description")),
        form::note(
            look,
            tr("How did your server get started? Why should people join?"),
        ),
        text_input(&w.server_settings_ui.description.edit, type_::BODY)
            .key("server-settings/description")
            .label(tr("Description"))
            .placeholder(tr("Tell people what your server is about."), look.faint)
            .color(look.text)
            .w_full()
            .min_h(120.0)
            .padding(12.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(|w: &mut Window| &mut w.server_settings_ui.description.edit),
        form::left(look, left),
    ])
}

/// The banner's colours, the chosen one ringed and ticked; a colour Discord's
/// client doesn't offer comes first, while it's the server's.
fn banner(look: &Look, page: &ProfilePage, ready: bool) -> El {
    const ACROSS: usize = 5;
    let own = page
        .original
        .banner
        .filter(|color| !BANNER_COLORS.contains(color))
        .map(|color| (color, tr("Current color")));
    let offered = BANNER_COLORS
        .into_iter()
        .zip(COLOR_NAMES.into_iter().map(tr));
    let colors: Vec<_> = own.into_iter().chain(offered).collect();
    let rows = colors.chunks(ACROSS).map(|colors| {
        let cells = colors.iter().map(|&(color, name)| {
            let chosen = page.banner == Some(color);
            let mut cell = preview::ground(look, Some(color))
                .key(format!("server-settings/banner/{color:06x}"))
                .role("radio")
                .label(name)
                .help(name)
                .focusable(ready)
                .grow(1.0)
                .flex_basis(0.0)
                .h(56.0)
                .radius(8.0)
                .center()
                .border(
                    if chosen { 3.0 } else { 1.0 },
                    if chosen { look.accent } else { look.line },
                );
            if chosen {
                // Dark under the tick, which then shows on any colour.
                cell = cell.child(
                    row()
                        .size(24.0, 24.0)
                        .center()
                        .radius(12.0)
                        .fill(rgb(0x000000).alpha(0.7))
                        .child(icons::draw(&icons::CHECK, 16.0, rgb(0xffffff))),
                );
            }
            if ready {
                cell = cell.on_press(move |w: &mut Window| send(w, ProfileInput::Banner(color)));
            }
            cell
        });
        // A short row's swatches are as wide as the others'.
        let empty = (colors.len()..ACROSS).map(|_| el().grow(1.0).flex_basis(0.0));
        row().w_full().gap(8.0).children(cells).children(empty)
    });
    form::group([
        form::heading(look, tr("Banner")),
        col().w_full().gap(8.0).children(rows),
    ])
}

/// A picture chosen and read but not yet saved, or the one Discord has.
fn picture_box(
    w: &Window,
    url: Option<&str>,
    new: Option<&Arc<Picture>>,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<El> {
    let picture = match new {
        Some(picture) => picture,
        None => w.client.state().pictures.get(url?)?,
    };
    Some(
        image_fit(picture, SurfaceFit::Fill)?
            .size(width, height)
            .radius(radius),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_takes_the_columns_its_room_allows() {
        assert_eq!(spread(343.0), Spread::Stacked, "a phone");
        assert!(matches!(spread(898.0), Spread::One(_)), "a laptop");
        assert!(
            matches!(spread(1538.0), Spread::Two(..)),
            "a full HD window"
        );
        let Spread::Three(fields, games) = spread(3058.0) else {
            panic!("an ultrawide");
        };
        assert_eq!(
            2.0 * (fields + BETWEEN) + games + BETWEEN + preview::WIDTH,
            3058.0,
            "nothing left over"
        );
    }
}
