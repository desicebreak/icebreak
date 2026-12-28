//! One tile of the rail: its face, pill, badges and menus.

#[cfg(feature = "plugins")]
use crate::plugins::column::WindowPluginsColumn;
use icebreak_app_state::{Ahead, Navigation};
use icebreak_rune_kit::{icons, motion};
use icebreak_rune_people::menu::place::WindowMenuPlace;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
use rune::{Color, El, Tx, col, el, row, text};

use icebreak_text::i18n::{self, tr};

use super::{ICON, drag, press, press_home};
use crate::inbox::WindowInbox;
use icebreak_rune_kit::{
    look::Look,
    rail::{Home, Item, Kind, Media, server_initials},
    widgets::{count_pill, group_avatar, initials},
    window::Window,
};

/// The green of a speaker while this account is in a call there.
const LIVE: u32 = 0x23a559;
/// The pill's heights: tile open, pointed at, unread.
const PILL_OPEN: f32 = 40.0;
const PILL_POINTED: f32 = 20.0;
const PILL_UNREAD: f32 = 8.0;

/// A folder's colour at some opacity.
pub fn tinted(tint: u32, alpha: f32) -> Color {
    Color::srgb(tint).alpha(alpha)
}

/// The DM home's tile.
pub fn home(w: &Window, home: &Home) -> El {
    let look = &w.look;
    let tile = shell(
        look,
        "rail/dms",
        tr("Direct messages"),
        icons::draw(
            &icons::LOGO,
            24.0,
            if home.selected {
                look.on_accent
            } else {
                look.accent
            },
        ),
        Marks {
            selected: home.selected,
            unread: home.unread,
            mentions: home.mentions,
            ..Marks::default()
        },
        12.0,
    )
    .on_press(|w: &mut Window| press_home(w));
    row().child(loads(tile, Ahead::Place(Navigation::DirectMessages)))
}

#[derive(Default)]
pub struct Marks {
    pub selected: bool,
    pub unread: bool,
    pub mentions: u64,
    pub call: bool,
    pub media: Option<Media>,
    pub tint: Option<u32>,
}

/// The inbox's tile, under the DM home on a phone or tablet, which has no
/// title bar to hold its button.
pub fn inbox(w: &Window) -> El {
    let look = &w.look;
    let open = w.inbox_ui.open;
    let glyph = icons::draw(
        &icons::INBOX,
        22.0,
        if open { look.on_accent } else { look.secondary },
    );
    let marks = Marks {
        selected: open,
        ..Marks::default()
    };
    row().child(
        shell(look, "rail/inbox", tr("Inbox"), glyph, marks, 20.0)
            .on_press(|w: &mut Window| w.toggle_inbox()),
    )
}

/// A tile's frame: the pill beside it, the mentions on its foot and the
/// speaker on its head.
fn shell(look: &Look, key: &str, name: &str, face: El, marks: Marks, rest: f32) -> El {
    let pills = pills(look, key, &marks);
    let ground = match marks.tint {
        Some(tint) => tinted(tint, if marks.selected { 0.5 } else { 0.3 }),
        None if marks.selected => look.accent,
        None => look.hover,
    };
    let mut icon = el()
        .key(key.to_owned())
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .help_side(rune::Side::Right)
        .focusable(true)
        .size(ICON, ICON)
        .radius(rest)
        .fill(ground)
        .hover(marks.tint.map_or(look.accent, |tint| tinted(tint, 0.55)))
        .center()
        .hover_group()
        .child(face);
    for pill in pills {
        icon = icon.child(pill);
    }
    if marks.mentions > 0 {
        icon = icon.child(count_pill(look, marks.mentions).absolute(ICON - 18.0, ICON - 16.0));
    }
    if let Some(media) = marks.media {
        let glyph = match media {
            Media::Voice => &icons::SPEAKER,
            Media::Video => &icons::VIDEO,
            Media::Screen => &icons::SCREEN_SHARE,
        };
        icon = icon.child(
            el().size(18.0, 18.0)
                .radius(9.0)
                .fill(if marks.call {
                    Color::srgb(LIVE)
                } else {
                    look.sidebar
                })
                .center()
                .absolute(ICON - 16.0, -4.0)
                .child(icons::draw(glyph, 12.0, look.text)),
        );
    }
    icon
}

