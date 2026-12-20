use super::*;

#[test]
fn light_settings_panels_keep_controls_visible() {
    use crate::themes::check::contrast;

    for built_in in BUILT_IN.iter().filter(|built_in| !built_in.theme.dark) {
        let theme = built_in.theme;
        let ratio = |a: Colour, b: Colour| contrast(a.argb(), b.argb());
        for colour in [theme.line, theme.outline, theme.button_default] {
            assert!(
                ratio(colour, theme.panel) >= 1.12,
                "{}: {colour:?} blends into the settings panel",
                built_in.name,
            );
        }
        assert!(
            ratio(theme.button_default_hover, theme.panel)
                > ratio(theme.button_default, theme.panel)
        );
        for fill in [theme.button_default, theme.button_default_hover] {
            assert!(
                ratio(theme.text, fill) >= 4.5,
                "{}: the button label blends into {fill:?}",
                built_in.name,
            );
        }
    }
}

#[test]
fn colours_read_and_write_as_hex() {
    assert_eq!(parse("#ffbf47"), Some(Colour::rgb(0xffbf47)));
    assert_eq!(parse("#fff"), Some(Colour::rgb(0xffffff)));
    assert_eq!(parse("#ffbf4726").map(Colour::alpha), Some(0x26));
    assert_eq!(parse("ffbf47"), None);
    assert_eq!(hex(Colour::rgba(0xffffff10)), "#ffffff10");
    assert_eq!(hex(YAP.accent), "#ffbf47");
}

#[test]
fn a_custom_theme_takes_its_bases_colour_for_any_it_lacks() {
    let stored = r##"{"id": "custom:1", "name": "Plum", "base": "nord",
            "colours": {"chat": "#2a1a3a", "nonsense": "#000", "rail": "blue"}}"##;
    let custom: Custom = serde_json::from_str(stored).unwrap();
    let nord = find("nord").unwrap().theme;
    assert_eq!(custom.base, "nord");
    assert_eq!(custom.theme.chat, Colour::rgb(0x2a1a3a));
    assert_eq!(custom.theme.rail, nord.rail, "not a colour");
    assert_eq!(custom.theme.dark, nord.dark);
    assert_eq!(
        chosen(Some("custom:1"), std::slice::from_ref(&custom)).1,
        custom.theme
    );
    assert_eq!(chosen(Some("gone"), &[custom]).0, "yap");
}

#[test]
fn a_custom_theme_saved_before_its_own_parts_keeps_its_look() {
    // Plum changed its chat and text, and has no pill or header: they
    // show its own text and chat, not Nord's.
    let stored = r##"{"id": "custom:1", "name": "Plum", "base": "nord",
            "colours": {"chat": "#2a1a3a", "text": "#f0e0ff"}}"##;
    let custom: Custom = serde_json::from_str(stored).unwrap();
    assert_eq!(custom.parts, Parts::default());
    assert_eq!(
        custom.parts.shown(0, &custom.theme),
        Some(Colour::rgb(0xf0e0ff))
    );
    assert_eq!(
        custom.parts.shown(1, &custom.theme),
        Some(Colour::rgb(0x2a1a3a))
    );
    let written = serde_json::to_value(&custom).unwrap();
    assert!(written["colours"].get("pill").is_none(), "still follows");
    assert!(written["colours"].get("header").is_none(), "still follows");
}

#[test]
fn a_custom_themes_own_parts_are_kept_by_a_packages_names() {
    let stored = r##"{"id": "custom:2", "name": "Frame", "base": "nord",
            "colours": {"chat": "#000000", "header": "#0a141d", "pill": "#d5a85a"}}"##;
    let custom: Custom = serde_json::from_str(stored).unwrap();
    assert_eq!(custom.parts.header, Some(Colour::rgb(0x0a141d)));
    assert_eq!(custom.parts.pill, Some(Colour::rgb(0xd5a85a)));
    assert_eq!(
        chosen(Some("custom:2"), std::slice::from_ref(&custom)).2,
        custom.parts
    );
    let written = serde_json::to_value(&custom).unwrap();
    assert_eq!(written["colours"]["header"], "#0a141d");
    assert_eq!(written["colours"]["pill"], "#d5a85a");
    let again: Custom = serde_json::from_value(written).unwrap();
    assert_eq!(again, custom);
}

