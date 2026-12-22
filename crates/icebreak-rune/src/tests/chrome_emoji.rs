//! The composer's `:emoji` suggestions: open, act and close.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn type_text(runtime: &mut Runtime<Window>, words: &str) {
    for letter in words.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
}

fn key(runtime: &mut Runtime<Window>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn a_colon_word_suggests_emoji_under_its_heading() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    type_text(&mut runtime, "hi :smil");
    assert!(runtime.find("composer/emoji").is_some(), "the bar shows");
    assert!(runtime.find("emoji/item/0").is_some());
    let elements = runtime.elements();
    assert!(
        elements
            .iter()
            .any(|e| e.text.as_deref() == Some("EMOJI MATCHING :smil")),
        "the heading names what's typed"
    );
}

#[test]
fn a_click_writes_the_emoji_in_place_of_the_word() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    type_text(&mut runtime, "hi :smil");
    press(&mut runtime, "emoji/item/0");
    let text = runtime.state.composer.text.clone();
    assert!(text.starts_with("hi "), "{text}");
    assert!(!text.contains(':'), "{text}");
    assert!(text.ends_with(' '), "{text}");
    assert!(runtime.find("composer/emoji").is_none(), "the bar closes");
}

#[test]
fn tab_takes_the_lit_emoji_and_escape_closes_the_bar() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    type_text(&mut runtime, ":joy");
    key(&mut runtime, Key::Down);
    key(&mut runtime, Key::Tab);
    assert!(!runtime.state.composer.text.contains(':'));
    assert!(runtime.find("composer/emoji").is_none());

    runtime.state.composer.replace_text(String::new());
    type_text(&mut runtime, ":joy");
    assert!(runtime.find("composer/emoji").is_some());
    key(&mut runtime, Key::Escape);
    assert!(runtime.find("composer/emoji").is_none());
    assert_eq!(
        runtime.state.composer.text, ":joy",
        "Escape leaves the text"
    );
}

#[test]
fn a_servers_emoji_is_blank_until_its_picture_comes() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    type_text(&mut runtime, ":joy");
    let ui = &mut runtime.state.areas.chrome.emoji;
    ui.found[0].key = "skull:5".to_owned();
    ui.found[0].name = ":skull~1:".to_owned();
    ui.pictures[0] = Some("https://cdn.discordapp.com/emojis/5.png".to_owned());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let texts: Vec<_> = runtime
        .elements()
        .into_iter()
        .filter_map(|e| e.text)
        .collect();
    assert!(texts.iter().any(|text| text == ":skull~1:"));
    assert!(!texts.iter().any(|text| text == "skull:5"));
}
