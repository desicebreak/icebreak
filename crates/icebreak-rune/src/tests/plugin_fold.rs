//! Headless tests for a plugin's folded panes (`ui.fold_panes`): the sliver
//! that stays, the pointer's rest unrolling the pane over the chat or into
//! its room, the pin, and what the plugin is told.

use icebreak_core::plugins::{
    prefs::{Fold, FoldPane, Pref},
    slots::{Output, Slots},
    ui::PluginName,
};
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

const ID: &str = "com.example.fold";

fn fold(over: bool) -> Fold {
    Fold {
        width: 48.0,
        open_ms: 20,
        close_ms: 20,
        over,
        unread: true,
        voice: true,
        server_icon: true,
        pin_button: true,
        shadow: true,
        animate_ms: 0,
        pinned: false,
    }
}

fn plugin_slots() -> Slots {
    Slots::new(vec![PluginName {
        id: ID.into(),
        name: "Folder".into(),
    }])
}

fn with_folds(sidebar: Option<Fold>, members: Option<Fold>) -> Runtime<Window> {
    let mut runtime = preview();
    let mut slots = plugin_slots();
    slots.apply(Output::Pref {
        plugin: ID.into(),
        pref: Pref::Folds { sidebar, members },
    });
    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    runtime
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// Runs frames for `ms` of the clock.
fn wait(runtime: &mut Runtime<Window>, ms: u32) {
    for _ in 0..(ms / 16 + 2) {
        runtime.frame(1.0 / 60.0);
    }
}

fn rest_on(runtime: &mut Runtime<Window>, x: f32, y: f32) {
    runtime.pointer_move(x - 1.0, y);
    runtime.pointer_move(x, y);
    wait(runtime, 120);
}

#[test]
fn no_fold_without_a_plugin_and_the_pane_is_whole() {
    let mut runtime = preview();
    runtime.frame(1.0 / 60.0);
    assert_eq!(rect(&runtime, "sidebar")[2], 240.0);
    assert!(runtime.find("fold/sidebar").is_none());
}

#[test]
fn a_folded_channel_list_is_a_sliver_that_unrolls_into_its_room() {
    let mut runtime = with_folds(Some(fold(false)), None);
    assert_eq!(rect(&runtime, "fold/sidebar")[2], 48.0, "a sliver wide");
    assert!(runtime.find("sidebar").is_none(), "the list is folded");
    assert!(runtime.find("fold/sidebar/sliver").is_some());
    let chat_before = rect(&runtime, "conversation")[0];
    let [x, y, _, _] = rect(&runtime, "fold/sidebar");
    rest_on(&mut runtime, x + 20.0, y + 200.0);
    assert!(runtime.state.plugins_ui.folds.open(FoldPane::Sidebar));
    assert_eq!(rect(&runtime, "sidebar")[2], 240.0, "the whole list");
    assert!(
        rect(&runtime, "conversation")[0] > chat_before,
        "the chat gives up its room"
    );
    // The pointer goes: it folds again.
    runtime.pointer_move(700.0, 300.0);
    wait(&mut runtime, 1000);
    assert!(!runtime.state.plugins_ui.folds.open(FoldPane::Sidebar));
    assert_eq!(rect(&runtime, "fold/sidebar")[2], 48.0);
    assert_eq!(
        runtime.state.plugins_ui.folds.said(),
        [
            ("sidebar".to_owned(), true, false),
            ("sidebar".to_owned(), false, false)
        ],
        "the plugin heard it unroll and fold"
    );
}

#[test]
fn a_pane_unrolled_over_the_chat_leaves_the_chat_where_it_is() {
    let mut runtime = with_folds(Some(fold(true)), None);
    assert_eq!(rect(&runtime, "fold/sidebar/slot")[2], 48.0);
    let chat_before = rect(&runtime, "conversation")[0];
    let [x, y, _, _] = rect(&runtime, "fold/sidebar/panel");
    rest_on(&mut runtime, x + 20.0, y + 200.0);
    assert_eq!(rect(&runtime, "sidebar")[2], 240.0, "the whole list");
    assert_eq!(
        rect(&runtime, "conversation")[0],
        chat_before,
        "over the chat, not in its room"
    );
}

#[test]
fn the_pin_keeps_a_pane_open_in_its_room_and_a_plugins_pin_does_too() {
    let mut runtime = with_folds(Some(fold(true)), None);
    let [x, y, _, _] = rect(&runtime, "fold/sidebar/panel");
    rest_on(&mut runtime, x + 20.0, y + 200.0);
    press(&mut runtime, "fold/sidebar/pin");
    runtime.pointer_move(700.0, 300.0);
    wait(&mut runtime, 120);
    assert!(runtime.state.plugins_ui.folds.open(FoldPane::Sidebar));
    assert_eq!(
        rect(&runtime, "fold/sidebar")[2],
        240.0,
        "pinned, it takes its room"
    );
    assert_eq!(
        runtime.state.plugins_ui.folds.said().last(),
        Some(&("sidebar".to_owned(), true, true))
    );
    // Unpinned by the plugin: it folds once the pointer is away.
    let slots = runtime
        .state
        .client
        .app
        .state
        .plugin_slots
        .as_deref_mut()
        .expect("slots");
    slots.apply(Output::Pref {
        plugin: ID.into(),
        pref: Pref::PinPane {
            pane: FoldPane::Sidebar,
            pinned: false,
        },
    });
    runtime.invalidate();
    wait(&mut runtime, 120);
    assert!(
        runtime.find("fold/sidebar/slot").is_some(),
        "over the chat again"
    );
}

#[test]
fn a_folded_member_list_shows_its_faces_and_unrolls() {
    let mut runtime = with_folds(None, Some(fold(true)));
    assert!(runtime.find("fold/members/sliver").is_some());
    assert_eq!(rect(&runtime, "fold/members/slot")[2], 48.0);
    let [x, y, _, _] = rect(&runtime, "fold/members/panel");
    rest_on(&mut runtime, x + 20.0, y + 200.0);
    assert!(runtime.state.plugins_ui.folds.open(FoldPane::Members));
    assert_eq!(rect(&runtime, "members")[2], 226.0, "the whole list");
}
