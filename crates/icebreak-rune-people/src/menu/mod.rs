//! Right-click menus: a list of rows at the pointer, each with its label, a
//! tick or checkbox, a subtitle, a line above it, and a submenu beside it.
//! `place.rs` builds a server's, channel's, category's, folder's or DM's
//! menu from the core's choices, `person.rs` someone's, `notify.rs` the
//! mute times and notification levels both offer, `labels.rs` the words,
//! and `choose.rs` carries out the row chosen (docs/client/menus.md).

pub mod activity;
mod choose;
mod fold;
pub(crate) mod labels;
mod notify;
pub mod person;
pub mod place;
mod voice;

use icebreak_app_state::{Action, MenuChoice};
use icebreak_model::voice::Command;
use icebreak_rune_kit::{icons, motion};
use rune::{Align, El, ScrollSpec, Side, col, el, row, text};

pub use person::CONTEXT_MENU;

pub use icebreak_rune_kit::ui::menu::Act;
pub use icebreak_rune_kit::ui::menu::Check;
pub use icebreak_rune_kit::ui::menu::Menu;
pub use icebreak_rune_kit::ui::menu::Row;
use icebreak_rune_kit::{look::type_, ui::frame_rate, window::Window};

/// What a menu draws over its rows.
type Head = fn(&Window) -> El;

/// How wide a menu is at least.
const WIDTH: f32 = 198.0;
/// The Back row over a submenu's page on a phone.
const BACK: f32 = 48.0;

/// The width `rows` need for their labels to show whole.
fn width(rows: &[Row]) -> f32 {
    icebreak_rune_kit::widgets::menu_width(
        WIDTH,
        rows.iter().map(|entry| {
            let mut beside = 0.0;
            if lead(entry).is_some() {
                beside += 28.0;
            }
            if !matches!(entry.check, Check::None) {
                beside += 28.0;
            }
            if !entry.submenu.is_empty() {
                beside += 24.0;
            }
            (entry.label.as_ref(), beside)
        }),
    )
}

/// The icon a row starts with.
fn lead(entry: &Row) -> Option<&'static rune::Icon> {
    entry.icon.or(match entry.act {
        Act::Place(MenuChoice::CopyId) => Some(&icons::ID),
        Act::Place(MenuChoice::AddFavorite | MenuChoice::RemoveFavorite) => {
            Some(&icons::STAR_FILLED)
        }
        _ => None,
    })
}

/// The menu over the window: a backdrop that closes it, the rows at the
/// pointer, and the open submenu beside its row.
pub fn view(w: &Window, menu: &Menu) -> El {
    if w.compact() {
        return sheet(w, menu);
    }
    let folding = folds(w).then(|| w.prefs.flag("submenus_slide", true));
    let list = panel(
        w,
        "menu/list",
        (menu.head, &menu.rows),
        Level::Main(menu.sub),
        folding,
        |index| format!("menu/row/{index}"),
    );
    // At the pointer, sliding up where the window ends under it.
    let (x, y) = menu.at;
    let list =
        match (menu.above, menu.under) {
            (Some(control), _) => motion::popover(list, Side::Top, Align::Start).anchored_fit(
                control,
                Side::Top,
                Align::Start,
                6.0,
            ),
            (None, Some(control)) => motion::popover(list, Side::Bottom, Align::Start)
                .anchored_fit(control, Side::Bottom, Align::Start, 6.0),
            (None, None) => {
                list.anchored_rect_fit([x, y, 1.0, 1.0], Side::Right, Align::Start, 0.0)
            }
        };
    let mut layer = motion::layer(
        el().key("menu")
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("menu/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(|w: &mut Window| w.areas.menus.menu = None)
                    .on_secondary_press(|w: &mut Window, _, _| w.areas.menus.menu = None),
            )
            .child(list),
    );
    // Beside the menu, level with its row, unless Appearance folds submenus
    // down inside it (`fold.rs`).
    if folding.is_none()
        && let Some(sub) = menu.sub
        && let Some(open) = menu.rows.get(sub)
        && !open.submenu.is_empty()
    {
        layer = layer.child(
            panel(
                w,
                "menu/sub",
                (None, &open.submenu),
                Level::Sub,
                None,
                move |index| format!("menu/sub/{sub}/{index}"),
            )
            .on_hover_change(|w: &mut Window, inside: bool, _: &mut rune::Tx| {
                if inside && let Some(menu) = w.areas.menus.menu.as_mut() {
                    menu.pending.keep();
                }
            })
            .anchored_fit(format!("menu/row/{sub}"), Side::Right, Align::Start, 12.0),
        );
    }
    layer
}

