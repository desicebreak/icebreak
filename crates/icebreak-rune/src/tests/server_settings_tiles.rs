//! Headless tests for Server Tag, Boost Perks and the pages of tiles: what a
//! press changes, and how they spread over a wide window.

use icebreak_app_state::{BADGES, BoostPage, EmojiPage, ServerSettings, SettingsPage, TagPage};
use icebreak_protocol::chat::{GuildSettings, ServerEmoji, SettingsSection, TagProfile};
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

const WIDE: (f32, f32) = (3440.0, 1440.0);
const NARROW: (f32, f32) = (1280.0, 800.0);

fn open(
    runtime: &mut Runtime<Window>,
    size: (f32, f32),
    section: SettingsSection,
    page: SettingsPage,
) {
    runtime.set_viewport(size, 1.0);
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: "1400000000000000100".into(),
        section,
        page: Some(page),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    settle(runtime);
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    let elements = runtime.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found.unwrap_or_else(|| panic!("no element {key}")).rect
}

fn tag(features: &[&str]) -> SettingsPage {
    SettingsPage::Tag(Box::new(TagPage::new(
        TagProfile {
            tag: "BUG".into(),
            badge: 6,
            primary: 0x32a070,
            secondary: 0x57b59e,
            ..TagProfile::default()
        },
        GuildSettings {
            features: features.iter().map(|&feature| feature.into()).collect(),
            ..GuildSettings::default()
        },
    )))
}

fn tag_of(runtime: &Runtime<Window>) -> &TagPage {
    let settings = runtime.state.client.state().server_settings.as_ref();
    match settings.and_then(|settings| settings.page.as_ref()) {
        Some(SettingsPage::Tag(page)) => page,
        _ => panic!("Server Tag is open"),
    }
}

#[test]
fn every_badge_shows_and_one_is_chosen_with_its_color() {
    let mut runtime = preview();
    open(
        &mut runtime,
        WIDE,
        SettingsSection::Tag,
        tag(&["GUILD_TAGS"]),
    );
    for badge in BADGES {
        let key = format!("server-settings/tag/badge/{}", badge.kind);
        assert!(runtime.find(&key).is_some(), "{}", badge.name);
    }
    press(&mut runtime, "server-settings/tag/badge/4");
    press(&mut runtime, "server-settings/tag/color/5");
    settle(&mut runtime);
    let page = tag_of(&runtime);
    assert_eq!((page.badge, page.colors()), (4, Some((0x8a43ff, 0xbd95ff))));
    assert_eq!(
        runtime.state.server_settings_ui.tag_primary.edit.text, "#8a43ff",
        "the custom fields follow"
    );
    assert!(runtime.find("server-settings/bar").is_some());
    // A pack the server hasn't stays as it is.
    press(&mut runtime, "server-settings/tag/badge/25");
    assert_eq!(tag_of(&runtime).badge, 4);

    // Fields, badges, colours and the preview side by side.
    let lefts = ["name", "badge/6", "color/0", "preview"]
        .map(|key| rect(&runtime, &format!("server-settings/tag/{key}"))[0]);
    assert!(lefts.is_sorted(), "{lefts:?}");
}

#[test]
fn a_server_without_the_boosts_is_told_in_a_line_and_changes_nothing() {
    let mut runtime = preview();
    open(&mut runtime, NARROW, SettingsSection::Tag, tag(&[]));
    assert!(runtime.find("server-settings/tag/needs").is_some());
    assert!(runtime.find("server-settings/tag/name").is_none());
    press(&mut runtime, "server-settings/tag/badge/4");
    assert_eq!(tag_of(&runtime).badge, 6);
}

#[test]
fn boost_perks_stand_four_across_or_two_over_two() {
    let cards = ["progress-bar", "banner", "splash", "vanity"]
        .map(|key| format!("server-settings/perk/{key}"));
    let page = || SettingsPage::BoostPerks(BoostPage::new(GuildSettings::default()));
    let mut runtime = preview();
    open(&mut runtime, WIDE, SettingsSection::BoostPerks, page());
    let tops = cards.each_ref().map(|key| rect(&runtime, key)[1]);
    assert!(tops.iter().all(|top| *top == tops[0]), "{tops:?}");

    open(&mut runtime, NARROW, SettingsSection::BoostPerks, page());
    let places = cards.each_ref().map(|key| rect(&runtime, key));
    assert_eq!(places[0][1], places[1][1]);
    assert_eq!(places[0][0], places[2][0]);
    assert!(places[2][1] > places[0][1] && places[2][1] == places[3][1]);

    assert!(
        runtime
            .find("server-settings/progress-preview/bar")
            .is_none()
    );
    press(&mut runtime, "server-settings/progress-bar");
    settle(&mut runtime);
    assert!(
        runtime
            .find("server-settings/progress-preview/bar")
            .is_some()
    );
}

#[test]
fn emoji_fill_a_wide_window_and_a_drop_stays_out_of_the_conversation() {
    let emojis = (0..8)
        .map(|n| ServerEmoji {
            id: format!("e{n}"),
            name: format!("emoji{n}"),
            available: true,
            ..ServerEmoji::default()
        })
        .collect();
    let page = EmojiPage::new(emojis, GuildSettings::default());
    let mut runtime = preview();
    open(
        &mut runtime,
        WIDE,
        SettingsSection::Emoji,
        SettingsPage::Emoji(Box::new(page)),
    );
    let first = rect(&runtime, "server-settings/emoji/e7");
    let last = rect(&runtime, "server-settings/emoji/e4");
    assert_eq!(first[1], last[1], "four in a row");
    let slots = |title: &str| {
        let elements = runtime.elements();
        elements
            .iter()
            .filter(|e| e.text.as_deref() == Some(title))
            .map(|e| e.rect[0])
            .fold(0.0, f32::max)
    };
    assert!(
        slots("Animated Emoji") > last[0] + last[2],
        "the animated list stands beside"
    );

    runtime.state.server_settings_ui.dropping = true;
    runtime.drop_files(vec!["/tmp/wave.png".into()], Some((1700.0, 1300.0)));
    settle(&mut runtime);
    assert!(!runtime.state.server_settings_ui.dropping);
    assert!(runtime.state.client.state().staged().is_empty());
}
