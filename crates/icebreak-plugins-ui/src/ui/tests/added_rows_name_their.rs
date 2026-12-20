use super::*;

#[test]
pub(super) fn added_rows_name_their_plugin() {
    let checked = check(&manifest(
        r#"
api = 1
id = "a.b"
name = "Waver"
menus = [{ target = "user", label = "Wave", action = "wave" }]
"#,
    ));
    let (overrides, _) = derive(&[Checked::default(), checked], &BTreeMap::new());
    let overrides = overrides.unwrap();
    let id = UiOverrides::row_id(1, "wave");
    assert_eq!(id, "plugin/1/wave");
    let (plugin, action) = overrides.chosen(&id).unwrap();
    assert_eq!((plugin.name.as_str(), action), ("Waver", "wave"));
    assert!(overrides.chosen("plugin/9/wave").is_none());
    assert!(overrides.chosen("copy-id").is_none());
}

#[test]
pub(super) fn rail_items_and_header_buttons_are_checked_and_reach_their_plugin() {
    let manifest = manifest(
        r#"
api = 1
id = "com.example.t"
name = "T"
rail_items = [{ label = "Wave", action = "wave" }]
header_buttons = [{ label = "Keep", action = "keep" }, { label = "  ", action = "empty" }, { label = "Bad action", action = "no spaces" }]
"#,
    );
    let checked = check(&manifest);
    assert_eq!(
        checked.rail.len(),
        1,
        "a plugin's own surface needs no ui.modify"
    );
    assert_eq!(checked.rail[0].action, "wave");
    assert_eq!(checked.header.len(), 1);
    let refused: Vec<&str> = checked.refused.iter().map(|row| row.why.as_str()).collect();
    assert_eq!(refused.len(), 2);
    assert!(refused[0].contains("label won't show"), "{refused:?}");
    assert!(refused[1].contains("isn't a plain name"), "{refused:?}");
    // The overrides derive them with their plugin, whose id is what a click
    // reports.
    let (overrides, conflicts) = derive(&[checked], &BTreeMap::new());
    assert!(conflicts.is_empty());
    let overrides = overrides.unwrap();
    assert_eq!(overrides.rail[0].0.label, "Wave");
    assert_eq!(overrides.header[0].0.action, "keep");
    let id = UiOverrides::row_id(0, &overrides.rail[0].0.action);
    assert_eq!(overrides.chosen(&id).unwrap().1, "wave");
}

#[test]
pub(super) fn a_button_has_a_face_and_may_be_small() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "button", "id": "go", "text": "Go", "variant": "primary" },
                { "kind": "button", "id": "bin", "text": "Delete", "variant": "danger", "small": true },
                { "kind": "button", "id": "plain", "text": "Copy" }
            ] }] }"#,
    )
    .unwrap();
    let faces: Vec<_> = tree.rows[0]
        .cells
        .iter()
        .map(|cell| (cell.variant, cell.small))
        .collect();
    assert_eq!(
        faces,
        [
            (Variant::Primary, false),
            (Variant::Danger, true),
            (Variant::Secondary, false)
        ]
    );
    assert!(
        Tree::parse(
            r#"{ "rows": [{ "cells": [{ "kind": "button", "id": "x", "variant": "loud" }] }] }"#
        )
        .is_err(),
        "a face Icebreak doesn't have is refused"
    );
}

#[test]
pub(super) fn a_cell_may_sit_at_its_rows_end() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "text", "text": "Delete it?" },
                { "kind": "button", "id": "no", "text": "Cancel", "end": true },
                { "kind": "button", "id": "yes", "text": "Delete", "variant": "danger", "end": true }
            ] }] }"#,
    )
    .unwrap();
    let ends: Vec<bool> = tree.rows[0].cells.iter().map(|cell| cell.end).collect();
    assert_eq!(ends, [false, true, true]);
}

#[test]
pub(super) fn captions_and_titles_are_words() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "title", "text": "Roles" },
                { "kind": "caption", "text": "Permissions" }
            ] }] }"#,
    )
    .unwrap();
    let kinds: Vec<Kind> = tree.rows[0].cells.iter().map(|cell| cell.kind).collect();
    assert_eq!(kinds, [Kind::Title, Kind::Caption]);
    assert!(!Kind::Caption.interactive() && !Kind::Title.container());
}