/// Whether submenus fold down inside the menu rather than opening beside it,
/// as Appearance's "Submenus" chose.
fn folds(w: &Window) -> bool {
    !w.prefs.flag("submenus_beside", true)
}

/// The menu as the compact layout draws it: a sheet from the bottom, the rows
/// across the window, and a row's submenu in its place under a Back row.
fn sheet(w: &Window, menu: &Menu) -> El {
    let look = &w.look;
    let open = menu
        .sub
        .and_then(|sub| menu.rows.get(sub).map(|row| (sub, row)))
        .filter(|(_, row)| !row.submenu.is_empty());
    let (key, rows, parent) = match open {
        Some((sub, row)) => ("menu/sub", row.submenu.as_slice(), Some(sub)),
        None => ("menu/list", menu.rows.as_slice(), None),
    };
    let head = menu.head.filter(|_| parent.is_none());
    let list = panel(
        w,
        key,
        (head, rows),
        Level::Sub,
        None,
        move |index| match parent {
            Some(sub) => format!("menu/sub/{sub}/{index}"),
            None => format!("menu/row/{index}"),
        },
    )
    .w_full()
    .radius(0.0)
    .border(0.0, look.line);
    // As tall as its rows, until they'd leave no window over it to press.
    let back = if parent.is_some() { BACK } else { 0.0 };
    let room = (w.card_height(f32::MAX) - back).max(0.0);
    let mut card = col()
        .key("menu/sheet")
        .w_full()
        .pb(w.mobile.layout().inset[2])
        .fill(look.raised);
    if let Some(sub) = parent {
        let title = menu
            .rows
            .get(sub)
            .map_or_else(String::new, |row| row.label.to_string());
        card = card.child(
            row()
                .key("menu/sub-back")
                .role("button")
                .label(icebreak_text::i18n::tr("Back"))
                .focusable(true)
                .w_full()
                .h(BACK)
                .px(16.0)
                .gap(8.0)
                .items_center()
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    if let Some(menu) = w.areas.menus.menu.as_mut() {
                        menu.sub = None;
                    }
                })
                .child(rune::icon(&icons::CHEVRON_LEFT, 32.0).color(look.secondary))
                .child(text(title).font(type_::TITLE).color(look.text).truncate()),
        );
    }
    card = card.child(
        col()
            .key("menu/scroll")
            .w_full()
            .max_h(room)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    );
    motion::layer(
        col()
            .key("menu")
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .justify_end()
            // Dimmed behind the card too, which rises over it.
            .fill(icebreak_rune_kit::look::rgb(0x000000).alpha(0.55))
            .child(
                el().key("menu/backdrop")
                    .w_full()
                    .grow(1.0)
                    .on_press(|w: &mut Window| w.areas.menus.menu = None),
            )
            .child(motion::sheet(card)),
    )
}

/// Which rows a [`panel`] lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    /// The menu's own, and the one whose submenu is open.
    Main(Option<usize>),
    /// A submenu's, or a sheet's page: pointing at them opens nothing.
    Sub,
}

