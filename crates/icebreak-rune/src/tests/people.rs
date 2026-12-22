//! Headless tests for the member list, profile cards, and Friends / Requests screens.

use std::sync::Arc;

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction};
use icebreak_model::chat::{Blocked, Friend, FriendRequest, MemberRows, Presence};

use super::{press, preview};

fn friend(id: &str, name: &str, presence: Presence) -> Friend {
    Friend {
        id: id.into(),
        name: name.into(),
        nickname: None,
        avatar: None,
        decoration: None,
        presence: Some(presence),
        activity: None,
        activities: Arc::from([]),
        since: None,
        style: None,
    }
}

#[test]
fn roster_toggles_and_a_member_opens_a_profile() {
    let mut runtime = preview();
    let bounds = |key| {
        runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let [x, y, width, height] = bounds("conversation/header");
    let [left, top, roster_width, _] = bounds("members");
    assert!(top >= y + height, "members start below the header");
    assert!((x + width - left - roster_width).abs() < 1.0);
    press(&mut runtime, "members/toggle");
    assert!(runtime.find("members").is_none());
    press(&mut runtime, "members/toggle");
    press(&mut runtime, "member/@sam:preview.local");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .profile
            .as_ref()
            .unwrap()
            .profile
            .name,
        "Sam"
    );
    press(&mut runtime, "profile/close");
    assert!(runtime.state.client.state().profile.is_none());
    assert!(runtime.find("members").is_some());
}

#[test]
fn unloaded_member_positions_do_not_duplicate_or_shift_members() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.member_rows = Some(Arc::new(MemberRows {
        total: 100_000,
        headings: vec![(0, "Online — 99999".into(), None)],
        members: vec![1, 3, 7, 99999],
    }));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let list = runtime.elements();
    let keys: Vec<_> = list
        .iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key.as_deref())
        .filter(|key| key.starts_with("member/"))
        .collect();
    assert_eq!(keys.len(), 3);
    assert!(keys.contains(&"member/@sam:preview.local"));
    assert!(list.len() < 500);
}

#[test]
fn author_avatar_opens_the_senders_profile() {
    let mut runtime = preview();
    let message = runtime.state.client.state().messages[0].clone();
    press(&mut runtime, &format!("author/{}", message.item));
    let card = runtime.state.client.state().profile.as_ref().unwrap();
    assert_eq!(card.profile.id, message.sender);
}

#[test]
fn friends_tabs_filter_and_add_friend_panel_work() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().user = Some("100".into());
        state.discord_mut().friends = vec![
            friend("1", "Ann", Presence::Online),
            friend("2", "Bob", Presence::Offline),
            friend("3", "Bea", Presence::Idle),
        ]
        .into();
        state.discord_mut().blocked = vec![Blocked {
            id: "20".into(),
            name: "Mallory".into(),
            username: Some("mallory_m".into()),
            avatar: None,
        }]
        .into();
    }
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "dm/friends");
    assert_eq!(
        runtime.state.client.state().dm_screen,
        Some(DmScreen::Friends)
    );
    assert!(runtime.find("friend/1").is_some());
    assert!(runtime.find("friend/3").is_some());
    assert!(runtime.find("friend/2").is_none());

    press(&mut runtime, "friends/tab-all");
    assert!(runtime.find("friend/2").is_some());

    press(&mut runtime, "friends/search");
    runtime.paste("bea");
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("friend/3").is_some());
    assert!(runtime.find("friend/1").is_none());

    press(&mut runtime, "friends/tab-blocked");
    runtime.state.friends.filter.replace_text(String::new());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("blocked/20").is_some());
    assert!(runtime.find("blocked-unblock/20").is_some());

    press(&mut runtime, "friends/add-open");
    assert!(runtime.find("friends/add").is_some());
    let elements = runtime.elements();
    for words in [
        "You can add friends with their Discord username.",
        "Send Friend Request",
    ] {
        assert!(
            elements.iter().any(|e| e.text.as_deref() == Some(words)),
            "{words}"
        );
    }
    // Nothing typed: the request waits.
    press(&mut runtime, "friends/add-submit");
    assert!(
        runtime
            .state
            .client
            .state()
            .add_friend
            .as_ref()
            .is_some_and(|add| !add.sending)
    );
    // A tab shows its list in place of the page.
    press(&mut runtime, "friends/tab-all");
    assert!(runtime.find("friends/add").is_none());
}

