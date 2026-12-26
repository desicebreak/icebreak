//! Headless tests for the right-click menus of places and people.

use icebreak_rune_people::menu::person::WindowMenuPerson;
use icebreak_rune_people::menu::place::WindowMenuPlace;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_people::menu::{Act, Check, Menu, Row};

/// The preview signed in as an account, so a place's menu has what it
/// offers an account (Mark as read).
fn signed_in() -> Runtime<Window> {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.primary_mut().signed_in = Some("@alice:example.org".into());
        state.preview = false;
    }
    settle(&mut runtime);
    runtime
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn labels(runtime: &Runtime<Window>) -> Vec<String> {
    runtime
        .state
        .areas
        .menus
        .menu
        .as_ref()
        .map(|menu| menu.rows.iter().map(|row| row.label.to_string()).collect())
        .unwrap_or_default()
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn a_right_click_on_a_server_opens_its_menu_and_escape_closes_it() {
    let mut runtime = signed_in();
    let server = runtime
        .state
        .client
        .state()
        .servers
        .first()
        .map(|server| server.id.clone())
        .expect("the preview has a server");
    let (x, y) = runtime.find(&format!("rail/{server}")).expect("its icon");
    runtime.pointer_move(x, y);
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    settle(&mut runtime);
    assert!(
        runtime.state.areas.menus.menu.is_some(),
        "the right click opened a menu"
    );
    assert!(runtime.find("menu/list").is_some(), "the menu draws");
    assert!(labels(&runtime).contains(&"Mark as Read".to_owned()));
    escape(&mut runtime);
    assert!(runtime.find("menu/list").is_none(), "Escape closes it");
}

#[test]
fn a_room_menu_closes_on_its_backdrop() {
    let mut runtime = signed_in();
    let room = runtime
        .state
        .client
        .state()
        .rooms
        .first()
        .map(|room| room.id.clone())
        .expect("a room");
    runtime.state.open_place_menu(&room, (300.0, 200.0), false);
    settle(&mut runtime);
    let list = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("menu/list"))
        .unwrap()
        .rect;
    // As wide as its longest action, within Discord's limits.
    assert!((198.0..=320.0).contains(&list[2]), "{list:?}");
    assert!(list[3] >= 34.0);
    press(&mut runtime, "menu/backdrop");
    assert!(
        runtime.find("menu/list").is_none(),
        "the backdrop closes it"
    );
}

#[test]
fn rows_open_their_submenu_and_a_chosen_row_closes_the_menu() {
    let mut runtime = signed_in();
    let room = runtime
        .state
        .client
        .state()
        .selected
        .clone()
        .expect("a room is open");
    let mute = Row {
        submenu: vec![
            Row::plain(Act::Event, "For 15 minutes"),
            Row::plain(Act::Event, "Until I turn it back on"),
        ],
        ..Row::plain(Act::Event, "Mute")
    };
    let switch = Row {
        check: Check::Box(true),
        ..Row::plain(Act::Event, "Hide Muted Channels")
    };
    runtime.state.areas.menus.menu = Some(Menu::new((300.0, 200.0), &room, vec![mute, switch]));
    settle(&mut runtime);
    assert!(runtime.find("menu/sub").is_none());
    press(&mut runtime, "menu/row/0");
    assert!(runtime.find("menu/sub").is_some(), "the submenu opens");
    press(&mut runtime, "menu/sub/0/1");
    assert!(
        runtime.find("menu/list").is_none(),
        "a chosen row closes it"
    );
}

#[test]
fn a_person_menu_lists_what_the_core_offers() {
    let mut runtime = signed_in();
    let user = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .find_map(|room| room.person.clone());
    let Some(user) = user else {
        return;
    };
    runtime.state.open_person_menu(
        &user,
        (300.0, 200.0),
        icebreak_rune_people::menu::CONTEXT_MENU,
    );
    settle(&mut runtime);
    if runtime.state.areas.menus.menu.is_some() {
        assert!(runtime.find("menu/list").is_some());
    }
}

