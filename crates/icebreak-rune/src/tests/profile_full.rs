//! The full profile over the window, and the extras on the compact card.

use icebreak_discord_proto::activity::{Activity, Kind};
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
    // What's shared is on the page itself, with no tab or line for it.
    assert!(runtime.find("profile-full/tab/Activity").is_some());
    for gone in [
        "profile-full/tab/Friends",
        "profile-full/tab/Servers",
        "profile/mutual-friends",
    ] {
        assert!(runtime.find(gone).is_none(), "{gone}");
    }
    assert!(runtime.find("profile-full/friend/3").is_some());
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
    profile.recent_came = true;
    profile.board_asked = true;
    profile.board_named = true;
    profile.widgets = vec![ProfileWidget {
        title: "Games I Like".into(),
        lists_games: true,
        games: (0..40)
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
    press(&mut runtime, "profile-full/tab/Activity");
    assert!(runtime.find("profile-full/empty").is_some());
}

#[test]
fn more_actions_opens_the_persons_menu() {
    let mut runtime = preview();
    show(&mut runtime, person(), true);
    press(&mut runtime, "profile/more");
    let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    let labels: Vec<_> = menu.rows.iter().map(|row| row.label.to_string()).collect();
    assert!(
        labels.iter().any(|label| label == "Copy User ID"),
        "{labels:?}"
    );
}

#[test]
fn ones_own_full_profile_opens_its_editor() {
    let mut runtime = preview();
    let mut me = person();
    me.id = "1".into();
    show(&mut runtime, me, true);
    assert!(runtime.find("profile/message").is_none());
    press(&mut runtime, "profile/edit");
    let state = &runtime.state.client.app.state;
    assert!(state.profile.is_none(), "the profile makes way");
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
        .rect
}

#[test]
fn the_full_profile_fills_the_window_with_its_buttons_on_one_line() {
    let mut runtime = preview();
    for (width, height, wide, most) in [
        (1920.0, 1080.0, 1600.0, 984.0),
        (1000.0, 700.0, 904.0, 604.0),
    ] {
        runtime.set_viewport((width, height), 1.0);
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().friend_ids = Arc::from(["2".into()]);
        show(&mut runtime, person(), true);
        super::at_rest(&mut runtime);
        let [_, _, w, h] = rect(&runtime, "profile-full");
        assert_eq!(w, wide, "at {width}x{height}");
        assert_eq!(h, most, "at {width}x{height}");
        let [_, top, _, tall] = rect(&runtime, "profile-full/card");
        assert_eq!(tall, most - 32.0, "the card goes down to the end, {top}");
        let line = rect(&runtime, "profile/message")[1];
        for key in ["profile/unfriend", "profile/block", "profile/more"] {
            assert_eq!(rect(&runtime, key)[1], line, "{key}");
        }
        let mut wordy = person();
        wordy.bio = "A line of it.\n".repeat(80);
        show(&mut runtime, wordy, true);
        super::at_rest(&mut runtime);
        let [_, y, _, h] = rect(&runtime, "profile-full");
        assert_eq!(h, most, "at {width}x{height}");
        let [_, top, _, tall] = rect(&runtime, "profile-full/card");
        assert!(top + tall <= y + h, "the card scrolls inside it");
    }
}

#[test]
fn a_card_press_on_mutual_friends_puts_them_over_the_rest() {
    let mut runtime = preview();
    let mut profile = person();
    profile.activities = vec![Activity::new(Kind::Playing, "Chess")].into();
    show(&mut runtime, profile, false);
    press(&mut runtime, "profile/mutual-servers");
    super::at_rest(&mut runtime);
    let servers = rect(&runtime, "profile-full/shared/Servers")[1];
    let friends = rect(&runtime, "profile-full/shared/Friends")[1];
    let playing = rect(&runtime, "profile/activity-more/2")[1];
    assert!(servers < friends && friends < playing);
}

#[test]
fn the_full_profile_has_more_of_their_menu_as_buttons() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.discord_mut().user = Some("1".into());
    state.discord_mut().friends = vec![icebreak_model::chat::Friend {
        tag: None,
        id: "2".into(),
        name: "Cat".into(),
        nickname: None,
        avatar: None,
        decoration: None,
        presence: Some(icebreak_model::chat::Presence::Online),
        activity: None,
        activities: Arc::from([]),
        since: None,
        style: None,
    }]
    .into();
    show(&mut runtime, person(), true);
    super::at_rest(&mut runtime);
    let (tool, more) = ("profile/tool/AddNickname", "profile/more");
    assert_eq!(
        rect(&runtime, tool)[1..],
        [rect(&runtime, more)[1], 32.0, 32.0]
    );
    show(&mut runtime, person(), false);
    assert!(runtime.find(tool).is_none(), "not on the card");
}