#[test]
pub(super) fn a_setting_row_holds_its_controls() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "setting", "text": "Sound", "description": "Plays when it starts.",
                  "cells": [{ "kind": "toggle", "id": "sound", "checked": true }] },
                { "kind": "text", "text": "Hi", "description": "kept", "cells": [{ "kind": "text" }] }
            ] }] }"#,
    )
    .unwrap();
    let setting = &tree.rows[0].cells[0];
    assert_eq!(setting.description, "Plays when it starts.");
    assert_eq!(setting.cells.len(), 1);
    assert!(
        tree.rows[0].cells[1].cells.is_empty(),
        "only a container holds cells"
    );
    assert!(
        Tree::parse(
            r#"{ "rows": [{ "cells": [{ "kind": "setting", "cells": [{ "kind": "toggle" }] }] }] }"#
        )
        .is_err(),
        "its controls need ids"
    );
}

#[test]
pub(super) fn a_segmented_cell_is_a_control() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "segmented", "id": "size", "options": ["Small", "Large"], "value": "Large" }
            ] }] }"#,
    )
    .unwrap();
    assert_eq!(tree.rows[0].cells[0].options, ["Small", "Large"]);
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "segmented", "options": ["A"] }] }] }"#)
            .is_err(),
        "it needs an id"
    );
}

#[test]
pub(super) fn a_dropdowns_options_may_have_pictures() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "dropdown", "id": "server", "options": ["Cool", "Quiet"], "value": "Cool",
                  "icons": ["https://cdn.discordapp.com/icons/1/a.png", "javascript:alert(1)", "asset:x.png"] },
                { "kind": "input", "id": "find", "icons": ["asset:y.png"] }
            ] }] }"#,
    )
    .unwrap();
    let dropdown = &tree.rows[0].cells[0];
    assert_eq!(
        dropdown.icons,
        ["https://cdn.discordapp.com/icons/1/a.png", ""],
        "one per option, anything that isn't a picture's address cleared"
    );
    assert_eq!(
        dropdown.pictures().collect::<Vec<_>>(),
        ["https://cdn.discordapp.com/icons/1/a.png"]
    );
    assert!(
        tree.rows[0].cells[1].icons.is_empty(),
        "only a drop-down has them"
    );
}

#[test]
pub(super) fn a_lists_row_has_a_picture_words_and_actions() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "item", "src": "https://cdn.discordapp.com/icons/1/a.png", "round": true,
                  "text": "Cool server", "description": "12 members",
                  "cells": [{ "kind": "button", "id": "remove", "text": "Remove", "variant": "ghost" }] },
                { "kind": "item", "id": "pick", "src": "file:///etc/passwd", "text": "Pick me" }
            ] }] }"#,
    )
    .unwrap();
    let [row, choice] = &tree.rows[0].cells[..] else {
        panic!()
    };
    assert!(row.round && row.cells.len() == 1 && !row.pressable());
    assert_eq!(
        row.pictures().collect::<Vec<_>>(),
        ["https://cdn.discordapp.com/icons/1/a.png"]
    );
    assert!(
        choice.pressable() && choice.src.is_empty(),
        "an address that isn't a picture's is cleared"
    );
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "item", "id": "a b" }] }] }"#).is_err(),
        "a pressable row's id is plain"
    );
}

#[test]
pub(super) fn a_framed_row_keeps_a_colour_for_its_bar_and_a_cell_may_be_a_link() {
    let tree = Tree::parse(
        r##"{ "rows": [
                { "framed": true, "colour": "#5865f2", "cells": [{ "kind": "heading", "text": "Title", "tone": "link" }] },
                { "framed": true, "colour": "blurple", "cells": [{ "text": "x" }] }
            ] }"##,
    )
    .unwrap();
    assert_eq!(tree.rows[0].colour, "#5865f2");
    assert_eq!(tree.rows[0].cells[0].tone, Tone::Link);
    assert_eq!(
        tree.rows[1].colour, "",
        "a colour that isn't one is left out"
    );
}

#[test]
pub(super) fn an_empty_state_names_one_of_icebreaks_icons() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "empty", "icon": "inbox", "text": "No reminders yet", "description": "Add one from a message's menu." },
                { "kind": "empty", "icon": "rocket", "text": "Nothing" }
            ] }] }"#,
    )
    .unwrap();
    assert_eq!(tree.rows[0].cells[0].icon, "inbox");
    assert_eq!(
        tree.rows[0].cells[1].icon, "",
        "an icon Icebreak doesn't have is dropped"
    );
}

#[test]
pub(super) fn a_row_may_centre_its_cells() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "center": true, "cells": [{ "kind": "button", "id": "play", "icon": "play", "text": "Play" }] }] }"#,
    )
    .unwrap();
    assert!(tree.rows[0].center);
}