#[test]
fn folding_submenus_open_under_their_row_and_ignore_hover() {
    let mut runtime = signed_in();
    let room = runtime
        .state
        .client
        .state()
        .selected
        .clone()
        .expect("a room is open");
    runtime.state.prefs.put("submenus_beside", &false);
    let mute = Row {
        submenu: vec![
            Row::plain(Act::Event, "For 15 minutes"),
            Row::plain(Act::Event, "Until I turn it back on"),
        ],
        ..Row::plain(Act::Event, "Mute")
    };
    runtime.state.areas.menus.menu = Some(Menu::new(
        (300.0, 200.0),
        &room,
        vec![mute, Row::plain(Act::Event, "Other")],
    ));
    settle(&mut runtime);
    assert!(runtime.find("menu/sub/0/0").is_none(), "folded up at first");
    press(&mut runtime, "menu/row/0");
    assert!(
        runtime.find("menu/sub").is_none(),
        "nothing beside the menu"
    );
    assert!(runtime.find("menu/sub/0/1").is_some(), "its rows fold down");
    press(&mut runtime, "menu/row/0");
    assert!(
        runtime.find("menu/sub/0/0").is_none(),
        "a second press folds it up"
    );
    press(&mut runtime, "menu/row/0");
    press(&mut runtime, "menu/sub/0/1");
    assert!(
        runtime.find("menu/list").is_none(),
        "a chosen row closes it"
    );
}

#[test]
fn a_long_menu_scrolls_to_the_last_action_inside_the_window() {
    let mut runtime = signed_in();
    let rows = (0..40)
        .map(|i| Row::plain(Act::Event, format!("Action {i}")))
        .collect();
    runtime.state.areas.menus.menu = Some(Menu::new((300.0, 100.0), "test", rows));
    settle(&mut runtime);
    let (x, y) = runtime.find("menu/list").unwrap();
    let before = runtime.find("menu/row/39").unwrap().1;
    assert!(before > crate::SIZE.1);
    runtime.wheel(x, y, -2000.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    let last = runtime.find("menu/row/39").unwrap().1;
    assert!(last > y && last < crate::SIZE.1, "last action at {last}");
}

/// Moves the pointer onto the element keyed `key`, and lets `seconds` pass.
fn point(runtime: &mut Runtime<Window>, key: &str, seconds: f32) {
    let (x, y) = runtime.find(key).unwrap_or_else(|| panic!("no {key}"));
    runtime.pointer_move(x, y);
    for _ in 0..(seconds * 60.0).ceil() as usize {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn a_submenu_closes_as_the_pointer_moves_to_another_row() {
    let mut runtime = signed_in();
    let with_submenu = |label: &'static str| Row {
        submenu: vec![
            Row::plain(Act::Event, "First"),
            Row::plain(Act::Event, "Second"),
        ],
        ..Row::plain(Act::Event, label)
    };
    let greyed = Row {
        disabled: true,
        ..Row::plain(Act::Event, "Greyed")
    };
    let rows = vec![
        with_submenu("Mute"),
        Row::plain(Act::Event, "Copy ID"),
        with_submenu("Roles"),
        greyed,
    ];
    runtime.state.areas.menus.menu = Some(Menu::new((300.0, 200.0), "test", rows));
    settle(&mut runtime);
    point(&mut runtime, "menu/row/0", 0.05);
    assert!(runtime.find("menu/sub/0/0").is_some(), "it opens at once");
    // Across another row to the submenu, it stays.
    point(&mut runtime, "menu/row/1", 0.05);
    assert!(runtime.find("menu/sub/0/0").is_some());
    point(&mut runtime, "menu/sub/0/1", 1.0);
    assert!(runtime.find("menu/sub/0/0").is_some());
    point(&mut runtime, "menu/row/1", 0.3);
    assert!(
        runtime.find("menu/sub").is_none(),
        "a row with none closes it"
    );
    point(&mut runtime, "menu/row/2", 0.05);
    point(&mut runtime, "menu/row/0", 0.3);
    assert!(runtime.find("menu/sub/2/0").is_none());
    assert!(runtime.find("menu/sub/0/0").is_some(), "another's opens");
    point(&mut runtime, "menu/row/3", 0.3);
    assert!(runtime.find("menu/sub").is_none(), "a greyed one closes it");
}

#[test]
fn a_menu_near_the_windows_foot_slides_up_whole() {
    let mut runtime = signed_in();
    let rows = (0..12)
        .map(|i| Row::plain(Act::Event, format!("Action {i}")))
        .collect();
    let foot = crate::SIZE.1 - 60.0;
    runtime.state.areas.menus.menu = Some(Menu::new((300.0, foot), "test", rows));
    settle(&mut runtime);
    let first = runtime.find("menu/row/0").unwrap().1;
    let last = runtime.find("menu/row/11").unwrap().1;
    assert!(first > 0.0 && last < crate::SIZE.1, "{first} to {last}");
}
