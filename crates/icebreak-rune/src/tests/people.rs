//! Headless tests for the member list, profile cards, and Friends / Requests screens.

use std::sync::Arc;

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction};
use icebreak_model::chat::{Blocked, Friend, FriendRequest, MemberRows, Presence};

use super::{press, preview};

fn friend(id: &str, name: &str, presence: Presence) -> Friend {
    Friend {
        tag: None,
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
    // Discord's card, beside the list and not in its place.
    assert!(runtime.find("profile").is_none(), "no side panel");
    let find = |key: &str| {
        let elements = runtime.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).rect
    };
    let card = find("profile-card");
    let list = find("members");
    assert!(card[0] + card[2] <= list[0], "{card:?} beside {list:?}");
    assert!(card[1] >= 0.0 && card[1] + card[3] <= 800.0, "{card:?}");
    press(&mut runtime, "conversation/header");
    assert!(runtime.state.client.state().profile.is_none());
    assert!(runtime.find("profile-card").is_none());
}

#[test]
fn a_press_on_another_member_moves_the_card_to_them_and_escape_closes_it() {
    let mut runtime = preview();
    press(&mut runtime, "member/@sam:preview.local");
    let shown = |runtime: &rune::Runtime<crate::window::Window>| {
        let state = runtime.state.client.state();
        state.profile.as_ref().map(|view| view.profile.id.clone())
    };
    assert_eq!(shown(&runtime).as_deref(), Some("@sam:preview.local"));
    let other = runtime
        .elements()
        .iter()
        .filter_map(|e| e.key.as_deref())
        .find_map(|key| {
            let id = key.strip_prefix("member/@")?;
            (!id.starts_with("sam")).then(|| format!("@{id}"))
        })
        .expect("another member");
    press(&mut runtime, &format!("member/{other}"));
    assert_eq!(shown(&runtime), Some(other), "one click, not two");
    assert!(runtime.find("profile-card").is_some());
    // On the card itself, a press does nothing under it.
    press(&mut runtime, "profile-card/scroll");
    assert!(shown(&runtime).is_some());
    runtime.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(shown(&runtime).is_none());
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

/// On an ultrawide's page friends share a line, so a row's buttons stay by
/// its name; on a wide window each has its own.
#[test]
fn friends_share_a_line_on_an_ultrawide() {
    let mut runtime = preview();
    let friends: Vec<_> = (1..=5)
        .map(|id| friend(&id.to_string(), &format!("Friend {id}"), Presence::Online))
        .collect();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    state.discord_mut().friends = friends.into();
    let to = Navigation::DirectMessages;
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(to)));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "dm/friends");
    let top = |runtime: &mut rune::Runtime<_>, size, id: u8| {
        runtime.set_viewport(size, 1.0);
        runtime.invalidate();
        runtime.frame(1.0 / 60.0);
        super::settled(runtime, &format!("friend-msg/{id}")).1
    };
    let wide = (1920.0, 1080.0);
    assert_ne!(top(&mut runtime, wide, 1), top(&mut runtime, wide, 2));
    let ultrawide = (3440.0, 1440.0);
    let first = top(&mut runtime, ultrawide, 1);
    assert_eq!(first, top(&mut runtime, ultrawide, 3));
    assert_ne!(first, top(&mut runtime, ultrawide, 4));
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

    press(&mut runtime, "friends/menu");
    assert!(runtime.find("friends/tab-pending").is_some());
    press(&mut runtime, "friends/tab-blocked");
    assert!(runtime.find("friends/tab-pending").is_none());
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
    press(&mut runtime, "dm/friends");
    press(&mut runtime, "friends/tab-pending");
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
        large: true,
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
    for (width, height) in [(1440., 900.), (1120., 760.), (900., 680.)] {
        rt.set_viewport((width, height), 1.);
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
            assert_eq!(bounds("friends/search-box"), [400., 94., 664., 40.]);
        }
        let [x, _, w, _] = bounds("friends/add-open");
        assert!(x + w <= width);
    }
    press(&mut rt, "friends/add-open");
    assert!(rt.find("friends/add-input").is_some());
}

