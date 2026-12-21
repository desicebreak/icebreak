//! The full profile over the window, and the extras on the compact card.

use std::sync::Arc;

use icebreak_app_state::ProfileView;
use icebreak_model::chat::{Profile, ProfileFriend, ProfileGame, ProfileServer, ProfileWidget};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn show(runtime: &mut Runtime<Window>, profile: Profile, large: bool) {
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().user = Some("1".into());
    state.profile = Some(Arc::new(ProfileView {
        profile,
        large,
        ..Default::default()
    }));
    settle(runtime);
}

fn person() -> Profile {
    Profile {
        id: "2".into(),
        name: "Bea".into(),
        handle: "bea".into(),
        friends: vec![ProfileFriend {
            id: "3".into(),
            name: "Cy".into(),
            avatar: None,
        }],
        servers: vec![ProfileServer {
            id: "s1".into(),
            name: "Garden".into(),
            icon: None,
            banner: None,
            members: None,
            channels: 0,
            nick: Some("Bee".into()),
        }],
        ..Default::default()
    }
}

#[test]
fn the_card_enlarges_and_the_full_profile_lists_what_is_shared() {
    let mut runtime = preview();
    show(&mut runtime, person(), false);
    assert!(runtime.find("profile/enlarge").is_some());
    assert!(runtime.find("profile/mutual-friends").is_some());
    assert!(runtime.find("profile-full").is_none());
    press(&mut runtime, "profile/enlarge");
    assert!(runtime.find("profile-full").is_some());
    assert!(
        runtime.find("profile/enlarge").is_none(),
        "the card is the modal's"
    );
    for tab in ["Activity", "Friends", "Servers"] {
        assert!(
            runtime.find(&format!("profile-full/tab/{tab}")).is_some(),
            "{tab} tab"
        );
    }
    press(&mut runtime, "profile-full/tab/Friends");
    assert!(runtime.find("profile-full/friend/3").is_some());
    press(&mut runtime, "profile-full/tab/Servers");
    assert!(runtime.find("profile-full/server/s1").is_some());
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut runtime);
    assert!(runtime.state.client.app.state.profile.is_none());
}

#[test]
fn an_empty_tab_has_discords_words_and_a_board_expands() {
    let mut runtime = preview();
    let mut profile = person();
    profile.friends.clear();
    profile.board_asked = true;
    profile.board_named = true;
    profile.widgets = vec![ProfileWidget {
        title: "Games I Like".into(),
        lists_games: true,
        games: (0..10)
            .map(|index| ProfileGame {
                id: index.to_string(),
                name: format!("Game {index}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }];
    show(&mut runtime, profile, true);
    // The board comes first once there is one.
    assert!(runtime.find("profile-full/widget/0").is_some());
    press(&mut runtime, "profile-full/widget/0");
    assert!(runtime.state.areas.profile.full.expanded.contains(&0));
    press(&mut runtime, "profile-full/tab/Friends");
    assert!(runtime.find("profile-full/empty").is_some());
}

#[test]
fn more_actions_offers_copying_the_user_id() {
    let mut runtime = preview();
    show(&mut runtime, person(), false);
    assert!(runtime.find("profile/copy-id").is_none());
    press(&mut runtime, "profile/more");
    assert!(runtime.find("profile/copy-id").is_some());
}

#[test]
fn an_activitys_menu_shows_all_activity_or_its_privacy() {
    use icebreak_discord_proto::activity::{Activity, Kind};
    let mut runtime = preview();
    let mut profile = person();
    profile.activities = vec![Activity::new(Kind::Playing, "Chess")].into();
    show(&mut runtime, profile.clone(), false);
    press(&mut runtime, "profile/activity-more/2");
    let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    let labels: Vec<_> = menu.rows.iter().map(|row| row.label.to_string()).collect();
    assert_eq!(labels, ["View All Activity"], "another's has no privacy");
    press(&mut runtime, "menu/row/0");
    assert!(runtime.state.areas.menus.menu.is_none());
    let view = runtime.state.client.app.state.profile.as_ref().unwrap();
    assert!(view.large, "the full profile");
    assert_eq!(
        runtime.state.areas.profile.full.tab,
        Some(icebreak_rune_kit::profile_look::Tab::Activity)
    );
    // One's own game offers its privacy too, which opens Settings.
    profile.id = "1".into();
    show(&mut runtime, profile, false);
    runtime.state.areas.profile.full.tab = None;
    press(&mut runtime, "profile/activity-more/1");
    let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    assert_eq!(menu.rows.len(), 2);
    press(&mut runtime, "menu/row/1");
    assert!(runtime.state.client.app.state.profile.is_none());
    assert_eq!(
        runtime.state.settings.section,
        icebreak_rune_settings::settings::Section::Games
    );
}