#[test]
fn a_part_follows_its_colour_until_its_set() {
    let mut theme = find("nord").unwrap().theme;
    let mut parts = Parts::default();
    theme.text = Colour::rgb(0x112233);
    theme.chat = Colour::rgb(0x445566);
    assert_eq!(parts.shown(0, &theme), Some(theme.text));
    assert_eq!(parts.shown(1, &theme), Some(theme.chat));
    parts.header = Some(Colour::rgb(0x0a141d));
    theme.chat = Colour::rgb(0x778899);
    theme.text = Colour::rgb(0xaabbcc);
    assert_eq!(
        parts.shown(0, &theme),
        Some(theme.text),
        "the pill still follows"
    );
    assert_eq!(parts.shown(1, &theme), Some(Colour::rgb(0x0a141d)));
    assert_eq!(parts.shown(2, &theme), None);
}

#[test]
fn parts_follow_what_a_package_has_them_follow() {
    use crate::themes::package::{self, art::ArtSurface};
    for token in Parts::TOKENS {
        assert_eq!(token_index(token), None, "{token} isn't a palette colour");
    }
    // A package's `pill` follows its text, and a bare header shows the
    // chat's ground.
    assert!(package::EXTRA_COLOURS.contains(&Parts::TOKENS[0]));
    assert_eq!(package::follows(Parts::TOKENS[0]), Some(Parts::FOLLOWS[0]));
    assert_eq!(
        package::Surface::named(Parts::TOKENS[1]),
        Some(package::Surface::Header)
    );
    assert_eq!(ArtSurface::Header.ground(), Parts::FOLLOWS[1]);
    // No built-in theme has parts of its own.
    assert!(starts(&[]).all(|start| start.parts == Parts::default()));
}

#[test]
fn a_custom_theme_round_trip_preserves_creator_and_folder() {
    let stored = r##"{"id":"custom:7","name":"Made","base":"yap",
            "creator":{"accent":16728000,"ground":1974048,"messages":"cards","corners":20},
            "folder":"themes/creator/custom-7","colours":{"chat":"#202124"}}"##;
    let custom: Custom = serde_json::from_str(stored).expect("owner custom theme");
    assert_eq!(
        custom.creator.as_ref().map(|creator| creator.messages),
        Some(crate::themes::creator::Messages::Cards)
    );
    assert_eq!(custom.folder.as_deref(), Some("themes/creator/custom-7"));
    let written = serde_json::to_value(&custom).expect("written again");
    assert_eq!(written["creator"]["messages"], "cards");
    assert_eq!(written["creator"]["corners"], 20);
    assert_eq!(written["folder"], "themes/creator/custom-7");
}

#[test]
fn tokens_are_the_names_with_dashes() {
    assert_eq!(Theme::TOKENS.len(), Theme::NAMES.len());
    for (token, name) in Theme::TOKENS.iter().zip(Theme::NAMES) {
        assert_eq!(*token, super::token(name));
    }
    assert_eq!(YAP.by_token("row-hover"), Some(YAP.row_hover));
    assert_eq!(YAP.by_token("row_hover"), None);
}

#[test]
fn a_theme_file_round_trips_every_colour_and_never_carries_an_id() {
    let mut midnight = find("nord").unwrap().theme;
    midnight.dark = false;
    midnight.chat = parse("#11223344").unwrap();
    let text = export("Midnight", "nord", &midnight, &Parts::default());
    assert!(text.contains("format = \"icebreak-theme\""));
    assert!(!text.contains("id ="), "ids are the reader's to give");
    let imported = import(text.as_bytes()).unwrap();
    assert_eq!(imported.name, "Midnight");
    assert_eq!(imported.base, "nord");
    assert_eq!(imported.theme, midnight);
    assert_eq!(imported.skipped, 0);
    assert_eq!(imported.parts, Parts::default());

    // The parts it colours on its own travel in the file too.
    let parts = Parts {
        pill: parse("#d5a85a"),
        header: None,
    };
    let text = export("Midnight", "nord", &midnight, &parts);
    assert_eq!(import(text.as_bytes()).unwrap().parts, parts);

    // Every built-in theme survives it, so a custom theme made from any does.
    for built_in in &BUILT_IN {
        let text = export(
            built_in.name,
            built_in.id,
            &built_in.theme,
            &Parts::default(),
        );
        assert_eq!(
            import(text.as_bytes()).unwrap().theme,
            built_in.theme,
            "{}",
            built_in.id
        );
    }
}

