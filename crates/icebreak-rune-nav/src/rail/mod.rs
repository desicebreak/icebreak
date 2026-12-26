//! The rail down the left: the DM home, the unread DMs, Favorites, then the
//! servers and folders, with initials for missing icons
//! (docs/client/navigation.md). A server's pill is tall while it's open and
//! a dot while it's unread; its mentions show in a red count and a speaker
//! on its corner says people are in its voice channels (green in a call
//! this account is in). A folder opens to show its servers, and a server or
//! folder is dragged to another place (`drag.rs`).

#[cfg(feature = "plugins")]
use crate::plugins::column::WindowPluginsColumn;
use icebreak_rune_kit::rail_folders::WindowAreaRail;
use icebreak_rune_kit::theme_art::WindowThemeArt;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
mod drag;
mod tile;

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction, PlaceAction};
use icebreak_themes::themes::package::art::ArtSurface;
use rune::{El, ScrollSpec, col, el};

use icebreak_rune_kit::widgets::line;
use icebreak_rune_kit::{
    rail::{Item, Kind},
    window::Window,
};
use icebreak_rune_plugins_ui::look::Part;

pub use icebreak_rune_kit::rail::WIDTH;
const ICON: f32 = 40.0;

pub fn view(w: &Window) -> El {
    let look = &w.look;
    if w.plugin_hides(Part::Rail) {
        return el().key("rail").w(0.0).h_full();
    }
    let model = &w.areas.rail.model;
    // Under a title bar Home starts at once; with none it keeps off the
    // window's edge, level with the header beside it.
    let bare = w.areas.titlebar.height.get() == 0.0;
    let list = col()
        .key("rail/list")
        .w_full()
        .pt(if bare { 8.0 } else { 0.0 })
        .gap(8.0)
        .pb(8.0)
        .items_center()
        .child(tile::home(w, &model.home))
        .children(w.touch().then(|| tile::inbox(w)));
    // The model's line sits under the unread DMs; with none, Home has it.
    let dms = model
        .items
        .first()
        .is_some_and(|item| item.kind != Kind::Divider);
    let list = if dms {
        list
    } else {
        list.child(el().w(32.0).child(line(look)))
    };
    let mut list = tiles(w, list, &model.items, false);
    // The buttons plugins add, at the foot.
    for button in w.plugin_rail_buttons(ICON) {
        list = list.child(button);
    }
    col()
        .key("rail")
        .w(WIDTH)
        .h_full()
        .min_h(0.0)
        .fill(look.rail)
        .children(w.art_under(ArtSurface::Rail))
        .child(
            list.scroll(ScrollSpec {
                stick_bottom: false,
            })
            .grow(1.0)
            .min_h(0.0),
        )
}

/// Adds `items` to `list` as tiles: the lines between them and an open
/// folder's servers on its tinted strip. A plugin's column draws the same,
/// its tiles telling the plugin of a click (`column`).
pub fn tiles(w: &Window, mut list: El, items: &[Item], column: bool) -> El {
    let look = &w.look;
    let mut items = items.iter().peekable();
    let mut first = true;
    while let Some(item) = items.next() {
        match &item.kind {
            Kind::Divider => {
                // Nothing above it to divide from: no line.
                if !first {
                    list = list.child(el().w(32.0).child(line(look)));
                }
            }
            Kind::Folder {
                open: true, tint, ..
            } => {
                let mut group = col()
                    .w(ICON + 8.0)
                    .items_center()
                    .gap(8.0)
                    .py(4.0)
                    .radius(16.0)
                    .fill(tile::tinted(*tint, 0.22))
                    .child(tile::item(w, item, column));
                while let Some(nested) =
                    items.next_if(|next| matches!(next.kind, Kind::Nested { .. }))
                {
                    group = group.child(tile::item(w, nested, column));
                }
                list = list.child(group);
            }
            _ => list = list.child(tile::item(w, item, column)),
        }
        first = false;
    }
    list
}

/// A plugin's column between the rail and the channel list, or nothing.
pub fn column(w: &Window) -> El {
    w.plugin_column_view().unwrap_or_else(el)
}

#[derive(Clone, Copy)]
pub(super) enum KindTag {
    Dm,
    Divider,
    Favorites,
    Server,
    Folder,
    Nested,
    Add,
    Discover,
}

impl KindTag {
    pub(super) fn of(kind: &Kind) -> Self {
        match kind {
            Kind::Dm => Self::Dm,
            Kind::Divider => Self::Divider,
            Kind::Favorites => Self::Favorites,
            Kind::Server => Self::Server,
            Kind::Folder { .. } => Self::Folder,
            Kind::Nested { .. } => Self::Nested,
            Kind::Add => Self::Add,
            Kind::Discover => Self::Discover,
        }
    }
}

/// What pressing a tile does.
fn press(w: &mut Window, id: &str, kind: KindTag) {
    // A plugin's own tile goes nowhere but to the plugin.
    if id.starts_with(icebreak_rune_kit::rail::PLUGIN_ITEM) {
        return;
    }
    match kind {
        KindTag::Dm => w.dispatch(Action::Open(id.to_owned())),
        KindTag::Favorites => w.dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Favorites,
        ))),
        KindTag::Server | KindTag::Nested => {
            w.dispatch(Action::Overlay(OverlayAction::Navigate(
                Navigation::Server(id.to_owned()),
            )));
        }
        KindTag::Folder => w.toggle_folder(id),
        KindTag::Add => w.dispatch(Action::Place(PlaceAction::OpenJoinServer)),
        KindTag::Discover => w.dispatch(Action::Overlay(OverlayAction::OpenDiscover)),
        KindTag::Divider => {}
    }
}

/// The DM home: Discovery stands in the direct messages without being Home,
/// so Home leaves it for the friends list.
fn press_home(w: &mut Window) {
    let state = w.client.state();
    let discover = state.navigation == Navigation::DirectMessages
        && state.dm_screen == Some(DmScreen::Discover);
    w.dispatch(if discover {
        Action::Overlay(OverlayAction::OpenDmScreen(DmScreen::Friends))
    } else {
        Action::Overlay(OverlayAction::Navigate(Navigation::DirectMessages))
    });
}
