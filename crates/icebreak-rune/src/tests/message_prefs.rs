//! Settings → Messages' choices the views read: Compact display's avatars,
//! the quick reactions' digits, and the boost gem on a member.

use icebreak_app_account::prelude::*;
use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use std::sync::Arc;

use icebreak_model::chat::ChatMessage;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn first(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.first_mut().expect("preview has messages"))
}

fn author_faces(runtime: &Runtime<Window>) -> usize {
    runtime
        .elements()
        .iter()
        .filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("author/")))
        .count()
}

/// The size of the first author's face drawn.
fn face_side(runtime: &Runtime<Window>) -> Option<f32> {
    runtime
        .elements()
        .iter()
        .find(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("author/")))
        .map(|e| e.rect[2])
}

#[test]
fn compact_display_shows_its_avatars_only_when_asked_to() {
    let mut runtime = preview();
    settle(&mut runtime);
    let default_side = face_side(&runtime).expect("the default display has avatars");

    runtime.state.prefs.set_compact(true);
    settle(&mut runtime);
    assert_eq!(
        author_faces(&runtime),
        0,
        "Compact has no avatars until chosen"
    );

    runtime.state.prefs.put("display_compact_avatars", &true);
    settle(&mut runtime);
    assert!(author_faces(&runtime) > 0, "Compact avatars on");
    let side = face_side(&runtime).unwrap();
    assert!(
        side < default_side,
        "{side} is smaller than the default {default_side}"
    );
    assert!((side - runtime.state.look.size.body().size.round()).abs() < 0.5);
}

#[test]
fn the_quick_reactions_show_their_digits_and_a_digit_reacts() {
    let mut runtime = preview();
    let item = first(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    assert!(
        runtime.find("message-menu/quick/1").is_some(),
        "four quick reactions"
    );
    assert!(runtime.find("message-menu/quick/4").is_some());
    let digit = |runtime: &Runtime<Window>| {
        runtime
            .elements()
            .iter()
            .any(|e| !e.exiting && e.text.as_deref() == Some("2") && e.path.contains("quick%2F2"))
    };
    assert!(!digit(&runtime), "no digits until Settings turns them on");
    // A digit does nothing without the setting.
    runtime.key(KeyEvent {
        key: Key::Text("1".into()),
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("message-menu").is_some());

    runtime.state.prefs.put("reaction_digits", &true);
    settle(&mut runtime);
    assert!(digit(&runtime), "the digits show");
    let wanted = runtime.state.areas.messages.menu.is_some();
    assert!(wanted);
    let key = runtime
        .state
        .client
        .app
        .frequent_reactions_in(runtime.state.client.state().selected.as_deref(), 4)[1]
        .clone();
    runtime.key(KeyEvent {
        key: Key::Text("2".into()),
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.find("message-menu").is_none(),
        "the menu closes on the pick"
    );
    let reacted = runtime
        .state
        .client
        .state()
        .message(&item)
        .map(|m| m.reactions.iter().any(|r| r.key == key && r.mine));
    assert_eq!(reacted, Some(true), "the second quick reaction was added");
}

#[test]
fn pressing_a_quick_reaction_reacts() {
    let mut runtime = preview();
    let item = first(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    press(&mut runtime, "message-menu/quick/1");
    assert!(runtime.find("message-menu").is_none());
}

#[test]
fn a_boosting_member_wears_a_gem_while_settings_shows_it() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        let Some(Ok(members)) = &mut state.members else {
            panic!("the preview has members");
        };
        let members = Arc::make_mut(members);
        members[0].boosting_since = Some(1_700_000_000_000);
    }
    settle(&mut runtime);
    let gems = |runtime: &Runtime<Window>| {
        runtime
            .elements()
            .iter()
            .filter(|e| !e.exiting && e.key.as_deref() == Some("member/boost-gem"))
            .count()
    };
    assert_eq!(gems(&runtime), 1, "the gem shows by default");
    runtime.state.prefs.put("boost_gems", &false);
    settle(&mut runtime);
    assert_eq!(gems(&runtime), 0, "Settings hides it");
}
