//! Discord's Active Now beside the friends list: friends together in a
//! server's voice channel, or in one game party, or each on their own doing
//! something Discord can name, a card each, with how long they've been at
//! it. The cards are made as Discord's `NowPlayingViewStore` makes them.

mod cards;

use icebreak_app_state::Action;
use icebreak_text::{clock, i18n::tr};
use rune::{El, ScrollSpec, col, el, row, text};

use self::cards::{Card, CardRow, RowKind, cards, elapsed, since};

use crate::menu::person::{CONTEXT_MENU, opens_menu};
use icebreak_rune_kit::{
    look::type_,
    widgets::{avatar, initials},
    window::Window,
};

/// Discord's friends page hides Active Now in a window this wide or
/// narrower, and gives it 30% of the page, from 360 px to 420 px.
const WINDOW: f32 = 1200.0;
const SHARE: f32 = 0.3;
const MIN_WIDTH: f32 = 360.0;
const MAX_WIDTH: f32 = 420.0;
/// A window too narrow for the column but taller than wide, a monitor on its
/// side, has the cards over the list: from this width, in at most this much
/// of its height, side by side from this width each.
const ABOVE_FROM: f32 = 900.0;
const ABOVE_SHARE: f32 = 0.36;
const ABOVE_CARD: f32 = 300.0;
/// A card's names and titles, and the line under its names.
const NAME: rune::TextStyle = rune::TextStyle::new(14.0, 600.0);
const DOING: rune::TextStyle = rune::TextStyle::new(13.0, 500.0);

/// The column's width in a window `window_width` wide; none where it hides.
pub(crate) fn width(window_width: f32) -> f32 {
    if window_width <= WINDOW {
        return 0.0;
    }
    ((window_width - 376.0) * SHARE).clamp(MIN_WIDTH, MAX_WIDTH)
}

/// `main`, the friends list, with Active Now beside it when the window is
/// wide enough, or over it when the window is tall.
pub fn beside(w: &Window, main: El, window_width: f32) -> El {
    let width = width(window_width);
    if width == 0.0 {
        return above(w, main, window_width);
    }
    row()
        .key("friends/with-active")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.)
        .w_full()
        .child(main)
        .child(el().w(1.0).h_full().fill(w.look.line))
        .child(column(w, width - 1.0))
}

/// The cards over `main` in a tall window; nothing while no one is at
/// anything, as the list is what the page is for.
fn above(w: &Window, main: El, window_width: f32) -> El {
    let layout = w.mobile.layout();
    if w.compact() || window_width < ABOVE_FROM || layout.height <= layout.width {
        return main;
    }
    let cards = cards(w.client.state());
    if cards.is_empty() {
        return main;
    }
    let now = clock::now_ms() / 1000;
    let drawn = cards.iter().enumerate();
    let drawn = drawn.map(|(index, card)| active_card(w, index, card, now));
    let across = ((window_width - 376.0 - 40.0) / ABOVE_CARD) as usize;
    let strip = col()
        .key("active-now")
        .w_full()
        .pl(24.0)
        .pr(16.0)
        .pt(16.0)
        .gap(12.0)
        .child(title(w))
        .child(
            col()
                .key("active-now/cards")
                .w_full()
                .max_h(layout.height * ABOVE_SHARE)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(crate::spread::deal(drawn.collect(), across.max(1))),
        );
    col()
        .key("friends/with-active")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .w_full()
        .child(strip)
        .child(main)
}

fn title(w: &Window) -> El {
    row().w_full().h(22.0).items_center().child(
        text(tr("Active Now"))
            .font(rune::TextStyle::new(18., 700.))
            .color(w.look.text),
    )
}

fn column(w: &Window, width: f32) -> El {
    let look = &w.look;
    let cards = cards(w.client.state());
    let mut page = col()
        .key("active-now")
        .w(width)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .padding(16.0)
        .gap(12.0)
        .child(title(w));
    if cards.is_empty() && w.client.state().discord_opening() {
        return page;
    }
    if cards.is_empty() {
        return page.child(
            col()
                .w_full()
                .items_center()
                .gap(6.0)
                .pt(8.0)
                .child(
                    text(tr("It's quiet for now..."))
                        .font(type_::TITLE)
                        .color(look.text),
                )
                .child(
                    text(tr(
                        "When a friend starts an activity \u{2014} like playing a game or hanging out on voice \u{2014} we'll show it here!",
                    ))
                    .font(type_::SMALL)
                    .color(look.muted)
                    .wrap()
                    .w_full(),
                ),
        );
    }
    let now = clock::now_ms() / 1000;
    let mut list = col().w_full().gap(12.0);
    for (index, card) in cards.iter().enumerate() {
        list = list.child(active_card(w, index, card, now));
    }
    page = page.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    );
    page
}

