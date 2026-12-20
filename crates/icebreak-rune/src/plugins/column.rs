//! A plugin's column between the server rail and the channel list
//! (`ui.set_column`, `Slot::Column`): folders open with their servers, lone
//! servers, lines and the plugin's own tiles, drawn as the rail draws its
//! own, as BetterFolders puts a folder's servers in a bar of their own. A
//! folder listed here stays closed in the rail. A click does what the rail's
//! does, and the plugin hears `column_click`.

use std::collections::BTreeSet;

use icebreak_core::plugins::{
    Input,
    prefs::{ColumnKind, SideColumn},
    ui::PluginName,
};
use rune::{El, ScrollSpec, col};

use super::tabs::send_input;
use crate::{
    rail::{self, Folders, Item, Kind, PLUGIN_ITEM},
    view::rail::{WIDTH, tiles},
    window::Window,
};

/// What the column keeps between frames: the rows it was made into, the
/// folders it takes from the rail, and what both were made from.
#[derive(Default)]
pub(crate) struct Column {
    made_from: Option<(u64, u64)>,
    taken: BTreeSet<String>,
    items: Vec<Item>,
}

impl Column {
    /// The rows the column lists, for the tests.
    #[cfg(test)]
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }
}

/// The column a plugin set, when one shows, with its plugin.
fn column(w: &Window) -> Option<(&PluginName, &SideColumn)> {
    w.client
        .state()
        .plugin_slots
        .as_deref()?
        .column()
        .filter(|(_, column)| column.shows())
}

/// The column's rows: each entry as the rail would draw it, with the rail's
/// own marks (unread, mentions, who is in voice), made from a rail that has
/// the column's folders open.
fn rows(w: &Window, column: &SideColumn, taken: &BTreeSet<String>) -> Vec<Item> {
    let plain = w.areas.rail.plain;
    let full = rail::items(
        w.client.state(),
        plain,
        Folders {
            shut: None,
            open: Some(taken),
        },
    );
    let mut items: Vec<Item> = Vec::new();
    for entry in &column.entries {
        match entry.kind {
            ColumnKind::Folder => {
                let Some(at) = full.iter().position(|item| {
                    item.id == entry.id && matches!(item.kind, Kind::Folder { .. })
                }) else {
                    continue;
                };
                if column.folder_faces {
                    items.push(full[at].clone());
                }
                let nested: Vec<&Item> = full[at + 1..]
                    .iter()
                    .take_while(|item| matches!(item.kind, Kind::Nested { .. }))
                    .collect();
                let last = nested.len().saturating_sub(1);
                for (index, server) in nested.into_iter().enumerate() {
                    let mut server = server.clone();
                    // Without the folder's face over them, the servers stand
                    // as the rail's own, off the folder's strip.
                    server.kind = match server.kind {
                        Kind::Nested { tint, parent, .. } if column.folder_faces => Kind::Nested {
                            tint,
                            parent,
                            last: index == last,
                        },
                        _ => Kind::Server,
                    };
                    items.push(server);
                }
            }
            ColumnKind::Server => {
                // A Discord server as the rail names it, or a Matrix one.
                let id = format!("discord:{}", entry.id);
                if let Some(server) = full.iter().find(|item| {
                    (item.id == id || item.id == entry.id)
                        && matches!(item.kind, Kind::Server | Kind::Nested { .. })
                }) {
                    let mut server = server.clone();
                    server.kind = Kind::Server;
                    items.push(server);
                }
            }
            ColumnKind::Divider => {
                if !items.is_empty() {
                    items.push(Item::new(
                        format!("divider-{}", items.len()),
                        "",
                        Kind::Divider,
                    ));
                }
            }
            ColumnKind::Item => {
                // A count shows as the tile's mentions, other words as an
                // unread dot.
                let count = entry.badge.trim().parse::<u64>().unwrap_or(0);
                items.push(Item {
                    icon: entry
                        .icon
                        .clone()
                        .filter(|icon| icon.starts_with("https://")),
                    selected: entry.selected,
                    unread: entry.unread || (count == 0 && !entry.badge.trim().is_empty()),
                    mentions: count,
                    ..Item::new(
                        format!("{PLUGIN_ITEM}{}", entry.id),
                        entry.label.clone(),
                        Kind::Server,
                    )
                });
            }
        }
    }
    items
}

impl Window {
    /// The folders the column lists, which the rail draws closed.
    pub(crate) fn plugin_taken_folders(&self) -> &BTreeSet<String> {
        &self.plugins_ui.column.taken
    }

    /// Follows what plugins ask of the rail's folders (`ui.open_folder`),
    /// and brings the column up to what the plugin set and the rail is made
    /// from; true when its rows changed.
    pub(crate) fn follow_column(&mut self) -> bool {
        let acts = self
            .client
            .app
            .state
            .plugin_slots
            .as_deref_mut()
            .map(icebreak_core::plugins::slots::Slots::take_folder_acts)
            .unwrap_or_default();
        if !acts.is_empty() {
            let mut open = self.client.state().open_folders.clone();
            for (folder, on) in acts {
                if on {
                    open.insert(folder);
                } else {
                    open.remove(&folder);
                }
            }
            self.keep_folders(open);
        }
        let Some(slots) = self.client.state().plugin_slots.as_deref() else {
            return std::mem::take(&mut self.plugins_ui.column)
                .made_from
                .is_some();
        };
        let none = BTreeSet::new();
        let from = (
            slots.pref_changes(),
            rail::key(self.client.state(), self.areas.rail.plain, &none),
        );
        if self.plugins_ui.column.made_from == Some(from) {
            return false;
        }
        let (taken, items) = match column(self) {
            Some((_, column)) => {
                let taken: BTreeSet<String> = column.folders().map(str::to_owned).collect();
                let items = rows(self, column, &taken);
                (taken, items)
            }
            None => (BTreeSet::new(), Vec::new()),
        };
        let changed = self.plugins_ui.column.items != items;
        self.plugins_ui.column = Column {
            made_from: Some(from),
            taken,
            items,
        };
        changed
    }

    /// The column, as wide as the rail and on the rail's ground, or nothing.
    pub(crate) fn plugin_column_view(&self) -> Option<El> {
        column(self)?;
        let list = col()
            .key("column/list")
            .w_full()
            .gap(8.0)
            .py(12.0)
            .items_center();
        let list = tiles(self, list, &self.plugins_ui.column.items, true);
        Some(
            col()
                .key("column")
                .w(WIDTH)
                .h_full()
                .min_h(0.0)
                .fill(self.look.rail)
                .child(
                    list.scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .grow(1.0)
                    .min_h(0.0),
                ),
        )
    }

    /// Hands the plugin a click on one of its column's tiles.
    pub(crate) fn plugin_column_click(&mut self, item: &Item, in_column: bool) {
        if !in_column {
            return;
        }
        let Some(plugin) = column(self).map(|(plugin, _)| plugin.id.clone()) else {
            return;
        };
        let (kind, id) = match (&item.kind, item.id.strip_prefix(PLUGIN_ITEM)) {
            (_, Some(id)) => ("item", id.to_owned()),
            (Kind::Folder { .. }, _) => ("folder", item.id.clone()),
            // A server as `servers.list` names it.
            _ => (
                "server",
                icebreak_plugin_api::shapes::server(&item.id).to_owned(),
            ),
        };
        send_input(
            self,
            Input::Column {
                plugin,
                kind: kind.to_owned(),
                id,
            },
        );
    }
}
