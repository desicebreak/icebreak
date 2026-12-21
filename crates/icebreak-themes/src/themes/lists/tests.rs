use super::*;
use serde_json::json;

fn rail(value: Value) -> Result<RailTiles, Error> {
    read_rail_tiles(&value, "layout.rail_tiles", &mut Vec::new())
}

#[test]
fn reads_rail_tiles_with_their_shape_defaults() {
    let tiles = rail(json!({ "shape": "card" })).unwrap();
    assert_eq!((tiles.width, tiles.height), (44.0, 52.0));
    assert_eq!(tiles.rail_width(), 72.0);
    let tiles = rail(json!({
        "shape": "card", "width": 44, "height": 52, "gap": 10, "pad": 4, "label": "inside",
        "label_font": "labels", "label_size": 8, "label_case": "upper", "label_colour": "#341E4F",
        "label_box": [4, 36, 36, 9],
        "frame": [{ "image": "art/a.png", "slice": [10, 8, 14, 8], "window": [6, 6, 32, 26] },
                  { "image": "art/b.png", "window": [6, 6, 32, 26] },
                  { "image": "art/c.png", "window": [6, 6, 32, 26] }],
        "hover": "lift", "hover_amount": 3, "hover_ms": 120, "pill": "unread", "focus": "window",
        "selected": { "offset": [6, 0], "stamp_ms": 320,
                      "over": { "image": "art/s.png", "size": [14, 14], "position": "top right", "offset": [4, -4] } }
    }))
    .unwrap();
    assert_eq!(tiles.frame.len(), 3);
    assert_eq!(tiles.frame[0].slice, Some([10.0, 8.0, 14.0, 8.0]));
    assert_eq!(tiles.frame[0].window, Some([6.0, 6.0, 32.0, 26.0]));
    assert_eq!(tiles.frame[0].layer.fit, Fit::Stretch);
    assert_eq!(tiles.hover, HoverKind::Lift);
    assert_eq!(tiles.hover_amount, 3.0);
    assert_eq!(tiles.pill, PillMode::Unread);
    assert_eq!(tiles.focus, FocusPlace::Window);
    assert_eq!(tiles.selected.offset, (6.0, 0.0));
    let sticker = tiles.selected.over.as_ref().unwrap();
    assert_eq!(sticker.size, Some((14.0, 14.0)));
    assert_eq!(sticker.layer.position, (1.0, 0.0));
    assert_eq!(tiles.rail_width(), 72.0);
    assert!(tiles.summary().contains("card 44×52"));
    assert_eq!(rail(json!({ "pill": false })).unwrap().pill, PillMode::Off);
}

#[test]
fn reads_the_server_header_rule() {
    let rows = |value: Value| read_channel_rows(&value, "layout.channel_rows", &mut Vec::new());
    let read =
        rows(json!({ "server_rule": { "colour": "#A991DD", "width": 2, "style": "dotted" } }))
            .unwrap();
    let rule = read.server_rule.unwrap();
    assert_eq!(
        (rule.colour, rule.width, rule.style),
        (0xffa9_91dd, 2.0, RuleStyle::Dotted)
    );
    assert!(read.summary().contains("dotted header rule"));
    assert!(rows(json!({ "server_rule": { "colour": "#000", "style": "wavy" } })).is_err());
    assert!(rows(json!({ "server_rule": { "width": 2 } })).is_err());
    assert!(rows(json!({ "server_rule": { "colour": "#000", "width": 9 } })).is_err());
}

#[test]
fn refuses_rail_tiles_out_of_range() {
    for (value, place) in [
        (json!({ "width": 80 }), "width"),
        (json!({ "height": 20 }), "height"),
        (json!({ "tilt": 13 }), "tilt"),
        (json!({ "shape": "hexagon" }), "shape"),
        (
            json!({ "hover": "magnify", "hover_amount": 1.4 }),
            "hover_amount",
        ),
        (
            json!({ "frame": [{ "image": "a.png" }, { "image": "b.png" }, { "image": "c.png" }, { "image": "d.png" }] }),
            "frame",
        ),
        (
            json!({ "frame": { "image": "a.png", "drift": [3, 0] } }),
            "drift",
        ),
        (json!({ "selected": { "offset": [13, 0] } }), "offset"),
        (
            json!({ "frame": { "image": "a.png", "size": [40, 40], "window": [0, 0, 44, 40] } }),
            "window",
        ),
        (json!({ "label_lines": 2 }), "label_lines"),
    ] {
        let error = rail(value).unwrap_err();
        assert!(
            error.0.contains(place) || error.0.contains("rail_tiles"),
            "{place}: {}",
            error.0
        );
    }
    // A magnified tile that would reach past its slot.
    let error =
        rail(json!({ "height": 72, "hover": "magnify", "hover_amount": 1.25, "gap": 0, "pad": 0 }))
            .unwrap_err();
    assert!(error.0.contains("reaches"), "{}", error.0);
}

