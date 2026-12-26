//! Headless tests for the DM home: coming back to the friends list, how the
//! DM list marks a conversation, and Pending on the Friends page.

use std::sync::Arc;

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction};
use icebreak_model::chat::{FriendRequest, NameStyle, Picture, Pixels, RequestPreview, ServerTag};
use icebreak_rune_kit::{discord, ui::friends::FriendTab};
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

/// The preview on Discord, with its server's id.
fn on_discord() -> (Runtime<Window>, Navigation) {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    let server = state.navigation.clone();
    (runtime, server)
}

fn go(runtime: &mut Runtime<Window>, to: Navigation) {
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(to)));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

fn request(id: &str, name: &str, incoming: bool) -> FriendRequest {
    FriendRequest {
        id: id.into(),
        name: name.into(),
        avatar: None,
        incoming,
        spam: false,
    }
}

#[test]
fn the_dm_home_comes_back_as_it_was_left() {
    let (mut runtime, server) = on_discord();
    let home = Navigation::DirectMessages;

    // No conversation was left open there: the friends list.
    go(&mut runtime, home.clone());
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
    assert!(state.selected.is_none());
    assert!(runtime.find("friends/header").is_some());

    // A conversation left open there comes back.
    runtime.state.dispatch(Action::Open("riley".into()));
    go(&mut runtime, server.clone());
    go(&mut runtime, home.clone());
    let state = runtime.state.client.state();
    assert_eq!(state.selected.as_deref(), Some("riley"));
    assert!(state.dm_screen.is_none());

    // Friends opened over it is what comes back after that.
    press(&mut runtime, "dm/friends");
    go(&mut runtime, server);
    go(&mut runtime, home);
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
    assert!(state.selected.is_none());

    // So is one that has gone since it was left open.
    runtime.state.dispatch(Action::Open("sam".into()));
    go(&mut runtime, Navigation::Favorites);
    let state = &mut runtime.state.client.app.state;
    state.rooms.retain(|room| room.id != "sam");
    state.list_changes += 1;
    go(&mut runtime, Navigation::DirectMessages);
    let state = runtime.state.client.state();
    assert_eq!(state.dm_screen, Some(DmScreen::Friends));
}

#[test]
fn a_dm_row_wears_its_looks_and_marks_unread_without_a_count() {
    icebreak_rune_kit::pictures::install();
    let (mut runtime, _) = on_discord();
    go(&mut runtime, Navigation::DirectMessages);
    assert!(runtime.find("row/unread").is_none());
    let state = &mut runtime.state.client.app.state;
    state.pictures.insert(
        "frame".into(),
        Arc::new(Picture {
            width: 2,
            height: 2,
            rgba: Pixels::new(2, 2, vec![255; 16]),
            animation: None,
        }),
    );
    for room in &mut state.rooms {
        if room.id == "riley" {
            let room = Arc::make_mut(room);
            room.unread = 7;
            room.mentions = 7;
            room.tag = Some(ServerTag {
                text: "ABCD".into(),
                badge: None,
                guild: None,
            });
            room.decoration = Some("frame".into());
            room.style = Some(Arc::new(NameStyle::new(3, 2, &[0xff7eb3, 0x7a5cff])));
        }
    }
    state.list_changes += 1;
    runtime.invalidate();
    settled(&mut runtime, "row/tag");
    assert!(runtime.find("row/unread").is_some());
    assert!(runtime.find("row/decoration").is_some());
    let counted = runtime.elements().iter().any(|element| {
        // Past the rail, which keeps the count.
        element.rect[0] >= 72. && element.text.as_deref() == Some("7")
    });
    assert!(!counted);
}

#[test]
fn pending_is_a_tab_of_the_friends_page_while_requests_wait() {
    let (mut runtime, _) = on_discord();
    go(&mut runtime, Navigation::DirectMessages);
    assert!(runtime.find("friends/tab-pending").is_none());

    runtime.state.client.app.state.discord_mut().friend_requests =
        vec![request("10", "Alice", true), request("11", "Carl", false)].into();
    runtime.invalidate();
    press(&mut runtime, "friends/tab-pending");
    assert_eq!(
        runtime.state.client.state().dm_screen,
        Some(DmScreen::Friends)
    );
    for key in ["friends/header", "friends/search", "request-accept/10"] {
        assert!(runtime.find(key).is_some(), "{key}");
    }
    assert!(runtime.find("request-remove/11").is_some());

    press(&mut runtime, "friends/search");
    runtime.paste("car");
    runtime.frame(1.0 / 60.0);
    settled(&mut runtime, "request/11");
    assert!(runtime.find("request/10").is_none());

    press(&mut runtime, "friends/tab-all");
    assert_eq!(
        runtime.state.client.state().dm_screen,
        Some(DmScreen::Friends)
    );
    assert!(runtime.find("pending").is_none());
}

#[test]
fn message_requests_have_a_page_with_spam_on_a_tab_of_its_own() {
    let (mut runtime, _) = on_discord();
    go(&mut runtime, Navigation::DirectMessages);
    let state = &mut runtime.state.client.app.state;
    // A friend request waits on the Friends page, not here.
    state.discord_mut().friend_requests = vec![request("10", "Alice", true)].into();
    for (id, category) in [("riley", discord::REQUESTS), ("sam", discord::SPAM)] {
        let room = state.rooms.iter_mut().find(|room| room.id == id).unwrap();
        let room = Arc::make_mut(room);
        room.request = true;
        room.category = category.into();
        room.preview = Some(Box::new(RequestPreview {
            text: "hello there".into(),
            at: 0,
        }));
    }
    state.list_changes += 1;
    runtime.invalidate();
    press(&mut runtime, "dm/requests");
    assert_eq!(
        runtime.state.client.state().dm_screen,
        Some(DmScreen::Requests)
    );
    for key in [
        "message-request/riley",
        "message-request-accept/riley",
        "message-request-ignore/riley",
    ] {
        assert!(runtime.find(key).is_some(), "{key}");
    }
    assert!(runtime.find("message-request/sam").is_none());
    assert!(runtime.find("request/10").is_none());

    press(&mut runtime, "requests/tab-spam");
    assert!(runtime.find("message-request/sam").is_some());
    assert!(runtime.find("message-request/riley").is_none());

    // One opens its conversation, which asks for the same answer.
    press(&mut runtime, "message-request/sam");
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some("sam")
    );
    assert!(runtime.find("composer/request-accept").is_some());
}

#[test]
fn add_friend_from_pending_opens_the_page() {
    let (mut runtime, _) = on_discord();
    go(&mut runtime, Navigation::DirectMessages);
    runtime.state.friends.tab = FriendTab::Pending;
    runtime.invalidate();
    settled(&mut runtime, "pending");
    press(&mut runtime, "friends/add-open");
    assert!(runtime.find("friends/add").is_some());
    assert!(runtime.find("friends/dialog").is_none());
}