#[test]
fn roster_art_obeys_appearance_without_hiding_role_icons() {
    use icebreak_model::chat::{Nameplate, Picture, Pixels, ServerTag};
    icebreak_rune_kit::pictures::install();
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    let art = Arc::new(Picture {
        width: 2,
        height: 2,
        rgba: Pixels::new(2, 2, vec![255; 16]),
        animation: None,
    });
    state.pictures.insert("sample".into(), art);
    let members = state.members.as_mut().unwrap().as_mut().unwrap();
    let person = &mut Arc::make_mut(members)[0];
    person.nameplate = Some(Nameplate {
        picture: "sample".into(),
        colors: Some([0x223344, 0xeeeeff]),
    });
    person.decoration = Some("sample".into());
    person.role_icon = Some("sample".into());
    person.tag = Some(ServerTag {
        text: "ART".into(),
        badge: None,
        guild: None,
    });
    person.bot = true;
    person.presence = Some(Presence::Mobile);
    person.timed_out_until = Some(u64::MAX);
    rt.invalidate();
    super::settled(&mut rt, "member/plate");
    assert!(rt.find("member/timeout").is_some());
    assert!(rt.find("presence/mobile").is_some());
    for key in [
        "member/decoration",
        "member/tag",
        "member/role",
        "member/app",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    for key in ["decorations", "nameplates", "server_tags"] {
        rt.state.prefs.put(key, &false);
    }
    rt.invalidate();
    super::settled(&mut rt, "member/role");
    for key in ["member/decoration", "member/tag", "member/plate"] {
        assert!(rt.find(key).is_none(), "{key}");
    }
}

#[test]
fn expanding_a_long_activity_feed_leaves_members_reachable() {
    use icebreak_model::{
        activity_feed::Kind,
        chat::{FeedEntry, FeedPerson},
    };
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    let room = state.selected.clone().unwrap();
    state.activity_people = Some((
        room,
        (0..24)
            .map(|i| FeedPerson {
                id: format!("person-{i}").into(),
                name: "Alex".into(),
                avatar: "".into(),
            })
            .collect(),
    ));
    state.activity_feed = (0..24)
        .map(|i| FeedEntry {
            author: format!("person-{i}").into(),
            kind: Kind::Game,
            title: "A game".into(),
            picture: None,
            live: true,
            expires_ms: None,
            at_ms: 0,
            hours: None,
            tracks: None,
            streak: None,
        })
        .collect();
    rt.invalidate();
    super::settled(&mut rt, "activity/head");
    assert!(rt.find("activity/card/person-2").is_some());
    assert!(rt.find("activity/card/person-3").is_none());
    press(&mut rt, "activity/head");
    assert!(rt.find("activity/card/person-3").is_some());
    assert!(rt.find("activity/card/person-23").is_none());
    assert!(rt.find("member/@sam:preview.local").is_some());
    press(&mut rt, "activity/eye");
    assert!(rt.find("activity/cards").is_none());
    assert!(
        rt.state
            .prefs
            .startup_actions()
            .iter()
            .any(|a| matches!(a, Action::ActivityCardsHidden(true)))
    );
    press(&mut rt, "activity/eye");
    assert!(rt.find("activity/cards").is_some());
}

#[test]
fn a_server_on_its_way_names_what_its_member_list_draws() {
    use icebreak_app_state::state::opening::Opening;
    use icebreak_model::{
        activity_feed::Kind,
        chat::{FeedEntry, FeedPerson},
    };
    use icebreak_protocol::chat::{Event, PeopleEvent};
    use icebreak_rune_people::ahead;

    let mut rt = preview();
    let app = &mut rt.state.client.app;
    let someone = app.state.members.clone().unwrap().unwrap()[0].clone();
    let room = "discord:1:2".to_owned();
    app.state.navigation = Navigation::Server("discord:1".into());
    app.view_height = 430.0;
    app.state.activity_feed = [FeedEntry {
        author: "7".into(),
        kind: Kind::Game,
        title: "A game".into(),
        picture: Some("art".into()),
        live: false,
        expires_ms: None,
        at_ms: 0,
        hours: None,
        tracks: None,
        streak: None,
    }]
    .into();
    let mut opening = Opening::new(room.clone(), false, None);
    let rows = MemberRows {
        total: 40,
        headings: vec![],
        members: (1..=30).collect(),
    };
    let members = (1..=30)
        .map(|row| icebreak_model::chat::ChatMember {
            avatar: Some(format!("face-{row}")),
            nameplate: None,
            decoration: None,
            group_icon: None,
            role_icon: None,
            tag: None,
            ..someone.clone()
        })
        .collect();
    opening.hold(Event::People(PeopleEvent::MemberRows {
        room: room.clone(),
        members,
        rows,
    }));
    app.state.opening = Some(opening);
    let faces: Vec<String> = (1..=9).map(|row| format!("face-{row}")).collect();
    assert_eq!(ahead::pictures(app), faces, "only the first screen's");

    let person = FeedPerson {
        id: "7".into(),
        name: "Alex".into(),
        avatar: "alex".into(),
    };
    app.feed_asks.ahead = Some((room, [person].into()));
    assert_eq!(ahead::pictures(app)[..2], ["alex", "art"]);
    app.state.activity_cards_hidden = true;
    assert_eq!(ahead::pictures(app), faces);
}

#[test]
fn friend_art_keeps_presence_and_leaves_room_for_actions() {
    use icebreak_model::chat::{Picture, Pixels, ServerTag};
    icebreak_rune_kit::pictures::install();
    let mut rt = super::title_bar::with_bar(false, true);
    rt.set_viewport((1440., 900.), 1.);
    let mut ann = friend("2", "Ann", Presence::Mobile);
    ann.decoration = Some("frame".into());
    ann.tag = Some(ServerTag {
        text: "ART".into(),
        badge: Some("frame".into()),
        guild: None,
    });
    let state = &mut rt.state.client.app.state;
    state.pictures.insert(
        "frame".into(),
        Arc::new(Picture {
            width: 2,
            height: 2,
            rgba: Pixels::new(2, 2, vec![255; 16]),
            animation: None,
        }),
    );
    state.discord_mut().user = Some("100".into());
    state.discord_mut().friends = vec![ann].into();
    rt.state.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    rt.invalidate();
    press(&mut rt, "dm/friends");
    super::settled(&mut rt, "friend/2");
    let bounds = |key: &str| {
        rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    assert_eq!(bounds("friend-msg/2"), [962., 206., 36., 36.]);
    assert_eq!(bounds("friend-more/2"), [1008., 206., 36., 36.]);
    assert_eq!(bounds("friend-decoration/2"), [396., 204., 40., 40.]);
    assert!(rt.find("friend-tag/2").is_some());
    assert!(rt.find("presence/mobile").is_some());
    rt.state.prefs.put("server_tags", &false);
    rt.state.prefs.put("decorations", &false);
    rt.invalidate();
    super::settled(&mut rt, "friend/2");
    assert!(rt.find("friend-tag/2").is_none());
    assert!(rt.find("friend-decoration/2").is_none());
    assert!(rt.find("presence/mobile").is_some());
}