#[test]
fn a_status_shows_its_emoji_and_not_its_markup() {
    let mut runtime = preview();
    let mut profile = person();
    profile.activity = Some("<:cake:5> baking".into());
    show(&mut runtime, profile.clone(), true);
    assert!(runtime.find("profile/status").is_some());
    assert!(
        runtime.find("status/face").is_some(),
        "asked for as it shows"
    );
    let says = |words: &str| {
        let elements = runtime.elements();
        let mut texts = elements
            .iter()
            .filter_map(|element| element.text.as_deref());
        texts.any(|text| text.contains(words))
    };
    assert!(says("baking"));
    assert!(!says("cake"));
    // What they're playing has a card already.
    let chess = Activity::new(Kind::Playing, "Chess");
    profile.activity = chess.line();
    profile.activities = vec![chess].into();
    show(&mut runtime, profile, true);
    assert!(runtime.find("profile/status").is_none());
}

#[test]
fn the_cards_status_shows_beside_the_avatar_over_two_lines_at_most() {
    let mut runtime = preview();
    let mut bubble = |status: &str| {
        let mut profile = person();
        profile.activity = Some(status.into());
        show(&mut runtime, profile, false);
        let card = rect(&runtime, "profile-card");
        let bubble = rect(&runtime, "profile/status");
        assert!(
            bubble[0] + bubble[2] <= card[0] + card[2],
            "{bubble:?} stays on the card, {card:?}"
        );
        bubble[3]
    };
    let one = bubble("baking");
    assert!(one >= 24.0, "a line and the room around it, not {one}");
    let face = bubble("<:cake:5> baking");
    assert!((face - one).abs() <= 2.0, "{face}, as without an emoji");
    let long = "far more to say than the card has room for beside the picture ".repeat(4);
    let two = bubble(&long);
    assert!(two > one + 10.0 && two < one * 2.0, "two lines, not {two}");
}

#[test]
fn an_activitys_menu_shows_all_activity_or_its_privacy() {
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

#[test]
fn a_games_card_shows_what_the_game_says_of_them() {
    use icebreak_model::chat::{GameCard, GameCardUnder, GameStat};
    let mut runtime = preview();
    let mut profile = person();
    let stat = |value: &str, label: &str| GameStat {
        value: value.into(),
        label: Some(label.into()),
    };
    profile.widgets = vec![ProfileWidget {
        title: "Starfield Outpost".into(),
        application: Some("20".into()),
        card: Some(Box::new(GameCard {
            title: Some("Bass Bea".into()),
            subtitles: vec!["Server: Europe".into()],
            under: GameCardUnder::Stats(vec![stat("56", "Level"), stat("1,024", "Crew")]),
            ..Default::default()
        })),
        ..Default::default()
    }];
    profile.board_asked = true;
    profile.board_named = true;
    show(&mut runtime, profile, true);
    let elements = runtime.elements();
    let said: Vec<&str> = elements
        .iter()
        .filter_map(|element| element.text.as_deref())
        .collect();
    for words in [
        "Starfield Outpost",
        "Bass Bea",
        "Server: Europe",
        "56",
        "Crew",
    ] {
        assert!(said.contains(&words), "no {words}: {said:?}");
    }
    assert!(
        !said
            .iter()
            .any(|words| words.contains("only shows in Discord"))
    );
}
