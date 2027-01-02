//! A Discord server's top of the sidebar, the menu its name opens, and the
//! dialogs that menu leads to.

use std::sync::Arc;

use icebreak_model::chat::{ChatServer, ServerEvent};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{arrange::add_server, press, preview};
use crate::window::Window;

const ID: &str = "discord:10";

/// The server this account owns, changed by `change`.
fn open(change: impl FnOnce(&mut ChatServer)) -> Runtime<Window> {
    let mut rt = preview();
    add_server(&mut rt);
    let state = &mut rt.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().online = true;
    let servers = &mut state.servers;
    change(Arc::make_mut(
        servers.iter_mut().find(|server| server.id == ID).unwrap(),
    ));
    state.list_changes += 1;
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<Window>) {
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1. / 60.);
    }
}

fn says(rt: &Runtime<Window>, words: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| !e.exiting && e.text.as_deref() == Some(words))
}

fn row(rt: &Runtime<Window>, label: &str) -> usize {
    let menu = rt.state.areas.menus.menu.as_ref().expect("the menu");
    let found = menu.rows.iter().position(|row| row.label == label);
    found.unwrap_or_else(|| panic!("no {label}"))
}

fn choose(rt: &mut Runtime<Window>, label: &str) {
    press(rt, "server/menu-toggle");
    let at = row(rt, label);
    press(rt, &format!("menu/row/{at}"));
    settle(rt);
}

#[test]
fn a_servers_menu_has_discords_groups_each_row_with_its_icon() {
    let mut rt = open(|_| {});
    press(&mut rt, "server/menu-toggle");
    let menu = rt.state.areas.menus.menu.as_ref().expect("the menu");
    assert!(menu.rows.iter().all(|row| row.icon.is_some()));
    let starts: Vec<&str> = menu
        .rows
        .iter()
        .filter(|row| row.separated)
        .map(|row| row.label.as_ref())
        .collect();
    // Its owner has nobody to report and can't leave it.
    assert_eq!(
        starts,
        [
            "Invite to Server",
            "Notification Settings",
            "Edit Per-server Profile",
            "Copy Server Info"
        ]
    );
    assert!(row(&rt, "Create Event") < row(&rt, "App Directory"));
    let copy = &menu.rows[row(&rt, "Copy Server Info")];
    assert_eq!(copy.submenu[0].label, "Copy Server Name");
}

#[test]
fn server_boost_in_the_menu_and_the_boost_goal_show_its_boosts() {
    let mut rt = open(|server| server.boosts = Some(1));
    choose(&mut rt, "Server Boost");
    assert!(rt.find("boosts/dialog").is_some());
    press(&mut rt, "boosts/close");
    settle(&mut rt);
    press(&mut rt, "sidebar/boost-goal");
    settle(&mut rt);
    assert!(rt.find("boosts/dialog").is_some());
    press(&mut rt, "boosts/close");
    rt.state.prefs.put("boost_goal", &false);
    settle(&mut rt);
    assert!(rt.find("sidebar/boost-goal").is_none());
}

#[test]
fn the_browse_row_is_channels_and_roles_with_onboarding() {
    let mut rt = open(|server| server.community = true);
    assert!(says(&rt, "Browse Channels"));
    let servers = &mut rt.state.client.app.state.servers;
    let server = servers.iter_mut().find(|server| server.id == ID).unwrap();
    Arc::make_mut(server).onboarding = true;
    settle(&mut rt);
    assert!(says(&rt, "Channels & Roles"));
}

