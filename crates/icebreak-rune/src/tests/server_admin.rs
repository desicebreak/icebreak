//! Headless tests for the sidebar's server extras: the DM filter, the
//! boosts dialog and the rows' empty notes.

use icebreak_app_state::Navigation;
use rune::{Key, KeyEvent, Mods};

use super::{press, preview};

fn open_first_server(runtime: &mut rune::Runtime<crate::window::Window>) {
    let id = runtime
        .state
        .client
        .state()
        .servers
        .first()
        .expect("the preview has a server")
        .id
        .clone();
    runtime.state.client.app.state.navigation = Navigation::Server(id);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

#[test]
fn the_boosts_dialog_opens_and_closes() {
    let mut runtime = preview();
    open_first_server(&mut runtime);
    assert!(runtime.find("boosts/dialog").is_none());
    runtime.state.areas.server_admin.boosts_open = true;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("boosts/dialog").is_some());
    press(&mut runtime, "boosts/close");
    assert!(runtime.find("boosts/dialog").is_none());

    runtime.state.areas.server_admin.boosts_open = true;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("boosts/dialog").is_none());
}

#[test]
fn the_dm_filter_narrows_the_rows_and_says_when_none_match() {
    let mut runtime = preview();
    runtime.state.prefs.put("dm_search_switcher", &false);
    runtime.state.client.app.state.navigation = Navigation::DirectMessages;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("sidebar/filter").is_some());
    press(&mut runtime, "sidebar/filter");
    for ch in "no such conversation".chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime
            .state
            .lists
            .rows
            .iter()
            .any(|row| matches!(row, icebreak_rune_kit::lists::Row::Empty(_)))
    );
}

#[test]
fn the_dm_search_opens_the_quick_switcher_by_default() {
    let mut runtime = preview();
    runtime.state.client.app.state.navigation = Navigation::DirectMessages;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("sidebar/switcher").is_some());
    assert!(runtime.find("sidebar/filter").is_none());
    assert!(runtime.state.client.state().switcher.is_none());
    press(&mut runtime, "sidebar/switcher");
    assert!(
        runtime.state.client.state().switcher.is_some(),
        "the quick switcher opens"
    );
}

#[test]
fn dm_activity_and_hover_close_work_without_channel_peeking() {
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().user = Some("1".into());
    state.navigation = Navigation::DirectMessages;
    let room = state
        .rooms
        .iter_mut()
        .find(|room| room.direct && !room.request)
        .expect("a DM");
    let room = std::sync::Arc::make_mut(room);
    room.network = icebreak_model::network::Network::Discord;
    room.person = Some("2".into());
    room.activity = Some("Playing\na game".into());
    room.presence = Some(icebreak_model::chat::Presence::Online);
    let id = room.id.clone();
    state.list_changes += 1;
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1. / 60.);
    }
    let (x, y) = rt.find("row/status").expect("activity below the DM name");
    let words = |rt: &rune::Runtime<crate::window::Window>, wanted: &str| {
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(wanted))
    };
    assert!(words(&rt, "Playing a game"));
    let rooms = &mut rt.state.client.app.state.rooms;
    let room = rooms.iter_mut().find(|room| room.id == id).unwrap();
    std::sync::Arc::make_mut(room).activity = Some("<:pog:5> back soon".into());
    rt.state.client.app.state.list_changes += 1;
    rt.invalidate();
    rt.frame(1. / 60.);
    assert!(words(&rt, "back soon"), "a custom emoji is no markup");
    assert!(rt.find("row/close").is_none());
    rt.pointer_move(x, y);
    rt.frame(1. / 60.);
    assert_eq!(rt.state.areas.server_admin.peek.row.as_ref(), Some(&id));
    assert!(rt.find("row/close").is_some());
    assert!(rt.state.areas.server_admin.peek.wanted.is_none());
    rt.pointer_move(1., 1.);
    rt.frame(1. / 60.);
    assert!(rt.find("row/close").is_none());
}
