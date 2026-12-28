//! Settings' catalog: the search over the sections, a row's info button,
//! a card's Reset, and the pages drawn from the table.

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_kit::prefs::Prefs;
use icebreak_rune_settings::settings::{Key, Section};
use rune::Runtime;

fn open(runtime: &mut Runtime<Window>, section: &str) {
    runtime.state.open_settings();
    runtime.invalidate();
    tap(runtime, &format!("settings/nav/{section}"));
}

fn search(runtime: &mut Runtime<Window>, query: &str) {
    press(runtime, "settings/search");
    runtime.paste(query);
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
}

/// Wheels the settings list or page until `key` is near its middle, then
/// presses it, as someone scrolling to a control would.
pub(super) fn tap(runtime: &mut Runtime<Window>, key: &str) {
    let scroller = if key.starts_with("settings/nav/") {
        "settings/nav"
    } else {
        "settings/body"
    };
    let mut step = 120.0;
    let mut flipped = false;
    for _ in 0..40 {
        for _ in 0..6 {
            runtime.frame(1.0 / 60.0);
        }
        let at = |runtime: &Runtime<Window>| {
            runtime
                .find(key)
                .unwrap_or_else(|| panic!("no element {key}"))
                .1
        };
        let Some((x, middle)) = runtime.find(scroller) else {
            break;
        };
        let before = at(runtime);
        if (before - middle).abs() < 150.0 {
            break;
        }
        runtime.wheel(x, middle, if before > middle { step } else { -step });
        for _ in 0..20 {
            runtime.frame(1.0 / 60.0);
        }
        let after = at(runtime);
        if (after - middle).abs() >= (before - middle).abs() {
            if flipped && (after - before).abs() < 1.0 {
                break;
            }
            step = -step;
            flipped = true;
        }
    }
    runtime.click(key);
}

#[test]
fn a_search_finds_a_setting_and_opens_its_page_at_it() {
    let mut runtime = preview();
    open(&mut runtime, "about");
    search(&mut runtime, "scroll speed");
    assert!(runtime.find("settings/results").is_some());
    tap(&mut runtime, "settings/found/ScrollSpeed");
    let window = &runtime.state;
    assert_eq!(window.settings.section, Section::Accessibility);
    assert_eq!(window.areas.settings.found, Some(Key::ScrollSpeed));
    assert!(window.areas.settings.query.text.is_empty());
    assert!(runtime.find("settings/scroll-speed").is_some());
}

#[test]
fn a_search_that_finds_nothing_says_so_and_escape_clears_it() {
    let mut runtime = preview();
    open(&mut runtime, "about");
    search(&mut runtime, "zzzz no such thing");
    assert!(runtime.find("settings/results").is_some());
    assert!(
        runtime.find("settings/nav/about").is_none(),
        "no section matches"
    );
    // The first Escape leaves the field, the next clears the search.
    for _ in 0..2 {
        runtime.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: rune::Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
    assert!(
        runtime.state.settings.open,
        "Escape clears the search first"
    );
    assert!(runtime.state.areas.settings.query.text.is_empty());
}

#[test]
fn the_info_button_opens_the_rest_and_reset_puts_a_card_back() {
    let mut runtime = preview();
    open(&mut runtime, "accessibility");
    tap(&mut runtime, "settings/chat-display/more");
    assert_eq!(runtime.state.areas.settings.more, Some(Key::ChatDisplay));
    assert!(runtime.find("settings/chat-display/more-text").is_some());

    tap(&mut runtime, "settings/text-size/up");
    assert_eq!(runtime.state.prefs.get::<u8>("chat_text_size"), Some(18));
    tap(&mut runtime, "settings/reset/reading");
    assert_eq!(runtime.state.prefs.get::<u8>("chat_text_size"), None);
    assert!(runtime.find("settings/reset/reading").is_none());

    tap(&mut runtime, "settings/animations/2");
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.get::<String>("animate").as_deref(), Some("never"));
}

