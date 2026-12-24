//! Headless tests for the rail: folders opening and closing, the unread DMs,
//! and a server dragged onto another.

use icebreak_rune_kit::rail_folders::WindowAreaRail;
use std::sync::Arc;

use icebreak_model::chat::ServerFolder;
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

const FOLDER: &str = "discord-folder:7";

/// The preview, its two servers made Discord's and filed in one folder.
fn with_folder() -> Runtime<Window> {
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
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

#[test]
fn a_folder_is_a_tile_that_opens_to_its_servers_and_closes() {
    let mut runtime = with_folder();
    assert!(
        runtime.find(&format!("rail/{FOLDER}")).is_some(),
        "the folder shows"
    );
    assert!(
        runtime.find("rail/discord:1").is_none(),
        "its servers wait inside"
    );
    press(&mut runtime, &format!("rail/{FOLDER}"));
    assert!(runtime.state.client.state().open_folders.contains(FOLDER));
    assert!(
        runtime.find("rail/discord:1").is_some(),
        "opened, it shows them"
    );
    assert!(runtime.find("rail/discord:2").is_some());
    let kept: Option<std::collections::BTreeSet<String>> =
        runtime.state.prefs.value("open_folders");
    assert_eq!(
        kept.map(|kept| kept.len()),
        Some(1),
        "which stays for the next start"
    );
    press(&mut runtime, &format!("rail/{FOLDER}"));
    assert!(
        runtime.find("rail/discord:1").is_none(),
        "pressed again, it closes"
    );
    assert!(runtime.state.client.state().open_folders.is_empty());
}

#[test]
fn a_server_loads_as_the_pointer_rests_on_it_and_a_press_goes_at_once() {
    use icebreak_app_state::{Ahead, Navigation};
    let mut runtime = with_folder();
    press(&mut runtime, &format!("rail/{FOLDER}"));
    let ahead = |runtime: &Runtime<Window>| {
        let peek = &runtime.state.areas.server_admin.peek;
        peek.ahead.as_ref().map(|(place, _)| place.clone())
    };
    settled(&mut runtime, "rail/discord:1");
    let (x, y) = runtime.find("rail/discord:1").unwrap();
    runtime.pointer_move(x, y);
    runtime.frame(1.0 / 60.0);
    let server = Ahead::Place(Navigation::Server("discord:1".into()));
    assert_eq!(
        ahead(&runtime),
        Some(server),
        "it waits for the pointer to rest"
    );
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(ahead(&runtime), None, "it was asked for");

    runtime.pointer_move(x + 400.0, y);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    assert_eq!(ahead(&runtime), None, "the press doesn't wait");
}

#[test]
fn close_all_folders_closes_the_open_ones() {
    let mut runtime = with_folder();
    press(&mut runtime, &format!("rail/{FOLDER}"));
    runtime.state.keep_folders(Default::default());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("rail/discord:1").is_none());
}

#[test]
fn a_dm_with_unread_messages_shows_on_the_rail() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let room = state
        .rooms
        .iter_mut()
        .find(|room| room.direct && !room.request)
        .expect("a DM");
    let room = Arc::make_mut(room);
    room.unread = 3;
    let id = room.id.clone();
    state.reading = false;
    state.list_changes += 1;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.find(&format!("rail/dm/{id}")).is_some(),
        "its tile shows"
    );
    press(&mut runtime, &format!("rail/dm/{id}"));
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(id.as_str())
    );
}

#[test]
fn a_server_dragged_over_another_marks_where_it_would_land() {
    let mut runtime = with_folder();
    // Out of the folder, as two servers of the rail's top level.
    let state = &mut runtime.state.client.app.state;
    for server in state.servers.iter_mut() {
        Arc::make_mut(server).folder = None;
    }
    state.list_changes += 1;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let (fx, fy) = settled(&mut runtime, "rail/discord:1");
    let (tx, ty) = settled(&mut runtime, "rail/discord:2");
    runtime.pointer_move(fx, fy);
    runtime.pointer_down(fx, fy);
    let top = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("rail/discord:2"))
        .unwrap()
        .rect[1];
    runtime.pointer_move(tx, ty);
    runtime.pointer_move(tx, top + 3.0);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.areas.rail.over,
        Some(("discord:2".to_owned(), Some(true))),
        "over its top edge, before it"
    );
    runtime.pointer_up(tx, top + 3.0);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.state.areas.rail.over.is_none(),
        "dropped, nothing is marked"
    );
}

/// The opacity the pill `key` is drawn at now.
fn shown(runtime: &Runtime<Window>, key: &str) -> f32 {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element {key}"))
        .opacity
}

#[test]
fn a_tiles_pill_is_half_tall_under_the_pointer_and_a_dot_while_unread() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let room = state
        .rooms
        .iter_mut()
        .find(|room| room.direct && !room.request)
        .expect("a DM");
    let room = Arc::make_mut(room);
    room.unread = 3;
    let id = room.id.clone();
    state.reading = false;
    state.list_changes += 1;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let tile = format!("rail/dm/{id}");
    let (dot, pointed) = (format!("{tile}/pill-dot"), format!("{tile}/pill-pointed"));
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(shown(&runtime, &dot) > 0.99, "an unread tile has its dot");
    assert!(shown(&runtime, &pointed) < 0.01, "and no half pill yet");
    let (x, y) = settled(&mut runtime, &tile);
    runtime.pointer_move(x, y);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(shown(&runtime, &pointed) > 0.99, "the pointer grows it");
    assert!(shown(&runtime, &dot) < 0.01, "in place of the dot");
}