fn label(look: &Look, short: &str, open: bool) -> El {
    text(short.to_owned())
        .font(rune::TextStyle::new(
            match short.chars().count() {
                0..=2 => 18.0,
                3..=4 => 16.0,
                5 => 14.0,
                _ => 12.0,
            },
            500.0,
        ))
        .color(if open { look.on_accent } else { look.text })
}

/// What a server, folder, DM or button of the rail shows on its tile.
fn face(w: &Window, item: &Item) -> El {
    let look = &w.look;
    let selected = item.selected;
    let glyph =
        |icon, open: bool| icons::draw(icon, 24.0, if open { look.on_accent } else { look.text });
    match &item.kind {
        Kind::Dm => {
            let side = ICON;
            w.icon(item.icon.as_deref(), side, side / 2.0)
                .or_else(|| {
                    item.group
                        .as_ref()
                        .map(|pair| group_avatar(w, pair, side, look.rail))
                })
                .unwrap_or_else(|| initials(look, &item.name, side))
        }
        Kind::Favorites => glyph(&icons::STAR_FILLED, selected),
        Kind::Server | Kind::Nested { .. } => w
            .icon(item.icon.as_deref(), ICON, 12.0)
            .unwrap_or_else(|| label(look, &server_initials(&item.name), selected)),
        Kind::Folder { preview, .. } if preview.is_empty() => glyph(&icons::FOLDER, false),
        Kind::Folder { preview, .. } => preview_grid(w, preview),
        Kind::Add => glyph(&icons::PLUS, false),
        Kind::Discover => glyph(&icons::COMPASS, selected),
        Kind::Divider => el(),
    }
}

/// One server on a closed folder's tile, small enough for the folder's
/// colour to show around the four.
const PREVIEW: f32 = 14.0;

/// A closed folder's first servers, two across.
fn preview_grid(w: &Window, preview: &[(String, Option<String>)]) -> El {
    let cell = |(letters, icon): &(String, Option<String>)| {
        w.icon(icon.as_deref(), PREVIEW, 4.5).unwrap_or_else(|| {
            el().size(PREVIEW, PREVIEW)
                .radius(4.5)
                .fill(w.look.raised)
                .center()
                .child(
                    text(letters.chars().take(1).collect::<String>())
                        .font(rune::TextStyle::new(9.0, 600.0))
                        .color(w.look.text),
                )
        })
    };
    let mut grid = col().gap(3.0);
    for pair in preview.chunks(2) {
        grid = grid.child(row().gap(3.0).children(pair.iter().map(cell)));
    }
    grid
}

/// `tile` loads what it opens on ahead of its press.
fn loads(tile: El, place: Ahead) -> El {
    crate::ahead::pressed(tile, place.clone()).on_hover_change(
        move |w: &mut Window, over: bool, tx: &mut Tx| {
            tx.live_only();
            crate::ahead::over(w, &place, over, tx);
        },
    )
}

/// Scrolls the DM list to the conversation opened from its tile, which may be
/// above or below what shows of it.
fn reveal(kind: super::KindTag, id: &str, tx: &mut Tx) {
    if matches!(kind, super::KindTag::Dm) {
        tx.scroll_into_view_in("sidebar", id);
    }
}

