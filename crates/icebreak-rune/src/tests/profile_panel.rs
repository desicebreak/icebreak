//! The profile beside a DM, and a private profile's card.

use std::sync::Arc;

use icebreak_app_state::{Action, ProfileView};
use icebreak_model::{
    chat::{
        Profile, ProfileBadge, ProfileGame, ProfileServer, ProfileWidget, Wishlist, WishlistItem,
    },
    network::Network,
};
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn person() -> Profile {
    Profile {
        id: "2".into(),
        name: "Bea".into(),
        handle: "bea".into(),
        bio: "Plays bass".into(),
        theme: Some([0x00ffff, 0xff6600]),
        created: Some("6 Aug 2020".into()),
        badges: (0..10)
            .map(|at| ProfileBadge {
                description: format!("Badge {at}"),
                icon: String::new(),
                link: None,
                level: None,
            })
            .collect(),
        widgets: vec![ProfileWidget {
            title: "Games I Like".into(),
            lists_games: true,
            games: vec![ProfileGame {
                id: "7".into(),
                name: "Hades".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        board_asked: true,
        board_named: true,
        wishlist: Wishlist::Loaded(vec![WishlistItem {
            name: "Nebula".into(),
            ..Default::default()
        }]),
        ..Default::default()
    }
}

/// A DM with `profile`'s person open, their profile in.
fn in_dm(profile: Profile) -> Runtime<Window> {
    let mut runtime = preview();
    let rooms = &runtime.state.client.state().rooms;
    let dm = rooms.iter().find(|room| room.direct && room.members <= 2);
    let id = dm.expect("the preview has a DM").id.clone();
    runtime.state.dispatch(Action::Open(id.clone()));
    settle(&mut runtime);
    let state = &mut runtime.state.client.app.state;
    assert_eq!(state.selected.as_ref(), Some(&id));
    let room = state.rooms.iter_mut().find(|room| room.id == id).unwrap();
    let room = Arc::make_mut(room);
    room.network = Network::Discord;
    room.capabilities = room.network.capabilities();
    room.person = Some(profile.id.clone());
    if !runtime.state.client.state().profile_panel {
        press(&mut runtime, "profile/toggle");
    }
    runtime.state.client.app.state.panel_profile = Some(Arc::new(ProfileView {
        profile,
        ..Default::default()
    }));
    settle(&mut runtime);
    assert!(runtime.find("profile-panel").is_some(), "the panel shows");
    runtime
}

#[test]
fn a_dm_has_the_persons_profile_beside_it() {
    let mut runtime = in_dm(person());
    for key in [
        "profile-panel/games",
        "profile-panel/wishlist",
        "profile-panel/dates",
        "profile-panel/full",
    ] {
        assert!(runtime.find(key).is_some(), "{key}");
    }
    let shown = |runtime: &Runtime<Window>, label: &str| {
        let all = runtime.elements();
        all.iter()
            .any(|element| element.label.as_deref() == Some(label))
    };
    assert!(shown(&runtime, "Badge 9"), "all the badges");

    // Its button hides it, for good, and brings it back.
    press(&mut runtime, "profile/toggle");
    settle(&mut runtime);
    assert!(runtime.find("profile-panel").is_none());
    assert!(!runtime.state.prefs.flag("profile_panel", true));
    press(&mut runtime, "profile/toggle");
    settle(&mut runtime);
    assert!(runtime.find("profile-panel").is_some());
}

#[test]
fn view_full_profile_opens_with_what_the_panel_has() {
    let mut runtime = in_dm(person());
    press(&mut runtime, "profile-panel/games");
    settle(&mut runtime);
    let view = runtime.state.client.state().profile.clone().expect("open");
    assert!(view.large);
    assert_eq!(view.profile.bio, "Plays bass", "without waiting for it");
    assert!(runtime.find("profile-full/tab/Board").is_some());
}

#[test]
fn a_private_profile_says_so_on_its_card() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().user = Some("1".into());
    let mut profile = person();
    profile.private = true;
    profile.bio.clear();
    profile.servers = vec![ProfileServer {
        id: "s1".into(),
        name: "Garden".into(),
        icon: None,
        banner: None,
        members: None,
        channels: 0,
        nick: None,
    }];
    state.profile = Some(Arc::new(ProfileView {
        profile: profile.clone(),
        ..Default::default()
    }));
    settle(&mut runtime);
    for key in [
        "profile/private",
        "profile/private-note",
        "profile/mutual-servers",
        "profile/more",
    ] {
        assert!(runtime.find(key).is_some(), "{key}");
    }

    // One's own hides nothing from oneself.
    profile.id = "1".into();
    runtime.state.client.app.state.profile = Some(Arc::new(ProfileView {
        profile,
        ..Default::default()
    }));
    settle(&mut runtime);
    assert!(runtime.find("profile/private").is_none());
}
