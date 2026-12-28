//! The compact layout's pages over the conversation: a dialog that is a
//! page, and a panel that fills the window.

use icebreak_app_state::{Action, Navigation, NewDm, OverlayAction};
use icebreak_model::chat::Contact;

use super::{
    mobile_nav::{back, phone},
    press, preview,
};
use icebreak_rune_kit::window_mobile::Pane;

fn rect(runtime: &rune::Runtime<crate::window::Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

pub(super) fn open_new_dm(runtime: &mut rune::Runtime<crate::window::Window>) {
    {
        let state = &mut runtime.state.client.app.state;
        state.new_dm = Some(NewDm {
            query: String::new(),
            discord: vec![Contact {
                id: "u-99".into(),
                name: "Ada".into(),
                avatar: None,
                detail: "Discord friend".into(),
                discord: true,
            }],
            matrix: vec![],
            starting: false,
            error: None,
        });
    }
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn a_dialog_is_a_page_on_a_phone_and_back_closes_it() {
    let mut runtime = phone();
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "dm/new");
    open_new_dm(&mut runtime);
    super::at_rest(&mut runtime);
    let [x, y, w, h] = rect(&runtime, "new-dm/modal");
    assert!(x.abs() < 1.0 && y.abs() < 1.0, "from the corner");
    assert!(
        (w - 390.0).abs() < 1.0 && (h - 844.0).abs() < 1.0,
        "{w}x{h}"
    );
    assert!(runtime.find("new-dm/contact/u-99").is_some());
    back(&mut runtime);
    assert!(runtime.state.client.state().new_dm.is_none());
    assert_eq!(
        runtime.state.mobile.pane,
        Pane::Home,
        "Home is still under it"
    );
}

#[test]
fn a_dialog_stays_a_card_on_the_desktop() {
    let mut runtime = preview();
    open_new_dm(&mut runtime);
    super::at_rest(&mut runtime);
    let [_, _, w, h] = rect(&runtime, "new-dm/modal");
    assert_eq!((w, h), (420.0, 440.0));
}

#[test]
fn the_members_list_is_a_page_and_back_closes_it_before_the_conversation() {
    let mut runtime = phone();
    press(&mut runtime, "row");
    press(&mut runtime, "mobile/more");
    press(&mut runtime, "members/toggle");
    assert_eq!(runtime.state.roster.open, Some(true));
    assert!(runtime.find("members").is_some(), "the list shows");
    assert!(
        runtime.find("composer").is_none(),
        "in place of the conversation"
    );
    assert!(runtime.find("mobile/sheet").is_none());
    let [x, _, w, _] = rect(&runtime, "members");
    assert!(
        x.abs() < 1.0 && (w - 390.0).abs() < 1.0,
        "across the window"
    );
    back(&mut runtime);
    assert!(runtime.find("members").is_none());
    assert!(runtime.find("composer").is_some());
    back(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
}

#[test]
fn a_panel_page_has_a_back_button() {
    let mut runtime = phone();
    press(&mut runtime, "row");
    press(&mut runtime, "mobile/more");
    press(&mut runtime, "members/toggle");
    assert!(runtime.find("mobile/back").is_some(), "the header has Back");
    assert!(
        runtime.find("mobile/panel-bar").is_none(),
        "and no bar over it"
    );
    press(&mut runtime, "mobile/back");
    assert!(runtime.find("members").is_none());
    assert!(runtime.find("composer").is_some(), "on the conversation");
}

#[test]
fn a_card_is_no_wider_than_a_phone() {
    let runtime = phone();
    assert_eq!(runtime.state.card_width(900.0), 366.0);
    assert_eq!(runtime.state.card_width(200.0), 200.0);
    assert!(runtime.state.card_height(900.0) < 844.0);
    let wide = preview();
    assert_eq!(wide.state.card_width(900.0), 900.0);
}

#[test]
fn a_menu_is_a_sheet_from_the_bottom_with_submenus_as_pages() {
    use icebreak_rune_people::menu::{Act, Menu, Row};
    let mut runtime = phone();
    let mute = Row {
        submenu: vec![
            Row::plain(Act::Event, "For 15 minutes"),
            Row::plain(Act::Event, "Until I turn it back on"),
        ],
        ..Row::plain(Act::Event, "Mute Channel")
    };
    runtime.state.areas.menus.menu = Some(Menu::new(
        (10.0, 10.0),
        "room",
        vec![Row::plain(Act::Event, "Mark as Read"), mute],
    ));
    runtime.invalidate();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    let [x, y, w, h] = rect(&runtime, "menu/sheet");
    assert!(
        x.abs() < 1.0 && (w - 390.0).abs() < 1.0,
        "across the window"
    );
    assert!((y + h - 844.0).abs() < 1.0, "from the bottom: {y}+{h}");
    assert!(h >= 2.0 * 44.0, "rows are finger sized: {h}");
    press(&mut runtime, "menu/row/1");
    assert!(
        runtime.find("menu/sub-back").is_some(),
        "the submenu's page"
    );
    assert!(runtime.find("menu/sub/1/0").is_some());
    assert!(runtime.find("menu/row/0").is_none());
    back(&mut runtime);
    assert!(
        runtime.find("menu/row/0").is_some(),
        "Back leaves the submenu"
    );
    back(&mut runtime);
    assert!(runtime.find("menu/sheet").is_none(), "then closes the menu");
}

#[test]
fn a_menus_sheet_holds_its_dividers_and_two_line_rows() {
    use icebreak_rune_people::menu::{Act, Menu, Row};
    let mut runtime = phone();
    let rows = (0..7)
        .map(|_| Row {
            separated: true,
            subtitle: Some("All messages".into()),
            ..Row::plain(Act::Event, "Notification Settings")
        })
        .collect();
    runtime.state.areas.menus.menu = Some(Menu::new((10.0, 10.0), "room", rows));
    runtime.invalidate();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    let [_, top, _, _] = rect(&runtime, "menu/sheet");
    assert!(top > 0.0, "the window shows over it");
    let [_, y, _, h] = rect(&runtime, "menu/row/6");
    assert!(y + h <= 844.0, "the last row is on the screen: {y}+{h}");
}

#[test]
fn the_blocked_note_fits_a_phone() {
    let mut runtime = phone();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    state.discord_mut().ignored = ["7".to_owned()].into_iter().collect();
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "dm/friends");
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    let [left, _, wide, _] = rect(&runtime, "friends/blocked-note");
    let field = rect(&runtime, "friends/search-box");
    assert_eq!((left, wide), (field[0], field[2]), "as wide as the search");
    for key in [
        "friends/blocked-note-settings",
        "friends/blocked-note-dismiss",
    ] {
        let [x, _, w, _] = rect(&runtime, key);
        assert!(
            x >= left && x + w <= left + wide,
            "{key} is inside: {x}+{w}"
        );
    }
}

#[test]
fn a_menu_is_a_pointer_menu_on_the_desktop() {
    use icebreak_rune_people::menu::{Act, Menu, Row};
    let mut runtime = preview();
    runtime.state.areas.menus.menu = Some(Menu::new(
        (300.0, 200.0),
        "room",
        vec![Row::plain(Act::Event, "Mark as Read")],
    ));
    runtime.invalidate();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(runtime.find("menu/list").is_some());
    assert!(runtime.find("menu/sheet").is_none());
}

#[test]
fn every_panel_has_back_in_its_own_header_on_a_phone() {
    let mut runtime = phone();
    press(&mut runtime, "row");
    press(&mut runtime, "mobile/more");
    press(&mut runtime, "inbox/toggle");
    let [x, y, w, h] = rect(&runtime, "mobile/back");
    assert!(x < 16.0 && y < 60.0, "at the head of the header: {x},{y}");
    assert!(w >= 44.0 && h >= 44.0, "finger sized");
    back(&mut runtime);
    assert!(runtime.find("inbox/panel").is_none());
}

#[test]
fn home_on_a_phone_has_the_account_card_across_its_foot() {
    let mut runtime = phone();
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert_eq!(rect(&runtime, "sidebar/account"), [8.0, 778.0, 374.0, 58.0]);
    let home = rect(&runtime, "rail/list");
    assert_eq!(home[1], 0.0);
    assert!(
        rect(&runtime, "rail/dms")[1] >= 8.0,
        "Home keeps off the window's edge"
    );
}