#[test]
pub(super) fn a_progress_bar_may_fill_its_row_and_be_seeked() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [
                { "kind": "progress", "id": "seek", "value": "61000", "min": 0, "max": 200000, "fill": true, "small": true }
            ] }] }"#,
    )
    .unwrap();
    let bar = &tree.rows[0].cells[0];
    assert!(bar.fill && bar.small && bar.id == "seek");
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "progress", "value": "1" }] }] }"#).is_ok(),
        "a bar without an id is only shown"
    );
}

/// A widget's id may carry `:` and `@`, so it can name a DM's room
/// (`discord:@me:123`); a space or a slash isn't an id.
#[test]
pub(super) fn an_id_may_name_a_dm() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [{ "kind": "button", "id": "open:discord:@me:123", "text": "Open" }] }] }"#,
    )
    .expect("an id with a DM's room in it");
    assert_eq!(tree.rows[0].cells[0].id, "open:discord:@me:123");
    for bad in ["open discord", "open/123", ""] {
        let text = format!(
            r#"{{ "rows": [{{ "cells": [{{ "kind": "button", "id": "{bad}", "text": "Open" }}] }}] }}"#
        );
        let refused = Tree::parse(&text).err();
        assert!(
            refused
                .as_deref()
                .is_some_and(|why| why.contains("plain id")),
            "{bad:?}: {refused:?}"
        );
    }
}

#[test]
pub(super) fn trees_are_capped() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "indent": 9, "cells": [
                { "kind": "heading", "text": "Hi", "tone": "accent" },
                { "kind": "slider", "id": "volume", "min": 5, "max": 1 },
                { "kind": "toggle", "id": "on", "checked": true }
            ] }] }"#,
    )
    .unwrap();
    assert_eq!(tree.rows[0].indent, 3);
    assert_eq!(tree.rows[0].cells[1].max, 1.0, "a backwards range resets");
    assert!(tree.rows[0].cells[2].enabled);
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "button", "text": "Go" }] }] }"#).is_err()
    );
    assert!(Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "blink" }] }] }"#).is_err());
    let many = format!(r#"{{ "rows": [{}] }}"#, vec!["{}"; 65].join(","));
    assert!(Tree::parse(&many).is_err());
    let long = format!(
        r#"{{ "rows": [{{ "cells": [{{ "text": "{}é" }}] }}] }}"#,
        "x".repeat(NODE_TEXT - 1)
    );
    let tree = Tree::parse(&long).unwrap();
    assert_eq!(
        tree.rows[0].cells[0].text.len(),
        NODE_TEXT - 1,
        "cut at a character's end"
    );
}

/// The widget set's containers, inputs and pictures parse, and each is
/// held to its caps.
#[test]
pub(super) fn the_richer_widgets_parse_and_are_capped() {
    let tree = Tree::parse_within(
        r##"{ "rows": [{ "cells": [
                { "kind": "tabs", "id": "pages", "tabs": [
                    { "label": "One", "rows": [{ "cells": [
                        { "kind": "section", "id": "more", "text": "More", "collapsed": true,
                          "rows": [{ "cells": [{ "kind": "grid", "columns": 9, "cells": [
                              { "kind": "badge", "text": "a" }, { "kind": "spinner", "text": "Loading" }
                          ] }] }] }
                    ] }] },
                    { "label": "Two" }
                ] },
                { "kind": "list", "ordered": true, "items": ["**one**", "two"] },
                { "kind": "table", "header": ["Name", "Count"], "table": [["a", "1"], ["b", "2"]] },
                { "kind": "number", "id": "n", "value": "four", "min": 0, "max": 10, "step": -1 },
                { "kind": "color", "id": "c", "value": "red" },
                { "kind": "textarea", "id": "t", "value": "two\nlines" },
                { "kind": "dropdown", "id": "d", "options": ["x", "y"], "value": "y",
                  "tooltip": "pick \u202eone" },
                { "kind": "image", "src": "asset:../secret.png" },
                { "kind": "image", "src": "asset:art/logo.webp" },
                { "kind": "icon", "src": "http://example.com/a.png" }
            ] }] }"##,
        Limits::PAGE,
    )
    .unwrap();
    let cells = &tree.rows[0].cells;
    let grid = &cells[0].tabs[0].rows[0].cells[0].rows[0].cells[0];
    assert_eq!(grid.kind, Kind::Grid);
    assert_eq!(usize::from(grid.columns), COLUMNS, "columns clamp");
    assert!(cells[0].tabs[0].rows[0].cells[0].collapsed);
    assert_eq!(cells[1].items[0], "**one**");
    assert_eq!(cells[2].table.len(), 2);
    assert!(
        cells[3].value.is_empty(),
        "a number that isn't one starts empty"
    );
    assert_eq!(cells[3].step, 0.0);
    assert!(
        cells[4].value.is_empty(),
        "a colour that isn't one starts empty"
    );
    assert_eq!(cells[5].value, "two\nlines");
    assert_eq!(cells[6].tooltip, "pick one", "no direction override");
    assert!(cells[7].src.is_empty(), "no climbing out of the package");
    assert_eq!(source(&cells[8].src), Some(Source::Asset("art/logo.webp")));
    assert!(cells[9].src.is_empty(), "only https");
    assert_eq!(
        source("https://cdn.example.com/a.png?x=1"),
        Some(Source::Web {
            url: "https://cdn.example.com/a.png?x=1",
            host: "cdn.example.com"
        })
    );
    assert!(source("https://user@evil.example/a.png").is_none());
    assert!(source("asset:a.exe").is_none());
    // Every cell is counted, the table's and list's too.
    assert_eq!(tree.cells().len(), 14);
}