#[test]
fn voice_keeps_its_volumes_and_input_mode() {
    let mut runtime = preview();
    open(&mut runtime, "voice");
    // Pressed a quarter along, the slider gives half the volume.
    tap(&mut runtime, "settings/mic-volume/slider");
    assert_eq!(runtime.state.prefs.voice.microphone_volume, Some(100));
    let (x, y) = runtime.find("settings/mic-volume/slider").unwrap();
    runtime.pointer_down(x, y);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_move(x - 51.0, y);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_up(x - 51.0, y);
    runtime.frame(1.0 / 60.0);
    let quieter = runtime.state.prefs.voice.microphone_volume.unwrap();
    assert!((45..=55).contains(&quieter), "{quieter}");
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.voice.microphone_volume, Some(quieter));
    tap(&mut runtime, "settings/reset/devices");
    assert_eq!(runtime.state.prefs.voice.microphone_volume, Some(100));
    tap(&mut runtime, "settings/input-mode/1");
    assert!(runtime.state.prefs.voice.push_to_talk());
    assert!(runtime.find("settings/talk-delay").is_some());
    tap(&mut runtime, "settings/talk-delay/up");
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.voice.push_to_talk_release_delay, Some(40));
}

#[test]
fn game_activity_adds_a_game_and_one_never_shown() {
    let mut runtime = preview();
    runtime.state.open_settings();
    runtime.state.settings.section = Section::Games;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    tap(&mut runtime, "settings/game/save");
    assert!(
        runtime.state.areas.settings.games.invalid,
        "both parts needed"
    );

    tap(&mut runtime, "settings/game/executable");
    runtime.paste("celeste.exe");
    tap(&mut runtime, "settings/game/name");
    runtime.paste("Celeste");
    tap(&mut runtime, "settings/game/save");
    let games: Vec<(String, String)> = runtime.state.prefs.get("game_executables").unwrap();
    assert_eq!(games, [("celeste.exe".to_owned(), "Celeste".to_owned())]);

    tap(&mut runtime, "settings/never/entry");
    runtime.paste("steamwebhelper");
    tap(&mut runtime, "settings/never/add");
    tap(&mut runtime, "settings/never/0/on");
    let kept = Prefs::load(runtime.state.client.root());
    let blocked: serde_json::Value = kept.get("blocked_games").unwrap();
    assert_eq!(blocked[0]["name"], "steamwebhelper");
    assert_eq!(blocked[0]["on"], false);
}

#[test]
fn advanced_keeps_the_log_level_and_reads_the_log() {
    let mut runtime = preview();
    open(&mut runtime, "advanced");
    assert!(runtime.state.areas.settings.logs.is_some());
    tap(&mut runtime, "settings/log-level/1");
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.get::<String>("log_level").as_deref(), Some("error"));
}

#[test]
fn language_and_time_keep_their_formats() {
    let mut runtime = preview();
    open(&mut runtime, "language-time");
    tap(&mut runtime, "settings/time-format/2");
    tap(&mut runtime, "settings/date-format/2");
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.get::<bool>("twelve_hour_clock"), Some(false));
    assert_eq!(kept.get::<usize>("date_format"), Some(2));
    tap(&mut runtime, "settings/reset/datetime");
    assert_eq!(runtime.state.prefs.get::<bool>("twelve_hour_clock"), None);
}

#[test]
fn networks_draws_each_networks_settings_and_keeps_what_it_takes() {
    let mut runtime = preview();
    open(&mut runtime, "networks");
    assert_eq!(runtime.state.settings.section, Section::Networks);

    // A switch: kept under the network's own table, and turned back.
    tap(&mut runtime, "settings/network/discord.voice_prime");
    let kept = Prefs::load(runtime.state.client.root());
    let saved: serde_json::Value = kept.get("networks").unwrap();
    assert_eq!(saved["discord"]["voice_prime"], true);
    tap(&mut runtime, "settings/network/discord.voice_prime");
    let kept = Prefs::load(runtime.state.client.root());
    let saved: serde_json::Value = kept.get("networks").unwrap();
    assert_eq!(saved["discord"]["voice_prime"], false);

    // A line the network can't use is said, and not kept.
    tap(&mut runtime, "settings/network/discord.proxy/input");
    runtime.paste("bogus");
    tap(&mut runtime, "settings/network/discord.proxy/apply");
    assert!(
        runtime
            .state
            .areas
            .settings
            .network_errors
            .contains_key("discord.proxy"),
    );
    let kept = Prefs::load(runtime.state.client.root());
    let saved: serde_json::Value = kept.get("networks").unwrap();
    assert!(saved["discord"].get("proxy").is_none());
    assert!(runtime.find("settings/restart").is_none());
}