/// A tile of the list: pressed, dragged and dropped on, opened with a right
/// click, marked read with the middle one. In a plugin's column (`column`) its
/// keys are the column's own, a press tells the plugin and it isn't dragged.
pub fn item(w: &Window, item: &Item, column: bool) -> El {
    let look = &w.look;
    let key = match &item.kind {
        Kind::Dm => format!("rail/dm/{}", item.id),
        Kind::Favorites => "rail/favorites".to_owned(),
        Kind::Add => "rail/add-server".to_owned(),
        Kind::Discover => "rail/discover".to_owned(),
        _ => format!("rail/{}", item.id),
    };
    let key = if column {
        key.replacen("rail/", "column/", 1)
    } else {
        key
    };
    let folder = matches!(item.kind, Kind::Folder { .. });
    let marks = Marks {
        selected: item.selected && !folder,
        unread: item.unread,
        mentions: item.mentions,
        call: item.call,
        media: item.media,
        tint: match &item.kind {
            Kind::Folder { tint, .. } => Some(*tint),
            _ => None,
        },
    };
    let rest = if matches!(item.kind, Kind::Dm) {
        ICON / 2.0
    } else {
        12.0
    };
    // A server Discord reports down says so in its tooltip.
    let name = if item.unavailable {
        i18n::fill(tr("{} (unavailable in a Discord outage)"), &[&item.name])
    } else {
        item.name.clone()
    };
    let tile = shell(look, &key, &name, face(w, item), marks, rest);
    let id: std::rc::Rc<str> = item.id.as_str().into();
    let kind = super::KindTag::of(&item.kind);
    let mut tile = if column {
        let pressed = item.clone();
        tile.on_press(move |w: &mut Window, tx: &mut Tx| {
            w.plugin_column_click(&pressed, true);
            press(w, &pressed.id, kind);
            reveal(kind, &pressed.id, tx);
        })
    } else {
        let pressed_id = id.clone();
        tile.on_press(move |w: &mut Window, tx: &mut Tx| {
            press(w, &pressed_id, kind);
            reveal(kind, &pressed_id, tx);
        })
    };
    if matches!(
        item.kind,
        Kind::Dm | Kind::Server | Kind::Nested { .. } | Kind::Folder { .. }
    ) && !item.id.starts_with(icebreak_rune_kit::rail::PLUGIN_ITEM)
    {
        let menu = id.clone();
        let read = id.clone();
        tile = tile
            .on_secondary_press(move |w: &mut Window, at, tx| {
                w.felt(tx);
                w.open_place_menu(&menu, (at.x, at.y), false);
            })
            .on_middle_press(move |w: &mut Window| {
                w.dispatch(icebreak_app_state::Action::MarkRead(read.to_string()));
            });
    }
    let ahead = match item.kind {
        Kind::Dm => Some(Ahead::Room(item.id.clone())),
        Kind::Server | Kind::Nested { .. } => {
            Some(Ahead::Place(Navigation::Server(item.id.clone())))
        }
        _ => None,
    };
    if let Some(place) = ahead {
        tile = loads(tile, place);
    }
    if column {
        return row().child(tile);
    }
    row().child(drag::arm(w, tile, item, id))
}

/// The pill at the tile's edge: tall while the tile is open; otherwise a dot
/// while it's unread, and half the height of an open one under the pointer.
/// The tile is a hover group, so the pointed pill and the dot swap on its
/// hover with no state of ours (a child doesn't take its parent's hover
/// style, but it does take `group_*`).
fn pills(look: &Look, key: &str, marks: &Marks) -> Vec<El> {
    let at = |height: f32| {
        el().w(4.0)
            .h(height)
            .radius(2.0)
            .fill(look.text)
            .absolute((ICON - super::WIDTH) / 2.0, (ICON - height) / 2.0)
    };
    // One pill, the dot stretching as the tile opens.
    let standing = |height| {
        at(height)
            .key(format!("{key}/pill"))
            .motion(motion::CONTROL)
    };
    if marks.selected {
        return vec![standing(PILL_OPEN)];
    }
    let mut pills = Vec::new();
    if marks.unread {
        pills.push(standing(PILL_UNREAD).group_opacity(1.0, 0.0));
    }
    pills.push(
        at(PILL_POINTED)
            .key(format!("{key}/pill-pointed"))
            .group_opacity(0.0, 1.0),
    );
    pills
}
