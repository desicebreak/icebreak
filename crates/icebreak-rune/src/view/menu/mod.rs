//! Right-click menus: a list of rows at the pointer, each with its label, a
//! tick or checkbox, a subtitle, a line above it, and a submenu beside it.
//! `place.rs` builds a server's, channel's, category's, folder's or DM's
//! menu from the core's choices, `person.rs` someone's, `notify.rs` the
//! mute times and notification levels both offer, `labels.rs` the words,
//! and `choose.rs` carries out the row chosen (docs/client/menus.md).

mod activity;
mod choose;
mod fold;
mod labels;
mod notify;
mod person;
mod place;

use std::borrow::Cow;

use icebreak_core::{
    application::MenuChoice,
    chat::{Muting, NotificationChange},
};
use rune::{Align, El, ScrollSpec, Side, col, el, row, text};

pub(crate) use person::CONTEXT_MENU;

use crate::{look::type_, window::Window};

/// How wide a menu is.
const WIDTH: f32 = 255.0;

/// What a row does when chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// A choice of a place's menu.
    Place(MenuChoice),
    /// A choice of someone's menu.
    Person(MenuChoice),
    /// A change to the place's notifications.
    Notify(NotificationChange),
    /// A change to the notifications of the server in the row's `key`.
    NotifyServer(NotificationChange),
    /// A DM muted for a time, its own or the person's.
    MuteDm(Muting),
    /// Every channel of a community server shown, or only those followed.
    ShowAll,
    /// A role (the row's `key`) given or taken.
    Role,
    /// Invite to the server in the row's `key`.
    InviteTo,
    /// Run the app command in the row's `key`.
    App,
    /// Open the server in the row's `key`.
    GoServer,
    ViewServerIcon,
    /// A profile activity's View All Activity and Manage Privacy.
    AllActivity,
    ActivityPrivacy,
    /// Close every open folder on the rail, as Discord's folder menu does.
    CloseFolders,
    /// One of a server's scheduled events, which only shows.
    Event,
    /// A row a plugin adds; the row's `key` names it and what the menu is about.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "a build without plugins adds no row")
    )]
    Plugin,
}

/// A row's tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    None,
    /// The level in force, among a list of them.
    Current,
    /// A switch, on or off.
    Box(bool),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub act: Act,
    pub label: Cow<'static, str>,
    pub danger: bool,
    /// A line above it.
    pub separated: bool,
    /// Shown greyed, not to be chosen.
    pub disabled: bool,
    pub subtitle: Option<String>,
    pub check: Check,
    /// What the row is about, for the acts that need it.
    pub key: String,
    /// The submenu it opens beside it; empty for none.
    pub submenu: Vec<Row>,
    /// What a click on the row itself does instead of opening its submenu,
    /// as a mute row mutes until it's turned back on.
    pub click: Option<Act>,
    /// One of the kit's icons drawn before the label, as a plugin's row asks.
    pub icon: Option<&'static rune::Icon>,
}

impl Row {
    pub fn plain(act: Act, label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            act,
            label: label.into(),
            danger: false,
            separated: false,
            disabled: false,
            subtitle: None,
            check: Check::None,
            key: String::new(),
            submenu: Vec::new(),
            click: None,
            icon: None,
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }
}

/// An open menu.
#[derive(Clone, Debug)]
pub struct Menu {
    /// Where the pointer was, in window points.
    pub at: (f32, f32),
    pub rows: Vec<Row>,
    /// The place or person it's about.
    pub place: String,
    /// Where Discord's client says the choice came from.
    pub location: &'static str,
    /// The row whose submenu is open.
    pub sub: Option<usize>,
}

impl Menu {
    pub fn new(at: (f32, f32), place: &str, rows: Vec<Row>) -> Self {
        Self {
            at,
            rows,
            place: place.to_owned(),
            location: CONTEXT_MENU,
            sub: None,
        }
    }
}