fn active_card(w: &Window, index: usize, card: &Card, now: u64) -> El {
    let look = &w.look;
    let when = card
        .start
        .map(|start| format!(" \u{2013} {}", since(now.saturating_sub(start))))
        .unwrap_or_default();
    let decoration = card
        .decoration
        .as_deref()
        .filter(|_| w.prefs.flag("decorations", true));
    let mut face = avatar(
        w,
        card.face.avatar.as_deref(),
        &card.face.name,
        32.,
        None,
        look.raised,
    );
    if let Some(frame) = w.icon(decoration, 40., 0.) {
        face = el()
            .size(32., 32.)
            .child(face)
            .child(frame.absolute(-4., -4.));
    }
    let head = row()
        .w_full()
        .h(68.0)
        .px(16.0)
        .gap(14.0)
        .items_center()
        .child(icebreak_rune_kit::widgets::with_presence(
            face,
            look,
            32.,
            card.presence,
            look.raised,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(card.title.clone())
                        .font(NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(format!("{}{when}", card.doing))
                        .font(DOING)
                        .color(look.muted)
                        .truncate(),
                ),
        );
    let head = opens_menu(
        head.key(format!("active-now/{index}/head"))
            .hover(look.hover)
            .children(w.icon(card.icon.as_deref(), 24., 6.)),
        &card.face.id,
        &card.title,
        CONTEXT_MENU,
    );
    let mut body = col()
        .key(format!("active-now/{index}"))
        .w_full()
        .radius(16.0)
        .clip_rounded(16.)
        .border(1., look.line)
        .fill(look.raised)
        .child(head);
    for (at, entry) in card.rows.iter().enumerate() {
        body = body.child(active_row(w, (index, at), &card.face.id, entry, now));
    }
    w.loading(
        body,
        [
            card.face.avatar.as_deref(),
            decoration,
            card.icon.as_deref(),
        ]
        .into_iter()
        .flatten()
        .chain(card.rows.iter().flat_map(|entry| {
            entry
                .icon
                .as_deref()
                .into_iter()
                .chain(entry.faces.iter().filter_map(|face| face.avatar.as_deref()))
        })),
    )
}

/// A row of a card: a voice channel's opens the channel, any other the menu
/// of `user`, whose card it is, and a face the menu of whose it is.
fn active_row(
    w: &Window,
    (card, index): (usize, usize),
    user: &str,
    entry: &CardRow,
    now: u64,
) -> El {
    let look = &w.look;
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(entry.title.clone())
            .font(NAME)
            .color(look.text)
            .truncate(),
    );
    if !entry.detail.is_empty() {
        words = words.child(
            text(entry.detail.clone())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    if entry.kind == RowKind::Detail
        && let Some(start) = entry.start
    {
        words = words.child(
            text(elapsed(now.saturating_sub(start)))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    let side = 32.0;
    let radius = if entry.kind == RowKind::Voice {
        side / 2.0
    } else {
        8.0
    };
    let icon = entry
        .icon
        .as_deref()
        .and_then(|url| w.icon(Some(url), side, radius))
        .unwrap_or_else(|| {
            if entry.named.is_empty() {
                el().size(side, side)
            } else {
                initials(look, &entry.named, side)
            }
        });
    let mut line = row()
        .key(format!("active-now/{card}/{index}"))
        .w_full()
        .px(16.0)
        .py(17.0)
        .fill(look.chat)
        .gap(14.0)
        .items_center()
        .child(icon)
        .child(words);
    if !entry.faces.is_empty() || entry.more > 0 {
        let mut faces = row().gap(-6.0).items_center();
        for face in &entry.faces {
            let shown = avatar(w, face.avatar.as_deref(), &face.name, 22.0, None, look.chat);
            faces = faces.child(opens_menu(
                el().size(22., 22.)
                    .key(format!("active-now/{card}/{index}/{}", face.id))
                    .help(&face.name)
                    .child(shown),
                &face.id,
                &face.name,
                CONTEXT_MENU,
            ));
        }
        if entry.more > 0 {
            // The faces overlap; the count stands clear of the last one.
            faces = faces.child(
                text(format!("+{}", entry.more))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .ml(10.0),
            );
        }
        line = line.child(faces);
    }
    line = line.hover(look.hover);
    match entry.room.clone() {
        Some(room) => line
            .role("button")
            .label(&entry.detail)
            .focusable(true)
            .on_press(move |w: &mut Window| w.dispatch(Action::SelectRoom(room.clone()))),
        None => opens_menu(line, user, &entry.title, CONTEXT_MENU),
    }
}