#[test]
fn create_event_takes_a_day_and_a_time_and_escape_closes_it() {
    let mut rt = open(|server| {
        server.events = vec![ServerEvent {
            id: "77".into(),
            name: "Alien meetup".into(),
            start: 1_900_000_000,
            location: Some("The park".into()),
            ..Default::default()
        }];
    });
    press(&mut rt, "sidebar/events");
    settle(&mut rt);
    assert!(rt.find("sidebar/event/77").is_some());
    press(&mut rt, "sidebar/new-event");
    settle(&mut rt);
    // With no voice channel in the server, it's somewhere else.
    assert!(rt.find("new-event/place").is_some());
    assert!(rt.find("new-event/channel").is_none());
    press(&mut rt, "new-event/create");
    let dialog = |rt: &Runtime<Window>| rt.state.client.state().new_event.clone();
    assert!(dialog(&rt).unwrap().error.is_some(), "it has no name");

    let event = rt.state.areas.servers.event.as_mut().unwrap();
    event.starts[0] = rune::TextEdit::new("tomorrow");
    settle(&mut rt);
    assert!(says(
        &rt,
        "Write the start as a date like 2027-01-31 and a time like 20:00."
    ));
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut rt);
    if dialog(&rt).is_some() {
        // The first Escape left the field.
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
    }
    assert!(dialog(&rt).is_none());
    assert!(rt.state.areas.servers.event.is_none());
}

#[test]
fn the_servers_owner_wears_a_crown() {
    let mut rt = open(|_| {});
    let state = &mut rt.state.client.app.state;
    let members = state.members.as_ref().and_then(|list| list.as_ref().ok());
    let mut someone = members
        .and_then(|list| list.first())
        .cloned()
        .expect("the preview has members");
    someone.group = Some("Online \u{2014} 2".into());
    let mut owner = someone.clone();
    owner.id = "1".into();
    someone.id = "2".into();
    state.members = Some(Ok(Arc::new(vec![owner, someone])));
    state.member_rows = None;
    state.selected = Some("discord:10:11".into());
    rt.state.roster.open = Some(true);
    settle(&mut rt);
    let elements = rt.elements();
    let crowns = elements.iter();
    let crowns = crowns.filter(|e| e.key.as_deref() == Some("member/owner"));
    assert_eq!(crowns.count(), 1);
}

/// What the list shows, by key: a heading's words or a channel's id.
fn suggested(rt: &Runtime<Window>) -> Vec<String> {
    use icebreak_rune_kit::lists::Row;
    let rows = rt.state.lists.rows.iter();
    rows.filter_map(|row| match row {
        Row::Suggested(room) => Some(room.id.clone()),
        _ => None,
    })
    .collect()
}

#[test]
fn suggested_lists_well_used_unread_channels_further_down_until_dismissed() {
    let mut rt = open(|_| {});
    let state = &mut rt.state.client.app.state;
    let model = state
        .rooms
        .iter()
        .find(|room| room.id == "discord:10:21")
        .cloned()
        .unwrap();
    let mut ids = Vec::new();
    for n in 100..120 {
        let mut room = icebreak_model::chat::ChatRoom::clone(&model);
        room.id = format!("discord:10:{n}");
        room.name = format!("room-{n}");
        room.unread = u64::from(n != 118);
        room.muted = n == 117;
        ids.push(room.id.clone());
        state.channel_scores.insert(n.to_string(), n as f32);
        state.rooms.push(Arc::new(room));
    }
    let server = state.servers.iter_mut().find(|s| s.id == ID).unwrap();
    Arc::make_mut(server).channels.extend(ids);
    state.list_changes += 1;
    settle(&mut rt);
    // 118 is read and 117 muted.
    assert_eq!(suggested(&rt), ["discord:10:119", "discord:10:116"]);
    assert!(says(&rt, "Suggested"));

    press(&mut rt, "suggested/dismiss");
    settle(&mut rt);
    assert_eq!(suggested(&rt), ["discord:10:116", "discord:10:115"]);
    let kept: Option<Vec<String>> = rt.state.prefs.value("suggested_dismissed");
    assert_eq!(kept, Some(vec!["discord:10:119".to_owned()]));

    // Near the top nothing is suggested.
    rt.state.client.app.state.channel_scores = [("100".to_owned(), 1.0)].into();
    rt.state.client.app.state.list_changes += 1;
    settle(&mut rt);
    assert!(suggested(&rt).is_empty());
}