#[test]
fn a_theme_file_made_by_hand_or_another_version_still_loads() {
    // Colours it lacks take the base's; names and values it can't use are
    // dropped, and the unusable values counted.
    let file = br##"
format = "icebreak-theme"
version = 1
name = "Plum"
base = "dracula"

[colours]
chat = "#2a1a3a"
from-the-future = "#ffffff"
rail = "purple"
"##;
    let imported = import(file).unwrap();
    let dracula = find("dracula").unwrap().theme;
    assert_eq!(imported.base, "dracula");
    assert_eq!(imported.skipped, 1);
    assert_eq!(
        imported.theme,
        Theme {
            chat: parse("#2a1a3a").unwrap(),
            ..dracula
        }
    );

    // An unknown or missing base is Yap, and a missing name gets one.
    let file = br##"
format = "icebreak-theme"
version = 1
base = "gone"
colours = { chat = "#102030" }
"##;
    let imported = import(file).unwrap();
    assert_eq!(
        (imported.base, imported.name.as_str()),
        ("yap", "Imported theme")
    );

    // A name loses control characters and stops at a card's width.
    let long = "x".repeat(200);
    let file = format!(
        "format = \"icebreak-theme\"\nversion = 1\nname = \"A\\u0000\\nB{long}\"\n[colours]\nchat = \"#102030\"\n"
    );
    let name = import(file.as_bytes()).unwrap().name;
    assert!(name.starts_with("AB"));
    assert_eq!(name.chars().count(), 48);
}

#[test]
fn a_file_that_is_not_a_theme_is_turned_away_with_a_reason() {
    use ImportError::*;
    let refused = |text: &str| import(text.as_bytes()).unwrap_err();
    assert_eq!(refused("not toml"), NotATheme);
    assert_eq!(refused("[]"), NotATheme);
    assert_eq!(
        refused("name = \"x\"\ncolours = { chat = \"#102030\" }\n"),
        NotATheme
    );
    assert_eq!(refused("format = \"other\"\nversion = 1\n"), NotATheme);
    // A custom theme as layout.toml keeps it is not a file to share.
    assert_eq!(
        refused(
            "id = \"custom:1\"\nname = \"x\"\nbase = \"yap\"\ncolours = { chat = \"#102030\" }\n"
        ),
        NotATheme
    );
    assert_eq!(
        refused("format = \"icebreak-theme\"\nversion = 2\ncolours = { chat = \"#102030\" }\n"),
        Newer
    );
    assert_eq!(
        refused("format = \"icebreak-theme\"\nversion = 1\ncolours = { nope = \"#102030\" }\n"),
        Empty
    );
    assert_eq!(refused("format = \"icebreak-theme\"\nversion = 1\n"), Empty);
    let big = vec![b' '; FILE_LIMIT as usize + 1];
    assert_eq!(import(&big).unwrap_err(), TooLarge);
}

#[test]
fn a_theme_file_is_named_after_the_theme_without_what_file_names_forbid() {
    assert_eq!(file_name("Plum"), "Plum.icebreak-theme.toml");
    assert_eq!(file_name("a/b\\c:d*?"), "a-b-c-d.icebreak-theme.toml");
    assert_eq!(file_name("../.."), "theme.icebreak-theme.toml");
    assert_eq!(file_name("Rosé Pine"), "Rosé Pine.icebreak-theme.toml");
}