/// The menu over the window: a backdrop that closes it, the rows at the
/// pointer, and the open submenu beside its row.
pub fn view(w: &Window, menu: &Menu) -> El {
    if w.compact() {
        return sheet(w, menu);
    }
    let (x, y) = menu.at;
    let folding = folds(w).then(|| w.prefs.flag("submenus_slide", true));
    let mut layer = el()
        .key("menu")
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
        .child(
            panel(w, "menu/list", &menu.rows, menu.sub, folding, |index| {
                format!("menu/row/{index}")
            })
            .anchored_rect_fit([x, y, 1.0, 1.0], Side::Bottom, Align::Start, 0.0),
        );
    // Beside the menu, level with its row, unless Appearance folds submenus
    // down inside it (`fold.rs`).
    if folding.is_none()
        && let Some(sub) = menu.sub
        && let Some(open) = menu.rows.get(sub)
        && !open.submenu.is_empty()
    {
        layer = layer.child(
            panel(w, "menu/sub", &open.submenu, None, None, move |index| {
                format!("menu/sub/{sub}/{index}")
            })
            .anchored_fit(format!("menu/row/{sub}"), Side::Right, Align::Start, 4.0),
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
    let list = panel(w, key, rows, None, None, move |index| match parent {
        Some(sub) => format!("menu/sub/{sub}/{index}"),
        None => format!("menu/row/{index}"),
    })
    .w_full()
    .radius(0.0)
    .border(0.0, look.line);
    let rows_high = rows.len() as f32 * 46.0 + 12.0;
    let room = w.card_height(rows_high);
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
                .label(icebreak_core::i18n::tr("Back"))
                .focusable(true)
                .w_full()
                .h(48.0)
                .px(16.0)
                .gap(8.0)
                .items_center()
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    if let Some(menu) = w.areas.menus.menu.as_mut() {
                        menu.sub = None;
                    }
                })
                .child(text("‹").font(type_::HERO).color(look.secondary))
                .child(text(title).font(type_::TITLE).color(look.text).truncate()),
        );
    }
    card = card.child(
        col()
            .w_full()
            .h(room)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    );
    col()
        .key("menu")
        .w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .justify_end()
        .child(
            el().key("menu/backdrop")
                .w_full()
                .grow(1.0)
                .fill(crate::look::rgb(0x000000).alpha(0.55))
                .on_press(|w: &mut Window| w.areas.menus.menu = None),
        )
        .child(card)
}

/// `folding` is `Some(slides)` while submenus fold down under their rows.
fn panel(
    w: &Window,
    key: &str,
    rows: &[Row],
    open: Option<usize>,
    folding: Option<bool>,
    key_of: impl Fn(usize) -> String,
) -> El {
    let look = &w.look;
    let mut list = col()
        .key(key)
        .w(WIDTH)
        .padding(6.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line);
    // A list that slides opens by growing the menu, which Rune glides.
    if folding == Some(true) {
        list = list.growth(rune::GrowthSpec::default());
    }
    for (index, entry) in rows.iter().enumerate() {
        if entry.separated && index > 0 {
            list = list.child(el().w_full().h(1.0).fill(look.line).my(4.0));
        }
        list = list.child(item(
            w,
            entry,
            index,
            open == Some(index),
            folding.is_some(),
            key_of(index),
        ));
        if let Some(slides) = folding
            && !entry.submenu.is_empty()
        {
            list = list.child(fold::list(w, entry, index, open == Some(index), slides));
        }
    }
    list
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
    let mark = match entry.check {
        Check::None => "",
        Check::Current => "✓",
        Check::Box(true) => "☑",
        Check::Box(false) => "☐",
    };
    let lead = entry.icon.map(|icon| rune::icon(icon, 16.0).color(ink));
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(entry.label.as_ref())
            .font(type_::ROW)
            .color(ink)
            .truncate(),
    );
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
        .min_h(w.tap(32.0))
        .px(8.0)
        .py(4.0)
        .gap(8.0)
        .items_center()
        .radius(5.0)
        .child(text(mark).font(type_::ROW).color(look.accent).w(14.0))
        .children(lead)
        .child(words);
    if !entry.submenu.is_empty() {
        // A folding list's chevron turns down as it opens.
        let chevron = if folds && open { "▾" } else { "›" };
        line = line.child(text(chevron).font(type_::TITLE).color(look.secondary));
    }
    if open {
        line = line.fill(look.hover);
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
    line = line.hover(look.hover).on_press(move |w: &mut Window| {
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
    });
    let compact = w.compact();
    line.on_hover(move |w: &mut Window| {
        if let Some(menu) = w.areas.menus.menu.as_mut() {
            // Moving over a row of the open submenu has no `sub` of its own.
            // A sheet opens a submenu only on a press, not under a hovering pointer.
            if sub && !folds && menu.sub != Some(index) && !compact {
                menu.sub = Some(index);
            }
        }
    })
}
