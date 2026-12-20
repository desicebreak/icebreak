use super::*;

#[test]
pub(super) fn a_gel_is_read_carefully() {
    for (layout, place) in [
        (
            r#"layout = { bubbles = { own = { gloss = { from = 2 } } } }"#,
            "layout.bubbles.own.gloss.from",
        ),
        (
            r#"layout = { bubbles = { own = { gloss = { max = 200 } } } }"#,
            "layout.bubbles.own.gloss.max",
        ),
        (
            r#"layout = { bubbles = { other = { glow = { height = 1 } } } }"#,
            "layout.bubbles.other.glow.height",
        ),
        (
            r#"layout = { bubbles = { other = { rim = { light = "white-ish" } } } }"#,
            "layout.bubbles.other.rim.light",
        ),
        (
            r#"layout = { bubbles = { padding = [1, 2, 3] } }"#,
            "layout.bubbles.padding",
        ),
        (
            r#"layout = { bubbles = { padding = 40 } }"#,
            "layout.bubbles.padding",
        ),
    ] {
        let error = theme(layout).unwrap_err().to_string();
        assert!(error.contains(place), "{error} names {place}");
    }
}

#[test]
pub(super) fn a_pane_keeps_its_content_clear_of_its_art() {
    use crate::themes::package::art::{ArtSurface, Reserve};
    let package = theme(
        r#"[art.surfaces]
sidebar = [
    { texture = "paper" },
    { image = "art/keys.png", size = [200, 280], position = "bottom", reserve = { bottom = 300 } },
    { texture = "grain", reserve = { bottom = 120, left = 8 } }
]
rail = { texture = "paper", reserve = { top = 40 } }
"#,
    )
    .unwrap();
    let resolved = package.resolve(Mode::Dark).unwrap();
    assert_eq!(
        resolved.art.reserve(ArtSurface::Sidebar),
        Some(Reserve {
            top: 0.0,
            bottom: 300.0,
            left: 8.0,
            right: 0.0
        })
    );
    assert_eq!(resolved.art.reserve(ArtSurface::Chat), None);
    assert!(
        package
            .notes
            .iter()
            .any(|note| note.contains("art.surfaces.rail[0].reserve")),
        "{:?}",
        package.notes
    );
    let error =
        theme(r#"art = { surfaces = { chat = { texture = "paper", reserve = { top = 5000 } } } }"#)
            .unwrap_err();
    assert!(
        error.0.contains("art.surfaces.chat[0].reserve.top"),
        "{}",
        error.0
    );
}

#[test]
pub(super) fn refuses_card_art_that_moves_or_crowds() {
    for (layers, place) in [
        (
            r#"layout = { cards = { art = [{ texture = "paper", drift = [4, 0] }] } }"#,
            "layout.cards.art[0]",
        ),
        (
            r#"layout = { cards = { art = [{ texture = "paper" }, { texture = "paper" }, { texture = "paper" }, { texture = "paper" }, { texture = "paper" }] } }"#,
            "layout.cards.art",
        ),
        (
            r#"layout = { cards = { art = { image = ["a.png", "b.png", "c.png", "d.png", "e.png", "f.png", "g.png"] } } }"#,
            "layout.cards.art[0].image",
        ),
        (
            r#"layout = { cards = { art = { texture = "paper", size = [2000, 10] } } }"#,
            "layout.cards.art[0].size[0]",
        ),
        (
            r#"layout = { cards = { stagger = 80 } }"#,
            "layout.cards.stagger",
        ),
        (
            r#"layout = { bubbles = { own = { art = { texture = "paper", drift = [3, 0] } } } }"#,
            "layout.bubbles.own.art[0]",
        ),
        (
            r#"layout = { bubbles = { other = "linear(nope)" } }"#,
            "layout.bubbles.other",
        ),
        (
            r#"art = { surfaces = { chat = { texture = "paper", size = [2, 40] } } }"#,
            "art.surfaces.chat[0].size[0]",
        ),
        (r#"art = { glass = { gap = 80 } }"#, "art.glass.gap"),
        (
            r#"layout = { cards = { art = { texture = "paper", size = [2, 10] } } }"#,
            "layout.cards.art[0].size[0]",
        ),
        (
            r#"layout = { cards = { art = { texture = "paper", rotation = 90 } } }"#,
            "layout.cards.art[0].rotation",
        ),
        (
            r#"shape = { row = { inset = [8, 20] } }"#,
            "shape.row.inset[1]",
        ),
        (r#"art = { events = { row = "gloss" } }"#, "art.events.row"),
    ] {
        let error = theme(layers)
            .and_then(|package| package.resolve(Mode::Dark))
            .unwrap_err();
        assert!(error.0.contains(place), "{layers}: {}", error.0);
    }
}

#[test]
pub(super) fn refuses_values_out_of_range_with_their_place() {
    for (layers, place) in [
        (r#"layout = { rail = "bottom" }"#, "layout.rail"),
        (
            r#"layout = { chat_max_width = 100 }"#,
            "layout.chat_max_width",
        ),
        (r#"shape = { outline_width = 9 }"#, "shape.outline_width"),
        (r#"layout = { cards = { tilt = 30 } }"#, "layout.cards.tilt"),
        (
            r#"layout = { irc = { separator = "-->>" } }"#,
            "layout.irc.separator",
        ),
        (
            r#"shape = { borders = { card = "wavy" } }"#,
            "shape.borders.card",
        ),
        (r#"layout = { chat_avatars = "no" }"#, "layout.chat_avatars"),
        (
            r#"type = { names = { style = "plain" } }"#,
            "type.names.style",
        ),
        (
            r#"type = { names = { style = "ransom", fonts = ["a.ttf"] } }"#,
            "type.names.fonts",
        ),
        (
            r##"type = { names = { style = "ransom", papers = [["#ffffff"]] } }"##,
            "type.names.papers[0]",
        ),
    ] {
        let error = theme(layers).unwrap_err();
        assert!(error.0.contains(place), "{layers}: {error}");
    }
}

#[test]
pub(super) fn unknown_names_are_noted() {
    let package = theme(
        r#"layout = { sidebar = "right", irc = { colour = "red" } }
shape = { borders = { rail = "dashed" } }
type = { names = { style = "ransom", tilt = 3 } }
parts = { composer = { variant = "prompt" } }"#,
    )
    .unwrap();
    let notes = package.notes.join("\n");
    for expected in [
        "layout.sidebar",
        "layout.irc.colour",
        "shape.borders.rail",
        "type.names.tilt",
        "parts.composer",
    ] {
        assert!(notes.contains(expected), "{expected} in {notes}");
    }
}

#[test]
pub(super) fn a_variant_overrides_the_shared_layout() {
    let package = Package::parse(
        r#"theme_api = 1
id = "com.example.lay"
name = "Lay"
version = "1.0.0"

[layout]
messages = "irc"
rail = "right"

[variants.dark]
base = "yap"

[variants.light]
base = "sakura"
layout = { messages = "bubbles" }
"#,
    )
    .unwrap();
    let dark = package.resolve(Mode::Dark).unwrap();
    let light = package.resolve(Mode::Light).unwrap();
    assert_eq!(dark.layout.messages, Some(MessageStyle::Irc));
    assert_eq!(light.layout.messages, Some(MessageStyle::Bubbles));
    assert_eq!(light.layout.rail, Some(RailSide::Right));
}

#[test]
pub(super) fn the_template_reads_without_notes() {
    let package = Package::parse(include_str!(
        "../../../../../../assets/themes/template/theme.toml"
    ))
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    assert!(!package.resolve(Mode::Dark).unwrap().layout.is_stock());
}