/// `folding` is `Some(slides)` while submenus fold down under their rows, and
/// the head is what's drawn over them, with a line between.
fn panel(
    w: &Window,
    key: &str,
    (head, rows): (Option<Head>, &[Row]),
    level: Level,
    folding: Option<bool>,
    key_of: impl Fn(usize) -> String,
) -> El {
    let look = &w.look;
    let mut list = col().w_full();
    // A list that slides opens by growing the menu, which Rune glides.
    if folding == Some(true) {
        list = list.growth(rune::GrowthSpec::default());
    }
    if let Some(head) = head {
        list = list
            .child(head(w))
            .child(el().w_full().h(1.0).fill(look.line).my(8.0));
    }
    for (index, entry) in rows.iter().enumerate() {
        if entry.separated && index > 0 {
            list = list.child(el().w_full().h(1.0).fill(look.line).my(8.0));
        }
        let open = level == Level::Main(Some(index));
        let mut line = item(w, entry, index, open, folding.is_some(), key_of(index));
        // Folded lists and a sheet's pages open on a press alone.
        if level != Level::Sub && folding.is_none() {
            let row = (!entry.disabled && !entry.submenu.is_empty()).then_some(index);
            line = line.on_hover_change(move |w: &mut Window, inside: bool, tx: &mut rune::Tx| {
                if inside && let Some(menu) = w.areas.menus.menu.as_mut() {
                    menu.pending.point(&mut menu.sub, row, tx);
                }
            });
        }
        list = list.child(line);
        if let Some(slides) = folding
            && !entry.submenu.is_empty()
        {
            list = list.child(fold::list(w, entry, index, open, slides));
        }
    }
    if w.compact() {
        list.key(key).padding(8.0).fill(look.raised)
    } else {
        icebreak_rune_kit::widgets::menu_panel(look, key, width(rows), list)
    }
}

fn item(w: &Window, entry: &Row, index: usize, open: bool, folds: bool, key: String) -> El {
    let look = &w.look;
    let ink = if entry.disabled {
        look.faint
    } else if entry.danger {
        look.danger
    } else {
        look.text
    };
    // Only checked or checkable rows need space for a trailing mark.
    let mark = match entry.check {
        Check::None => None,
        Check::Current => Some(icons::draw(&icons::CHECK, 16.0, look.accent)),
        Check::Box(ticked) => Some(icons::checkbox(look, ticked)),
        Check::Radio(on) => Some(icons::radio(look, on)),
    };
    if entry.act == Act::TypeFps {
        let field = frame_rate::field(w, "menu/fps", |w, _| {
            if let Some(fps) = frame_rate::typed(w) {
                w.areas.menus.menu = None;
                w.dispatch(Action::Voice(Command::StreamFps(fps)));
            }
        });
        return row()
            .key(key)
            .w_full()
            .min_h(w.tap(34.0))
            .px(8.0)
            .gap(8.0)
            .items_center()
            .child(field)
            .children(mark);
    }
    let lead = lead(entry).map(|icon| {
        let plain = !entry.disabled && !entry.danger;
        icons::draw(icon, 20.0, if plain { look.secondary } else { ink })
    });
    let font = if w.compact() {
        type_::MENU
    } else {
        type_::CONTEXT
    };
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(entry.label.as_ref()).font(font).color(ink).truncate());
    if let Some(subtitle) = &entry.subtitle {
        words = words.child(
            text(subtitle.as_str())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let mut line = row()
        .key(key)
        .role("menuitem")
        .label(entry.label.as_ref())
        .focusable(!entry.disabled)
        .w_full()
        .min_h(w.tap(34.0))
        .px(8.0)
        .py(if entry.subtitle.is_some() { 10.0 } else { 4.0 })
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .children(lead)
        .child(words)
        .children(mark);
    if !entry.submenu.is_empty() {
        // A folding list's chevron turns down as it opens.
        line = line.child(motion::chevron(folds && open, 16.0, look.secondary));
    }
    if open {
        line = line.fill(look.active);
    }
    if entry.disabled {
        return line;
    }
    let sub = !entry.submenu.is_empty();
    let mut clicked = entry.clone();
    // What a click on the row itself does instead of opening its submenu.
    if let Some(act) = clicked.click.take() {
        clicked.act = act;
        clicked.submenu.clear();
    }
    let opens = sub && entry.click.is_none();
    line.hover(look.active).on_press(move |w: &mut Window| {
        if opens {
            if let Some(menu) = w.areas.menus.menu.as_mut() {
                // A folding row opens its list, and folds it up again.
                menu.sub = if folds && menu.sub == Some(index) {
                    None
                } else {
                    Some(index)
                };
            }
        } else {
            choose::choose(w, &clicked);
        }
    })
}
