//! Headless tests for a plugin's column between the rail and the channel
//! list (`ui.set_column`): its folders open with their servers and stay
//! closed in the rail, its own tiles, and what a click tells the plugin.

use std::sync::Arc;

use icebreak_core::{
    chat::ServerFolder,
    plugins::{
        Input,
        prefs::{ColumnEntry, ColumnKind, Pref, SideColumn},
        slots::{Output, Slots},
        ui::PluginName,
    },
};
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

const ID: &str = "com.example.column";
const FOLDER: &str = "discord-folder:7";

fn entry(kind: ColumnKind, id: &str, label: &str) -> ColumnEntry {
    ColumnEntry {
        kind,
        id: id.into(),
        label: label.into(),
        icon: None,
        badge: String::new(),
        unread: false,
        selected: false,
        tooltip: None,
        colour: None,
    }
}

fn column() -> SideColumn {
    SideColumn {
        entries: vec![
            entry(ColumnKind::Folder, FOLDER, ""),
            entry(ColumnKind::Divider, "", ""),
            ColumnEntry {
                badge: "3".into(),
                ..entry(ColumnKind::Item, "notes", "Notes")
            },
        ],
        folder_faces: true,
        keep_open: false,
    }
}

/// The preview, its two servers made Discord's and filed in one folder, and
/// a plugin's column listing the folder.
fn with_column(column: SideColumn) -> Runtime<Window> {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    for (index, server) in state.servers.iter_mut().enumerate() {
        let server = Arc::make_mut(server);
        server.id = format!("discord:{}", index + 1);
        server.folder = Some(ServerFolder {
            id: FOLDER.into(),
            name: Some("Games".into()),
            color: None,
        });
    }
    state.list_changes += 1;
    let mut slots = Slots::new(vec![PluginName {
        id: ID.into(),
        name: "Columnist".into(),
    }]);
    slots.apply(Output::Pref {
        plugin: ID.into(),
        pref: Pref::Column(Some(column)),
    });
    state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    runtime
}

fn told(runtime: &Runtime<Window>) -> Vec<(String, String)> {
    runtime
        .state
        .plugins_ui
        .strip
        .told
        .iter()
        .filter_map(|input| match input {
            Input::Column { plugin, kind, id } if plugin == ID => Some((kind.clone(), id.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_column_lists_the_folders_servers_and_tiles_beside_the_rail() {
    let mut runtime = with_column(column());
    for key in [
        "column",
        &format!("column/{FOLDER}"),
        "column/discord:1",
        "column/discord:2",
        "column/plugin-item:notes",
    ] {
        settled(&mut runtime, key);
    }
    let rail = runtime.find("rail").expect("the rail");
    let column_at = runtime.find("column").expect("the column");
    assert!(column_at.0 > rail.0, "right of the rail");
    assert_eq!(
        runtime.state.plugins_ui.column.items().len(),
        5,
        "the folder, its two servers, the line and the plugin's tile"
    );
    // The folder is the column's: the rail keeps it shut.
    assert!(runtime.find(&format!("rail/{FOLDER}")).is_some());
    assert!(runtime.find("rail/discord:1").is_none());
}

#[test]
fn clicks_tell_the_plugin_and_do_what_the_rails_do() {
    let mut runtime = with_column(column());
    press(&mut runtime, "column/discord:2");
    press(&mut runtime, "column/plugin-item:notes");
    press(&mut runtime, &format!("column/{FOLDER}"));
    assert_eq!(
        told(&runtime),
        [
            ("server".to_owned(), "2".to_owned()),
            ("item".to_owned(), "notes".to_owned()),
            ("folder".to_owned(), FOLDER.to_owned()),
        ]
    );
    assert!(
        matches!(
            &runtime.state.client.state().navigation,
            icebreak_core::application::Navigation::Server(id) if id == "discord:2"
        ),
        "the server opened"
    );
    // Folders the column holds stay shut in the rail, whatever is open.
    assert!(runtime.find("rail/discord:1").is_none());
}

#[test]
fn servers_alone_and_no_folder_faces_stand_as_the_rails_own() {
    let mut runtime = with_column(SideColumn {
        entries: vec![
            entry(ColumnKind::Folder, FOLDER, ""),
            entry(ColumnKind::Server, "1", ""),
        ],
        folder_faces: false,
        keep_open: false,
    });
    settled(&mut runtime, "column/discord:1");
    assert!(
        runtime.find(&format!("column/{FOLDER}")).is_none(),
        "no face"
    );
    assert_eq!(runtime.state.plugins_ui.column.items().len(), 3);
}

#[test]
fn no_column_without_a_plugin_and_it_goes_with_the_plugin() {
    let mut runtime = preview();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("column").is_none());
    let mut runtime = with_column(column());
    assert!(runtime.find("column").is_some());
    runtime.state.client.app.state.plugin_slots = None;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("column").is_none());
}