/// Containers nest only so deep, a tabs cell has tabs with labels, a
/// stateful cell has an id, and a table has so many columns.
#[test]
pub(super) fn containers_are_held_to_their_rules() {
    let section = |inner: &str| {
        format!(
            r#"{{ "kind": "section", "id": "s", "text": "S", "rows": [{{ "cells": [{inner}] }}] }}"#
        )
    };
    let mut nested = r#"{ "text": "deep" }"#.to_owned();
    for _ in 0..3 {
        nested = section(&nested);
    }
    let three = format!(r#"{{ "rows": [{{ "cells": [{nested}] }}] }}"#);
    assert!(Tree::parse(&three).is_ok(), "four levels are fine");
    let four = format!(r#"{{ "rows": [{{ "cells": [{}] }}] }}"#, section(&nested));
    let refused = Tree::parse(&four).unwrap_err();
    assert!(refused.contains("nest deeper"), "{refused}");
    assert!(Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "tabs", "id": "t" }] }] }"#).is_err());
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "tabs", "id": "t", "tabs": [{ "label": " " }] }] }] }"#)
            .is_err()
    );
    assert!(
        Tree::parse(r#"{ "rows": [{ "cells": [{ "kind": "section", "text": "S" }] }] }"#).is_err(),
        "a section keeps its fold by its id"
    );
    let wide = format!(
        r#"{{ "rows": [{{ "cells": [{{ "kind": "table", "header": [{}] }}] }}] }}"#,
        ["\"x\""; COLUMNS + 1].join(",")
    );
    assert!(Tree::parse_within(&wide, Limits::PAGE).is_err());
    // A list's items count: 70 of them are over a small slot's 64 but
    // fit a page.
    let long = format!(
        r#"{{ "rows": [{{ "cells": [{{ "kind": "list", "items": [{}] }}] }}] }}"#,
        ["\"x\""; 70].join(",")
    );
    assert!(Tree::parse(&long).is_err());
    assert!(Tree::parse_within(&long, Limits::PAGE).is_ok());
    // A cell only holds what its kind draws.
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [{ "kind": "text", "text": "t", "items": ["a"], "rows": [{}] }] }] }"#,
    )
    .unwrap();
    assert!(tree.rows[0].cells[0].items.is_empty());
    assert!(tree.rows[0].cells[0].rows.is_empty());
}

/// A text cell's custom emoji markup names pictures the window fetches
/// with the cell's own, and draws in the words' place.
#[test]
pub(super) fn a_text_cells_custom_emoji_are_pictures_of_the_tree() {
    let tree = Tree::parse(
        r#"{ "rows": [{ "cells": [{ "kind": "text", "text": "hi <:kek:123> and <a:wave:456> <:kek:123> <:bad:x>" }] }] }"#,
    )
    .expect("a tree");
    let cell = &tree.rows[0].cells[0];
    let pictures: Vec<&str> = cell.pictures().collect();
    assert_eq!(
        pictures,
        [
            "https://cdn.discordapp.com/emojis/123.png",
            "https://cdn.discordapp.com/emojis/456.gif",
        ]
    );
    let found = emoji_markup(&cell.text);
    assert_eq!(found.len(), 3);
    assert_eq!(&cell.text[found[0].range.clone()], "<:kek:123>");
    assert_eq!(found[1].name, "wave");
    assert!(emoji_markup("plain <b> words").is_empty());
}
