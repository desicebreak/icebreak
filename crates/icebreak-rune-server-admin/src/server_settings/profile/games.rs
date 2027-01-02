//! Games: those the server says it plays, a search, and the covers of what
//! its members play, or of what the search found, to add or take out.

use icebreak_app_state::{GAMES_LIMIT, ProfileInput, ProfilePage};
use icebreak_rune_kit::{form, icons, look::type_, pictures::image_fit, window::Window};
use icebreak_text::i18n::{self, tr};
use rune::{El, SurfaceFit, col, el, row, text};

use super::send;

/// A cover's least width, and the room between two.
const NARROWEST: f32 = 168.0;
const BETWEEN: f32 = 12.0;
/// The same in a column under [`SLIM`] wide, as on a laptop or a phone.
const NARROWEST_SLIM: f32 = 100.0;
const SLIM: f32 = 560.0;

pub(super) fn games(w: &Window, page: &ProfilePage, width: f32, ready: bool) -> El {
    let look = &w.look;
    let games = &page.games;
    let search = form::field(
        look,
        &w.server_settings_ui.game_search.edit,
        "server-settings/game-search",
        tr("Search for a game..."),
        tr("Search for a game..."),
        |w| &mut w.server_settings_ui.game_search.edit,
    );
    let mut parts = vec![
        form::heading(look, tr("Games")),
        form::note(look, tr("What games does your server play?")),
        search.max_w(640.0),
    ];
    // There with none chosen too, so choosing one moves no cover.
    let chips = page.chosen.iter().map(|id| chip(w, page, id, ready));
    parts.push(
        row()
            .key("server-settings/games-chosen")
            .w_full()
            .min_h(w.tap(30.0))
            .gap(8.0)
            .items_center()
            .flex_wrap()
            .children(chips)
            .child(
                text(i18n::fill(
                    tr("{0} of {1} games"),
                    &[&page.chosen.len(), &GAMES_LIMIT],
                ))
                .font(type_::SMALL)
                .color(look.muted),
            ),
    );
    let (title, shown, none) = if games.searching() {
        (
            tr("Search Results"),
            &games.found,
            tr("No games match your search."),
        )
    } else {
        (
            tr("Your Members Play"),
            &games.top,
            tr("Discord hasn't seen your members play anything yet."),
        )
    };
    parts.push(
        text(title)
            .font(type_::HEADING)
            .color(look.secondary)
            .pt(8.0),
    );
    parts.push(match shown {
        None => form::note(look, tr("Loading...")),
        Some(Err(why)) => form::error(look, why),
        Some(Ok(ids)) if ids.is_empty() => form::note(look, none),
        Some(Ok(ids)) => grid(w, page, ids, width, ready),
    });
    form::group(parts)
}

/// The games' covers, as many across as fit, filling the width.
fn grid(w: &Window, page: &ProfilePage, ids: &[String], width: f32, ready: bool) -> El {
    let narrowest = if width < SLIM {
        NARROWEST_SLIM
    } else {
        NARROWEST
    };
    let across = (((width + BETWEEN) / (narrowest + BETWEEN)) as usize).max(1);
    let side = ((width - (across - 1) as f32 * BETWEEN) / across as f32).floor();
    let rows = ids.chunks(across).map(|ids| {
        row()
            .gap(BETWEEN)
            .items_start()
            .children(ids.iter().map(|id| tile(w, page, id, side, ready)))
    });
    col()
        .key("server-settings/games")
        .w_full()
        .gap(16.0)
        .children(rows)
}

fn named<'a>(page: &'a ProfilePage, id: &str) -> &'a str {
    page.games
        .game(id)
        .map_or(tr("Unknown game"), |game| game.name.as_str())
}

/// A game's cover with its name under it; a chosen one is ringed and ticked.
fn tile(w: &Window, page: &ProfilePage, id: &str, side: f32, ready: bool) -> El {
    let look = &w.look;
    let name = named(page, id);
    let chosen = page.chosen.iter().any(|known| known == id);
    let may = ready && (chosen || page.chosen.len() < GAMES_LIMIT);
    let height = (side * 4.0 / 3.0).round();
    let picture = page
        .games
        .game(id)
        .and_then(|game| game.cover.as_deref())
        .and_then(|url| w.client.state().pictures.get(url))
        .and_then(|picture| image_fit(picture, SurfaceFit::Fill));
    let mut cover = match picture {
        Some(picture) => el().child(picture.absolute(0.0, 0.0).size(side, height).radius(8.0)),
        None => {
            el().fill(look.field)
                .center()
                .child(icons::draw(&icons::GAMEPAD, 32.0, look.muted))
        }
    }
    .size(side, height)
    .radius(8.0);
    if chosen {
        cover = cover
            .child(
                el().absolute(0.0, 0.0)
                    .size(side, height)
                    .radius(8.0)
                    .border(3.0, look.accent),
            )
            .child(
                row()
                    .absolute(side - 36.0, 10.0)
                    .size(26.0, 26.0)
                    .center()
                    .radius(13.0)
                    .fill(look.accent)
                    .child(icons::draw(&icons::CHECK, 16.0, look.on_accent)),
            );
    }
    let mut tile = col()
        .key(format!("server-settings/game/{id}"))
        .role("checkbox")
        .label(name)
        .focusable(may)
        .w(side)
        .gap(6.0)
        .radius(8.0)
        .child(cover)
        .child(
            text(name.to_owned())
                .font(type_::SMALL)
                .color(if chosen { look.text } else { look.secondary })
                .w_full()
                .truncate(),
        );
    if may {
        let id = id.to_owned();
        tile = tile
            .hover(look.hover)
            .on_press(move |w: &mut Window| send(w, ProfileInput::Game(id.clone())));
    } else if ready {
        tile = tile.help(i18n::fill(
            tr("A server lists up to {} games."),
            &[&GAMES_LIMIT],
        ));
    }
    tile
}

/// A chosen game, which a press takes out.
fn chip(w: &Window, page: &ProfilePage, id: &str, ready: bool) -> El {
    let look = &w.look;
    let name = named(page, id);
    let label = i18n::fill(tr("Remove {}"), &[&name]);
    let mut chip = row()
        .key(format!("server-settings/game-chosen/{id}"))
        .role("button")
        .label(label.as_str())
        .help(label.as_str())
        .focusable(ready)
        .max_w_full()
        .h(w.tap(30.0))
        .px(10.0)
        .gap(6.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(
            text(name.to_owned())
                .font(type_::SMALL)
                .color(look.text)
                .truncate(),
        )
        .child(icons::draw(&icons::X, 14.0, look.secondary));
    if ready {
        let id = id.to_owned();
        chip = chip
            .hover(look.hover)
            .on_press(move |w: &mut Window| send(w, ProfileInput::Game(id.clone())));
    }
    chip
}