#[test]
fn requests_screen_lists_incoming_sent_and_collapsible_spam() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().friend_requests = vec![
            FriendRequest {
                id: "10".into(),
                name: "Alice".into(),
                avatar: None,
                incoming: true,
                spam: false,
            },
            FriendRequest {
                id: "11".into(),
                name: "Carl".into(),
                avatar: None,
                incoming: false,
                spam: false,
            },
            FriendRequest {
                id: "12".into(),
                name: "Spammer".into(),
                avatar: None,
                incoming: true,
                spam: true,
            },
        ]
        .into();
    }
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "dm/requests");
    assert_eq!(
        runtime.state.client.state().dm_screen,
        Some(DmScreen::Requests)
    );
    assert!(runtime.find("request/10").is_some());
    assert!(runtime.find("request-accept/10").is_some());
    assert!(runtime.find("request/11").is_some());
    assert!(runtime.find("request/12").is_none());

    press(&mut runtime, "requests/spam-toggle");
    assert!(runtime.find("request/12").is_some());
}

#[test]
fn profile_block_requires_confirmation_before_acting() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("1".into());
        state.discord_mut().user = Some("1".into());
        state.discord_mut().friend_ids = Arc::from(["2".into()]);
        state.discord_mut().friends = vec![friend("2", "Sam", Presence::Online)].into();
    }
    runtime.state.dispatch(Action::ShowFriendProfile {
        user: "2".into(),
        large: false,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("profile/block").is_some());
    assert!(runtime.find("profile/confirm-yes").is_none());
    press(&mut runtime, "profile/block");
    assert!(runtime.find("profile/confirm-yes").is_some());
    press(&mut runtime, "profile/confirm-cancel");
    assert!(runtime.find("profile/confirm-yes").is_none());
}

#[test]
fn add_friend_is_a_dialog_off_the_friends_list_and_escape_closes_it() {
    let mut runtime = preview();
    runtime.state.client.app.state.add_friend = Some(icebreak_app_state::AddFriend::default());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    // The preview opens on a server: the form comes as a dialog.
    assert!(runtime.find("friends/dialog").is_some());
    assert!(runtime.find("friends/add").is_none());
    runtime.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: rune::Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().add_friend.is_none());
    assert!(runtime.find("friends/dialog").is_none());
}

#[test]
fn friends_header_spans_active_now_and_add_stays_inside_narrow_windows() {
    let mut rt = super::title_bar::with_bar(false, true);
    rt.state.client.app.state.discord_mut().user = Some("100".into());
    rt.state.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    rt.invalidate();
    super::press(&mut rt, "dm/friends");
    for width in [1440., 1120., 900.] {
        rt.set_viewport((width, 900.), 1.);
        super::settled(&mut rt, "friends/header");
        let elements = rt.elements();
        let bounds = |key: &str| {
            elements
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
                .rect
        };
        assert_eq!(bounds("friends/header"), [376., 32., width - 376., 49.]);
        assert_eq!(rt.find("active-now").is_some(), width > 1200.);
        if width > 1200. {
            assert_eq!(bounds("active-now"), [1081., 82., 359., 818.]);
            assert_eq!(bounds("friends/search-box"), [400., 94., 662., 40.]);
        }
        let [x, _, w, _] = bounds("friends/add-open");
        assert!(x + w <= width);
    }
    press(&mut rt, "friends/add-open");
    assert!(rt.find("friends/add-input").is_some());
}
