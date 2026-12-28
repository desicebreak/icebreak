//! Someone's rows and menus outside the timeline: under a voice channel, in
//! the friends list and in Active Now.

use std::sync::Arc;

use icebreak_app_state::{Action, DmScreen, MenuChoice, Navigation, OverlayAction};
use icebreak_model::chat::{Friend, Presence, VoicePerson};
use icebreak_model::voice::{Participant, Phase};
use icebreak_rune_people::menu::Act;
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

fn person(id: &str, name: &str) -> VoicePerson {
    VoicePerson {
        id: id.into(),
        name: name.into(),
        ..Default::default()
    }
}

/// The preview on Discord, with Cat, a friend, and Dan in its voice channel.
fn in_voice() -> (Runtime<Window>, String) {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("@alice:example.org".into());
    let discord = state.discord_mut();
    discord.user = Some("100".into());
    discord.online = true;
    discord.friend_ids = vec!["200".to_owned()].into();
    discord.friends = vec![Friend {
        tag: None,
        id: "200".into(),
        name: "Cat".into(),
        nickname: None,
        avatar: None,
        decoration: None,
        presence: Some(Presence::Online),
        activity: None,
        activities: Arc::from([]),
        since: None,
        style: None,
    }]
    .into();
    let room = state.rooms.iter_mut().find(|room| room.voice).unwrap();
    let id = room.id.clone();
    let room = Arc::make_mut(room);
    room.people = vec![person("200", "Cat"), person("300", "Dan")];
    room.people[1].muted = true;
    let server = state
        .servers
        .iter()
        .find(|server| server.channels.contains(&id))
        .unwrap()
        .id
        .clone();
    state.list_changes += 1;
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server(server),
        )));
    runtime.invalidate();
    (runtime, id)
}

fn choices(runtime: &Runtime<Window>) -> Vec<MenuChoice> {
    let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    menu.rows
        .iter()
        .filter_map(|row| match row.act {
            Act::Person(choice) => Some(choice),
            _ => None,
        })
        .collect()
}

#[test]
fn a_voice_channel_lists_who_is_in_it_under_its_row() {
    let (mut runtime, room) = in_voice();
    let (_, channel) = settled(&mut runtime, &room);
    let (_, cat) = settled(&mut runtime, &format!("person/{room}/200"));
    let (_, dan) = settled(&mut runtime, &format!("person/{room}/300"));
    assert!(channel < cat && cat < dan, "{channel} {cat} {dan}");
    let (x, y) = settled(&mut runtime, &format!("person/{room}/200"));
    runtime.pointer_move(x, y);
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    runtime.frame(1.0 / 60.0);
    // Their own menu and the voice channel's in one.
    let offered = choices(&runtime);
    for choice in [MenuChoice::Unfriend, MenuChoice::AddNote] {
        assert!(offered.contains(&choice), "{choice:?} of {offered:?}");
    }
}

#[test]
fn someone_in_the_call_is_muted_from_their_menu_under_their_volume() {
    use icebreak_rune_people::menu::Check;
    let (mut runtime, room) = in_voice();
    let voice = &mut runtime.state.client.app.state.voice;
    voice.room = Some(room.clone());
    voice.phase = Phase::Connected;
    voice.participants = vec![Participant {
        id: "200".into(),
        user: "Cat".into(),
        person: "200".into(),
        local: false,
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        speaking: false,
        connected: true,
        problem: None,
        streaming: false,
        video: None,
        avatar: None,
    }];
    let person = format!("person/{room}/200");
    let open = |runtime: &mut Runtime<Window>| {
        runtime.invalidate();
        let (x, y) = settled(runtime, &person);
        runtime.pointer_move(x, y);
        runtime.secondary_down(x, y);
        runtime.secondary_up(x, y);
        runtime.frame(1.0 / 60.0);
        let menu = runtime.state.areas.menus.menu.as_ref().expect("a menu");
        let at = menu
            .rows
            .iter()
            .position(|row| row.act == Act::Person(MenuChoice::LocalMute))
            .expect("Mute");
        (at, menu.rows[at].check)
    };
    let (at, mute) = open(&mut runtime);
    assert_eq!(mute, Check::Box(false));
    assert!(runtime.find("call/person-volume/0").is_some());
    press(&mut runtime, &format!("menu/row/{at}"));
    assert!(runtime.state.prefs.voice.muted_people.contains("200"));
    let (at, mute) = open(&mut runtime);
    assert_eq!(mute, Check::Box(true));
    press(&mut runtime, &format!("menu/row/{at}"));
    assert!(runtime.state.prefs.voice.muted_people.is_empty());
}

