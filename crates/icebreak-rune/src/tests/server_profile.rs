//! Headless tests for Server Settings' Server Profile and Engagement: the
//! draft following each control, the columns a window's width gives, and the
//! card that stays in view.

use icebreak_app_state::{EngagementPage, ProfilePage, ServerSettings, SettingsPage};
use icebreak_protocol::chat::{
    GuildSettings, ServerGame, ServerProfile, ServerWidget, SettingsSection,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

const ULTRAWIDE: (f32, f32) = (3440.0, 1440.0);
const LAPTOP: (f32, f32) = (1280.0, 800.0);

fn open(size: (f32, f32), section: SettingsSection, page: SettingsPage) -> Runtime<Window> {
    let mut runtime = preview();
    runtime.set_viewport(size, 1.0);
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: "discord:1400000000000000100".into(),
        section,
        page: Some(page),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    runtime.invalidate();
    settle(&mut runtime);
    runtime
}

fn settle(runtime: &mut Runtime<Window>) {
    for _ in 0..40 {
        runtime.frame(1.0 / 60.0);
    }
}

fn type_(runtime: &mut Runtime<Window>, words: &str) {
    runtime.key(KeyEvent {
        key: Key::Text(words.into()),
        mods: Mods::default(),
    });
    settle(runtime);
}

fn profile(size: (f32, f32)) -> Runtime<Window> {
    let mut page = ProfilePage::new(ServerProfile {
        name: "Rune Club".into(),
        description: "We draw windows.".into(),
        members: 22,
        online: 2,
        ..Default::default()
    });
    let games = (0..20).map(|at| ServerGame {
        id: at.to_string(),
        name: format!("Game {at}"),
        cover: None,
    });
    page.games.learn(games.collect());
    page.games.top = Some(Ok((0..20).map(|at| at.to_string()).collect()));
    open(
        size,
        SettingsSection::Profile,
        SettingsPage::Profile(Box::new(page)),
    )
}

fn page(runtime: &Runtime<Window>) -> &ProfilePage {
    match &runtime.state.client.state().server_settings {
        Some(ServerSettings {
            page: Some(SettingsPage::Profile(page)),
            ..
        }) => page,
        _ => panic!("Server Profile"),
    }
}

#[test]
fn each_control_of_server_profile_edits_its_draft() {
    let mut runtime = profile(ULTRAWIDE);
    press(&mut runtime, "server-settings/banner/ff1c90");
    assert_eq!(page(&runtime).banner, Some(0xff1c90));

    press(&mut runtime, "server-settings/trait/0");
    type_(&mut runtime, "Bugs");
    assert_eq!(page(&runtime).traits[0].label, "Bugs");

    press(&mut runtime, "server-settings/trait/0/emoji");
    settle(&mut runtime);
    // The search has the keys.
    type_(&mut runtime, "bug");
    press(&mut runtime, "server-settings/trait-emoji/🐛");
    settle(&mut runtime);
    assert_eq!(page(&runtime).traits[0].emoji.as_deref(), Some("🐛"));
    assert!(runtime.find("server-settings/trait-emoji").is_none());

    press(&mut runtime, "server-settings/game/3");
    settle(&mut runtime);
    assert_eq!(page(&runtime).chosen, ["3"]);
    press(&mut runtime, "server-settings/game-chosen/3");
    assert!(page(&runtime).chosen.is_empty());

    assert!(runtime.find("server-settings/private-preview").is_none());
    press(&mut runtime, "server-settings/private");
    settle(&mut runtime);
    assert!(page(&runtime).private);
    assert!(runtime.find("server-settings/private-preview").is_some());
    assert!(runtime.find("server-settings/bar").is_some());

    press(&mut runtime, "server-settings/reset");
    settle(&mut runtime);
    assert!(page(&runtime).change().is_none());
    assert_eq!(runtime.state.server_settings_ui.traits[0].edit.text, "");
}

#[test]
fn escape_closes_the_emoji_before_the_settings() {
    let mut runtime = profile(ULTRAWIDE);
    press(&mut runtime, "server-settings/trait/2/emoji");
    settle(&mut runtime);
    assert!(runtime.find("server-settings/trait-emoji").is_some());
    for _ in 0..3 {
        if runtime.find("server-settings/trait-emoji").is_none() {
            break;
        }
        runtime.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut runtime);
    }
    assert!(runtime.find("server-settings/trait-emoji").is_none());
    assert!(runtime.find("server-settings").is_some());
}

#[test]
fn an_ultrawide_spreads_server_profile_and_a_laptop_keeps_the_card_in_view() {
    let runtime = profile(ULTRAWIDE);
    let left = |runtime: &Runtime<Window>, key: &str| runtime.find(key).expect(key).0;
    let (name, banner) = ("server-settings/name", "server-settings/banner/ff1c90");
    let (games, card) = ("server-settings/games", "server-settings/preview");
    assert!(left(&runtime, name) < left(&runtime, banner));
    assert!(left(&runtime, banner) < left(&runtime, games));
    assert!(left(&runtime, games) < left(&runtime, card));

    let mut runtime = profile(LAPTOP);
    let (x, top, ..) = runtime.find(card).expect("the card");
    assert!(left(&runtime, name) < x);
    let (x, y) = (left(&runtime, name) + 20.0, 400.0);
    for _ in 0..6 {
        runtime.wheel(x, y, -600.0);
        settle(&mut runtime);
    }
    let (_, now, ..) = runtime.find(card).expect("the card");
    assert!(
        (0.0..=top).contains(&now),
        "the card is at {now}, and was at {top}"
    );
}

#[test]
fn engagement_switches_the_activity_feed_and_the_widget() {
    for size in [ULTRAWIDE, LAPTOP] {
        let settings = GuildSettings {
            system_channel: Some("11".into()),
            features: vec!["COMMUNITY".into()],
            widget: Some(ServerWidget {
                enabled: true,
                channel: None,
            }),
            ..Default::default()
        };
        let mut runtime = open(
            size,
            SettingsSection::Engagement,
            SettingsPage::Engagement(EngagementPage::new(settings)),
        );
        press(&mut runtime, "server-settings/activity-feed");
        settle(&mut runtime);
        press(&mut runtime, "server-settings/widget");
        settle(&mut runtime);
        // Under a laptop's fold.
        let (x, y, ..) = runtime.find("server-settings/widget").expect("the switch");
        runtime.wheel(x + 20.0, y + 10.0, -2000.0);
        settle(&mut runtime);
        press(&mut runtime, "server-settings/widget-id/copy");
        let Some(ServerSettings {
            page: Some(SettingsPage::Engagement(page)),
            ..
        }) = &runtime.state.client.state().server_settings
        else {
            panic!("Engagement");
        };
        assert_eq!(page.activity_feed, Some(false));
        assert!(!page.widget.as_ref().unwrap().enabled);
        assert_eq!(
            runtime.state.server_settings_ui.copied,
            Some("1400000000000000100".into())
        );
    }
}
