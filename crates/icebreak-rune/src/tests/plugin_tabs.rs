//! Headless tests for a plugin's tab strip (`ui.set_tabs`): drawn over or
//! under the conversation, chosen, closed, added to, reordered by drag and
//! given the plugin's rows on a right click.

#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOnTests;
use icebreak_core::plugins::{
    Input, TabAct,
    prefs::{Numbers, Pref, StripPlace, Tab, TabStrip},
    slots::{Output, Slots},
    ui::PluginName,
};
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

const ID: &str = "com.example.tabs";

fn tab(id: &str, label: &str) -> Tab {
    Tab {
        id: id.into(),
        label: label.into(),
        closable: true,
        ..Tab::default()
    }
}

fn strip() -> TabStrip {
    TabStrip {
        tabs: vec![
            Tab {
                active: true,
                ..tab("one", "First")
            },
            Tab {
                mentions: Some(3),
                ..tab("two", "Second")
            },
            tab("three", "Third"),
        ],
        bookmarks: vec![tab("mark", "Docs")],
        add_button: true,
        close_buttons: true,
        numbers: Numbers::Left,
        width_percent: 100,
        ..TabStrip::default()
    }
}

fn with_strip(strip: TabStrip) -> Runtime<Window> {
    strip_in(preview(), strip)
}

fn strip_in(mut runtime: Runtime<Window>, strip: TabStrip) -> Runtime<Window> {
    let mut slots = Slots::new(vec![PluginName {
        id: ID.into(),
        name: "Tabber".into(),
    }]);
    slots.apply(Output::Pref {
        plugin: ID.into(),
        pref: Pref::Tabs(Some(strip)),
    });
    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

fn told(runtime: &Runtime<Window>) -> Vec<TabAct> {
    runtime
        .state
        .plugins_ui
        .strip
        .told
        .iter()
        .filter_map(|input| match input {
            Input::Tab { plugin, act } if plugin == ID => Some(act.clone()),
            _ => None,
        })
        .collect()
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn a_strip_draws_its_tabs_bookmarks_and_buttons_over_the_header() {
    let mut runtime = with_strip(strip());
    for key in [
        "plugin-tab/one",
        "plugin-tab/two",
        "plugin-tab/three",
        "plugin-bookmark/mark",
        "plugin-tabs/add",
        "plugin-tab/one/close",
    ] {
        settled(&mut runtime, key);
    }
    let [_, strip_top, _, _] = rect(&runtime, "plugin-tabs");
    let [_, header_top, _, _] = rect(&runtime, "conversation/header");
    assert!(
        strip_top < header_top,
        "a top strip is over the conversation's header"
    );
    let [_, bookmarks_top, _, _] = rect(&runtime, "plugin-tabs/bookmarks");
    let [_, row_top, _, row_height] = rect(&runtime, "plugin-tabs/row");
    assert!(
        bookmarks_top >= row_top + row_height,
        "bookmarks under the tabs"
    );
    // Left to right, in the plugin's order.
    let (one, two) = (
        rect(&runtime, "plugin-tab/one"),
        rect(&runtime, "plugin-tab/two"),
    );
    assert!(two[0] > one[0] + one[2] - 1.0);
}

#[test]
fn a_bottom_strip_sits_under_the_composer() {
    let mut runtime = with_strip(TabStrip {
        place: StripPlace::Bottom,
        ..strip()
    });
    settled(&mut runtime, "plugin-tabs");
    let [_, strip_top, _, _] = rect(&runtime, "plugin-tabs");
    let [_, composer_top, _, _] = rect(&runtime, "composer");
    assert!(strip_top > composer_top, "under the composer");
}

#[test]
fn no_strip_without_a_plugin_and_none_when_it_is_empty() {
    let mut runtime = preview();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("plugin-tabs").is_none());
    let mut runtime = with_strip(TabStrip::default());
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("plugin-tabs").is_none());
}

#[test]
fn choosing_closing_and_adding_tell_the_plugin_and_a_tab_opens_its_room() {
    let runtime = preview();
    let state = runtime.state.client.state();
    let other = state
        .rooms
        .iter()
        .find(|room| Some(room.id.as_str()) != state.selected.as_deref())
        .map(|room| String::from(room.id.as_str()))
        .expect("a second room");
    let mut tabs = strip();
    tabs.opens_rooms = true;
    tabs.tabs[2].room = Some(other.clone());
    let mut runtime = strip_in(runtime, tabs);
    press(&mut runtime, "plugin-tab/three");
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(other.as_str()),
        "the room opens at once"
    );
    press(&mut runtime, "plugin-tab/two/close");
    press(&mut runtime, "plugin-tabs/add");
    press(&mut runtime, "plugin-bookmark/mark");
    assert_eq!(
        told(&runtime),
        [
            TabAct::Select {
                id: "three".into(),
                bookmark: false
            },
            TabAct::Close { id: "two".into() },
            TabAct::Add,
            TabAct::Select {
                id: "mark".into(),
                bookmark: true
            },
        ]
    );
}

#[test]
fn a_tab_dragged_over_another_marks_and_tells_where_it_lands() {
    let mut runtime = with_strip(strip());
    let (fx, fy) = settled(&mut runtime, "plugin-tab/one");
    let [x, y, width, height] = rect(&runtime, "plugin-tab/three");
    let (tx, ty) = (x + width - 4.0, y + height / 2.0);
    runtime.pointer_move(fx, fy);
    runtime.pointer_down(fx, fy);
    runtime.pointer_move(tx - 10.0, ty);
    runtime.pointer_move(tx, ty);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.plugins_ui.strip.over_slot(),
        Some(3),
        "over the last tab's right half, after it"
    );
    runtime.pointer_up(tx, ty);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        told(&runtime),
        [TabAct::Reorder {
            id: "one".into(),
            to: 2
        }],
        "dropped past itself, the slot counts its leaving"
    );
    assert_eq!(runtime.state.plugins_ui.strip.over_slot(), None);
}

#[test]
fn a_right_click_on_a_tab_opens_the_plugins_rows() {
    let mut runtime = preview();
    let manifest = super::manifest_json(
        r##"{ "api": 1, "id": "com.example.tabs", "name": "Tabber",
            "permissions": { "capabilities": ["ui.modify"] },
            "menus": [{ "target": "tab", "label": "Pin tab", "action": "pin" }] }"##,
    );
    runtime.state.use_plugin_manifests(&[manifest]);
    let mut slots = Slots::new(vec![PluginName {
        id: ID.into(),
        name: "Tabber".into(),
    }]);
    slots.apply(Output::Pref {
        plugin: ID.into(),
        pref: Pref::Tabs(Some(strip())),
    });
    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let (x, y) = settled(&mut runtime, "plugin-tab/two");
    runtime.pointer_move(x, y);
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    runtime.frame(1.0 / 60.0);
    let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    assert_eq!(menu.rows.len(), 1);
    assert_eq!(menu.rows[0].label, "Pin tab");
}