#[test]
fn active_now_opens_discords_menu_for_a_friend_with_either_button() {
    use MenuChoice::*;
    let (mut runtime, _) = in_voice();
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
            DmScreen::Friends,
        )));
    runtime.set_viewport((1440.0, 900.0), 1.0);
    press(&mut runtime, "active-now/0/head");
    let left = choices(&runtime);
    for choice in [Message, Call, AddNote, AddNickname, Unfriend, Ignore, Block] {
        assert!(left.contains(&choice), "{choice:?} of {left:?}");
    }
    runtime.state.areas.menus.menu = None;
    runtime.invalidate();
    let (x, y) = settled(&mut runtime, "active-now/0/head");
    runtime.pointer_move(x, y);
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    runtime.frame(1.0 / 60.0);
    assert_eq!(choices(&runtime), left);
    // A face in the channel's row opens whose it is.
    runtime.state.areas.menus.menu = None;
    runtime.invalidate();
    press(&mut runtime, "active-now/0/0/300");
    let dan = choices(&runtime);
    assert!(
        dan.contains(&AddFriend) && !dan.contains(&Unfriend),
        "{dan:?}"
    );
}

const ANN: &str = "discord:@me:76";
const EVE: &str = "discord:@me:77";

/// DMs with Ann, on screen, and Eve.
fn two_dms() -> Runtime<Window> {
    let mut runtime = super::preview_on_discord();
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("@alice:example.org".into());
    state.discord_mut().user = Some("100".into());
    state.discord_mut().online = true;
    let open = state.selected.clone().unwrap();
    let open = state.rooms.iter().find(|room| room.id == open).unwrap();
    let like = (**open).clone();
    for (id, name) in [(ANN, "Ann"), (EVE, "Eve")] {
        let mut dm = like.clone();
        dm.id = id.into();
        dm.name = name.into();
        dm.direct = true;
        dm.last_read = None;
        dm.unread = 0;
        dm.mentions = 0;
        state.rooms.push(Arc::new(dm));
    }
    state.list_changes += 1;
    runtime.state.client.app.waits_to_show = false;
    runtime.state.dispatch(Action::Open(ANN.into()));
    runtime.state.client.app.waits_to_show = true;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

#[test]
fn a_dm_chosen_waits_off_screen_and_what_is_typed_goes_to_it() {
    use rune::{Key, KeyEvent, Mods};
    let mut runtime = two_dms();
    runtime.state.dispatch(Action::SelectRoom(EVE.into()));
    runtime.invalidate();
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    let state = runtime.state.client.state();
    assert_eq!(state.selected.as_deref(), Some(ANN), "what was shown stays");
    assert_eq!(state.chosen(), Some(EVE));
    press(&mut runtime, "composer");
    let key = |key| KeyEvent {
        key,
        mods: Mods::default(),
    };
    runtime.key(key(Key::Text("h".into())));
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    let state = runtime.state.client.state();
    assert_eq!(state.selected.as_deref(), Some(EVE));
    assert_eq!(runtime.state.composer.text, "h");
}

#[test]
fn the_friends_page_makes_way_for_the_inbox() {
    let mut rt = super::title_bar::with_bar(false, true);
    rt.state.client.app.state.discord_mut().user = Some("100".into());
    rt.state.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    rt.invalidate();
    super::press(&mut rt, "dm/friends");
    rt.state.inbox_ui.open = true;
    for width in [1440., 1280., 1080.] {
        rt.set_viewport((width, 900.), 1.);
        super::settled(&mut rt, "friends/search-box");
        assert!(rt.find("active-now").is_none(), "no room at {width}");
        let elements = rt.elements();
        let add = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("friends/add-open"))
            .expect("Add Friend");
        let end = add.rect[0] + add.rect[2];
        assert!(end <= width - 360., "under the inbox at {width}: {end}");
    }
}

#[test]
fn a_tall_window_has_active_now_over_the_friends() {
    let (mut rt, _) = in_voice();
    rt.state.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    rt.state
        .dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
            DmScreen::Friends,
        )));
    rt.invalidate();
    rt.set_viewport((1080., 1920.), 1.);
    super::settled(&mut rt, "friends/search-box");
    let elements = rt.elements();
    let rect = |key: &str| {
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("{key}")).rect
    };
    let (active, search) = (rect("active-now"), rect("friends/search-box"));
    assert!(active[1] + active[3] <= search[1], "{active:?} {search:?}");
    assert!(active[3] < 1920. * 0.45, "leaves the list its room");
    assert_eq!(rect("active-now/cards")[0], search[0]);

    rt.set_viewport((1080., 900.), 1.);
    super::settled(&mut rt, "friends/search-box");
    assert!(rt.find("active-now").is_none(), "no height to spare");
}