#[test]
fn reads_channel_rows() {
    let mut notes = Vec::new();
    let rows = read_channel_rows(
        &json!({
            "height": 30, "gap": 6, "font": "code", "weight": 700, "case": "upper", "inset": 10,
            "fit_text": true, "tilt": 1.5,
            "frame": [{ "image": "art/a.png", "slice": 12 }, { "image": "art/b.png", "slice": 12 }],
            "selected": { "frame": { "image": "art/h.png", "slice": [8, 20, 8, 20] }, "prefix": "▶", "blink_ms": 530,
                          "underline": { "colour": "#9E263B", "width": 2, "offset": 3 } },
            "separator": { "colour": "#29252A", "width": 1, "inset": [12, 12] },
            "hover": "lift", "hover_amount": 2, "hover_ms": 90,
            "meta": { "unread": "glyph", "unread_glyph": "●", "voice": "voice · {n}", "font": "code", "size": 11, "colour": "#6E6870" },
            "headers": { "font": "labels", "size": 11, "case": "lower", "text": "// {name}", "height": 34, "colour": "#D4566B", "style": "ransom" },
            "ink": { "read": "#FFFDF7C7", "unread": "#FFFDF7", "selected": "#141414", "emboss": true }
        }),
        "layout.channel_rows",
        &mut notes,
    )
    .unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(rows.frame.len(), 2);
    assert_eq!(rows.frame[0].slice, Some([12.0; 4]));
    assert_eq!(rows.hover, Some(HoverKind::Lift));
    assert_eq!(rows.hover_amount, Some(2.0));
    assert_eq!(rows.hover_ms, 90.0);
    assert_eq!(rows.meta.unread_glyph, Some(Glyph::Text("●".into())));
    assert_eq!(rows.headers.style, HeaderStyle::Ransom);
    assert_eq!(rows.ink.selected, Some(0xff14_1414));
    assert!(rows.emboss);
    assert!(matches!(rows.separator, Some(Separator::Line { width, .. }) if width == 1.0));
    for (value, place) in [
        (json!({ "height": 60 }), "height"),
        (json!({ "tilt": 5 }), "tilt"),
        (
            json!({ "hover": "magnify", "hover_amount": 1.1 }),
            "hover_amount",
        ),
        (
            json!({ "selected": { "blink_ms": 100, "prefix": ">" } }),
            "blink_ms",
        ),
        (json!({ "selected": { "prefix": "abcd" } }), "prefix"),
        (
            json!({ "meta": { "voice": "a very long voice template text here" } }),
            "voice",
        ),
    ] {
        let error = read_channel_rows(&value, "layout.channel_rows", &mut Vec::new()).unwrap_err();
        assert!(error.0.contains(place), "{place}: {}", error.0);
    }
}

#[test]
fn reads_member_rows() {
    let mut notes = Vec::new();
    let rows = read_member_rows(
        &json!({
            "height": 46, "gap": 6, "frame": { "image": "art/card.png", "slice": 32 },
            "avatar": { "size": 34, "tilt": 4, "frame": { "image": "art/bubble.png", "window": [0, 0, 34, 34] },
                        "ring": { "colour": "#3A9BEA", "width": 2, "glow": 8, "presences": ["online", "mobile"] } },
            "status": "glyph",
            "status_glyphs": { "online": { "image": "art/heart.png" }, "idle": "½" },
            "meta": { "online": "online", "listening": "listening · {detail|name}", "max_width": 140 },
            "sub": "role", "sub_text": "{role} · {activity}",
            "badge": { "text": "P{online}", "ground": "#FF7EB6", "ink": "#341E4F" },
            "headers": { "text": "{role} · {n}", "case": "upper", "height": 32 },
            "selected": { "frame": { "image": "art/sel.png" }, "over": { "image": "art/heart.png", "size": [20, 20] } },
            "title": { "font": "labels", "size": 15, "colour": "#141414" }
        }),
        "layout.member_rows",
        &mut notes,
    )
    .unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(rows.avatar.size, Some(34.0));
    assert_eq!(rows.avatar.ring.as_ref().unwrap().glow, 8.0);
    assert!(matches!(rows.status_glyphs[0], Some(Glyph::Art(_))));
    assert_eq!(rows.status_glyphs[1], Some(Glyph::Text("½".into())));
    assert_eq!(rows.meta.max_width, 140.0);
    assert!(rows.meta.is_set());
    assert_eq!(rows.badge.as_ref().unwrap().ground, 0xffff_7eb6);
    assert!(rows.selected_over.is_some());
    assert_eq!(rows.title.size, Some(15.0));
    assert_eq!(files(None, None, Some(&rows)).len(), 5);
    for (value, place) in [
        (json!({ "avatar": { "size": 10 } }), "size"),
        (json!({ "avatar": { "tilt": 9 } }), "tilt"),
        (json!({ "meta": { "max_width": 200 } }), "max_width"),
        (json!({ "status": "sparkles" }), "status"),
    ] {
        let error = read_member_rows(&value, "layout.member_rows", &mut Vec::new()).unwrap_err();
        assert!(error.0.contains(place), "{place}: {}", error.0);
    }
}

#[test]
fn a_seed_stays_the_same_for_an_id() {
    assert_eq!(seed("1400000000000000001"), seed("1400000000000000001"));
    assert_ne!(seed("a"), seed("b"));
    assert!(seed("anything at all") >= 0);
    // FNV-1a of "a", to 31 bits.
    assert_eq!(seed("a"), (0xe40c_292c_u32 & 0x7fff_ffff) as i32);
}
