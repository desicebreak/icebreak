use super::{super::ui::Kind, *};

mod a_slot_shows_so_many;

fn tree(json: &str) -> Tree {
    Tree::parse(json).unwrap()
}

fn slots() -> Slots {
    Slots::new(vec![
        PluginName {
            id: "a.one".into(),
            name: "One".into(),
        },
        PluginName {
            id: "a.two".into(),
            name: "Two".into(),
        },
    ])
}

fn row(tooltip: &str, hidden: bool) -> RowMark {
    RowMark {
        tooltip: tooltip.into(),
        hidden,
        ..RowMark::default()
    }
}

/// A row's marks are each plugin's own, a person's row apart from its
/// room's; the same mark again changes nothing, an empty one takes it
/// away, and a plugin that goes or is off here marks nothing.
#[test]
fn plugins_mark_rows_of_the_channel_list() {
    let mut slots = slots();
    assert!(!slots.marks_rows());
    let changes = slots.changes(Slot::ChannelRows);
    assert!(slots.mark_row("a.one", "r", None, Some(row("one", false))));
    assert!(!slots.mark_row("a.one", "r", None, Some(row("one", false))));
    assert!(slots.mark_row("a.two", "r", None, Some(row("two", true))));
    assert!(slots.mark_row("a.one", "r", Some("p"), Some(row("person", true))));
    assert!(slots.changes(Slot::ChannelRows) > changes);
    let tips: Vec<&str> = slots
        .row_marks("r", None)
        .map(|(_, mark)| mark.tooltip.as_str())
        .collect();
    assert_eq!(tips, ["one", "two"]);
    assert!(slots.row_hidden("r", None) && slots.row_hidden("r", Some("p")));
    assert!(!slots.row_hidden("r", Some("q")) && !slots.row_hidden("s", None));
    assert!(slots.set_off_here(&["a.two"]));
    assert!(!slots.row_hidden("r", None), "Two is off here");
    assert!(slots.set_off_here(&[]));
    assert!(slots.mark_row("a.two", "r", None, Some(RowMark::default())));
    assert!(!slots.row_hidden("r", None), "an empty mark is none");
    assert!(slots.clear_rows("a.one", Some("r")));
    assert!(!slots.marks_rows());
    assert!(!slots.clear_rows("a.one", None));
    for room in 0..ROW_MARKS {
        assert!(slots.mark_row("a.one", &room.to_string(), None, Some(row("x", false))));
    }
    assert!(
        !slots.mark_row("a.two", "past", None, Some(row("x", false))),
        "past the cap a new mark waits"
    );
    assert!(slots.forget("a.one"));
    assert!(!slots.marks_rows());
}

#[test]
fn what_a_plugin_off_here_drew_waits_and_its_settings_page_still_shows() {
    let mut slots = slots();
    let words = tree(r#"{ "rows": [{ "cells": [{ "text": "Hello" }] }] }"#);
    assert!(slots.set("a.one", Slot::Banner, words.clone()));
    assert!(slots.set("a.one", Slot::SettingsPage, words.clone()));
    assert!(slots.set("a.two", Slot::Banner, words));
    assert!(slots.set_off_here(&["a.one"]));
    assert!(!slots.set_off_here(&["a.one"]), "the same again");
    assert!(slots.is_off_here("a.one") && !slots.is_off_here("a.two"));
    let banners: Vec<usize> = slots
        .drawn(Slot::Banner)
        .map(|drawn| drawn.plugin)
        .collect();
    assert_eq!(banners, vec![1], "only Two's banner shows here");
    assert!(slots.drawn(Slot::SettingsPage).next().is_some());
    assert!(slots.set_off_here(&[]));
    assert_eq!(slots.drawn(Slot::Banner).count(), 2, "kept, and back");
    // Its decorations go and its slots stay when where it runs changes.
    assert!(slots.decorate(
        "a.one",
        "d:1",
        None,
        Hidden {
            row: true,
            ..Hidden::default()
        }
    ));
    assert!(slots.hidden("d:1").row);
    assert!(slots.forget_decorations("a.one"));
    assert!(!slots.hidden("d:1").row);
    assert_eq!(slots.drawn(Slot::Banner).count(), 2);
}

#[test]
fn a_named_part_is_found_where_it_is_drawn() {
    let mut slots = slots();
    let mut named = tree(r#"{ "rows": [{ "cells": [{ "text": "Hello" }] }] }"#);
    named.part = Some("a.one/now-playing".into());
    assert_eq!(slots.part("a.one/now-playing"), None);
    assert!(slots.set("a.one", Slot::Banner, named.clone()));
    assert_eq!(slots.part("a.one/now-playing"), Some(Slot::Banner));
    assert_eq!(slots.part("a.two/now-playing"), None);
    // The same tree under another name is a change, as the theme may draw it
    // differently.
    let mut renamed = named.clone();
    renamed.part = Some("a.one/digest".into());
    assert!(slots.set("a.one", Slot::Banner, renamed));
    assert_eq!(slots.part("a.one/now-playing"), None);
    assert!(slots.clear("a.one", Slot::Banner));
    assert_eq!(slots.part("a.one/digest"), None);
    named.part = Some("a.one/flag".into());
    assert!(slots.decorate("a.one", "m1", Some(named), Hidden::default()));
    assert_eq!(slots.part("a.one/flag"), Some(Slot::Message));
}

#[test]
fn a_slot_counts_only_real_changes() {
    let mut slots = slots();
    let hello = tree(r#"{ "rows": [{ "cells": [{ "text": "Hello" }] }] }"#);
    assert!(slots.set("a.one", Slot::Banner, hello.clone()));
    assert!(
        !slots.set("a.one", Slot::Banner, hello.clone()),
        "the same tree"
    );
    assert!(
        !slots.set("a.gone", Slot::Banner, hello.clone()),
        "not enabled"
    );
    assert!(slots.set("a.two", Slot::Banner, hello));
    assert_eq!(slots.changes(Slot::Banner), 2);
    assert_eq!(slots.changes(Slot::Toast), 0);
    let order: Vec<usize> = slots
        .drawn(Slot::Banner)
        .map(|drawn| drawn.plugin)
        .collect();
    assert_eq!(order, [0, 1]);
    assert!(slots.clear("a.one", Slot::Banner));
    assert!(!slots.clear("a.one", Slot::Banner));
    assert_eq!(slots.changes(Slot::Banner), 3);
    assert_eq!(slots.drawn(Slot::Banner).count(), 1);
}

/// A plugin turned on while the window is open draws from then on, and
/// what the others drew stays with them.
#[test]
fn a_plugin_added_later_draws_and_the_others_keep_theirs() {
    let mut slots = slots();
    let hello = tree(r#"{ "rows": [{ "cells": [{ "text": "Hello" }] }] }"#);
    assert!(slots.set("a.two", Slot::Banner, hello.clone()));
    assert!(
        !slots.set("a.three", Slot::Banner, hello.clone()),
        "not enabled yet"
    );
    assert!(slots.add_names([
        PluginName {
            id: "a.two".into(),
            name: "Two, renamed".into(),
        },
        PluginName {
            id: "a.three".into(),
            name: "Three".into(),
        },
    ]));
    assert_eq!(slots.names().len(), 3, "a known plugin isn't added twice");
    assert_eq!(slots.names()[1].name, "Two, renamed");
    assert!(slots.set("a.three", Slot::Banner, hello));
    let drawn: Vec<&str> = slots
        .drawn(Slot::Banner)
        .map(|drawn| slots.names()[drawn.plugin].id.as_str())
        .collect();
    assert_eq!(drawn, ["a.two", "a.three"]);
    assert!(!slots.add_names([PluginName {
        id: "a.one".into(),
        name: "One".into(),
    }]));
}

#[test]
fn decorations_follow_their_message_and_the_oldest_go() {
    let mut slots = slots();
    let badge = tree(r#"{ "rows": [{ "cells": [{ "kind": "badge", "text": "Link" }] }] }"#);
    assert!(slots.decorate("a.one", "m1", Some(badge.clone()), Hidden::default()));
    assert!(
        !slots.decorate("a.one", "m1", Some(badge.clone()), Hidden::default()),
        "the same"
    );
    assert!(slots.decorate("a.two", "m1", Some(badge.clone()), Hidden::default()));
    assert_eq!(slots.decorations("m1").count(), 2);
    assert_eq!(slots.take_decorated(), ["m1", "m1"]);
    assert!(slots.take_decorated().is_empty());
    assert!(slots.decorate("a.one", "m1", None, Hidden::default()));
    assert!(!slots.decorate("a.one", "m1", None, Hidden::default()));
    assert_eq!(slots.decorations("m1").count(), 1);
    for index in 0..DECORATIONS {
        slots.decorate(
            "a.one",
            &format!("x{index}"),
            Some(badge.clone()),
            Hidden::default(),
        );
    }
    assert_eq!(slots.decorations("m1").count(), 0, "the least recent went");
    assert!(slots.take_decorated().contains(&"m1".to_owned()));
}

#[test]
fn a_row_is_hidden_when_any_plugin_says_so() {
    let mut slots = slots();
    let badge = tree(r#"{ "rows": [{ "cells": [{ "kind": "badge", "text": "Link" }] }] }"#);
    assert!(slots.hidden("m1").none(), "nothing is hidden to begin with");
    assert!(!slots.hides_rows(), "and no row is hidden");
    assert!(!slots.take_hidden_changed(), "which builds nothing again");
    slots.decorate(
        "a.one",
        "m1",
        Some(badge),
        Hidden {
            row: false,
            media: true,
            blur: false,
            embeds: false,
            collapse: false,
        },
    );
    assert_eq!(
        slots.hidden("m1"),
        Hidden {
            row: false,
            media: true,
            blur: false,
            embeds: false,
            collapse: false,
        }
    );
    assert!(!slots.hides_rows(), "the row stays and its media goes");
    assert!(
        slots.take_hidden_changed(),
        "what's hidden moved, so the rows are built again"
    );
    assert!(!slots.take_hidden_changed(), "and only once");
    slots.decorate(
        "a.two",
        "m1",
        None,
        Hidden {
            row: true,
            media: false,
            blur: false,
            embeds: false,
            collapse: false,
        },
    );
    assert_eq!(
        slots.hidden("m1"),
        Hidden {
            row: true,
            media: true,
            blur: false,
            embeds: false,
            collapse: false,
        },
        "one plugin's row and another's media"
    );
    assert!(slots.hides_rows(), "now the row goes too");
    assert!(slots.hidden("m2").none(), "another row is untouched");
    // A plugin turned off takes the hide it asked for with it.
    assert!(slots.forget("a.two"));
    assert_eq!(
        slots.hidden("m1"),
        Hidden {
            row: false,
            media: true,
            blur: false,
            embeds: false,
            collapse: false,
        },
        "the other plugin still filters its media"
    );
    assert!(!slots.hides_rows());
    assert!(slots.forget("a.one"));
    assert!(
        slots.hidden("m1").none(),
        "and with the last of them the row is as it was"
    );
}

#[test]
fn an_edited_message_drops_what_was_answered_for_it() {
    let mut slots = slots();
    let badge = tree(r#"{ "rows": [{ "cells": [{ "kind": "badge", "text": "Link" }] }] }"#);
    slots.decorate("a.one", "m1", Some(badge.clone()), Hidden::default());
    slots.decorate("a.two", "m2", Some(badge.clone()), Hidden::default());
    let _ = slots.take_decorated();
    // The message was edited: what was drawn for its old text goes, and its
    // row is drawn again without it.
    assert!(slots.forget_message("m1"));
    assert_eq!(slots.decorations("m1").count(), 0);
    assert_eq!(
        slots.decorations("m2").count(),
        1,
        "another row keeps its own"
    );
    assert_eq!(slots.take_decorated(), ["m1"]);
    // The answer for the new text is one the message keeps until it's
    // edited again.
    assert!(slots.decorate("a.one", "m1", Some(badge), Hidden::default()));
    assert_eq!(slots.decorations("m1").count(), 1);
    assert!(
        !slots.forget_message("m3"),
        "a message nothing answered for changed nothing"
    );
}

#[test]
fn a_decoration_that_goes_leaves_nothing_hidden_behind() {
    let mut slots = slots();
    slots.decorate(
        "a.one",
        "m1",
        None,
        Hidden {
            row: true,
            media: true,
            blur: false,
            embeds: false,
            collapse: false,
        },
    );
    assert!(slots.hides_rows());
    // The plugin answers again with nothing: what it hid goes with what it
    // drew, and the row comes back.
    assert!(!slots.decorate("a.two", "m2", None, Hidden::default()));
    assert!(slots.decorate("a.one", "m1", None, Hidden::default()));
    assert!(slots.hidden("m1").none());
    assert!(!slots.hides_rows());
    // And the decorations the least recent ones dropped hide nothing either.
    slots.decorate(
        "a.one",
        "m1",
        None,
        Hidden {
            row: true,
            media: false,
            blur: false,
            embeds: false,
            collapse: false,
        },
    );
    let badge = tree(r#"{ "rows": [{ "cells": [{ "kind": "badge", "text": "Link" }] }] }"#);
    for index in 0..DECORATIONS {
        slots.decorate(
            "a.one",
            &format!("x{index}"),
            Some(badge.clone()),
            Hidden::default(),
        );
    }
    assert!(
        slots.hidden("m1").none(),
        "the message whose decoration went is not hidden any more"
    );
    assert!(!slots.hides_rows());
}

#[test]
fn a_slot_of_buttons_keeps_only_buttons() {
    let mut slots = slots();
    slots.set(
        "a.one",
        Slot::HoverBar,
        tree(
            r#"{ "rows": [{ "cells": [{ "text": "Words" }, { "kind": "button", "id": "pin", "text": "Keep" }] },
                              { "cells": [{ "kind": "toggle", "id": "t" }] }] }"#,
        ),
    );
    let drawn = slots.drawn(Slot::HoverBar).next().unwrap();
    assert_eq!(drawn.tree.rows.len(), 1);
    assert_eq!(drawn.tree.rows[0].cells.len(), 1);
    assert_eq!(drawn.tree.rows[0].cells[0].kind, Kind::Button);
}

/// Each new slot is named the way the window's parts will be, and a
/// button slot keeps only so many of one plugin's buttons.
#[test]
fn every_slot_has_a_name_and_a_cap() {
    for slot in Slot::ALL {
        assert_eq!(Slot::from_id(slot.id()), Some(slot));
        assert!(slot.most_plugins() > 0);
    }
    let mut slots = slots();
    let five = tree(
        r#"{ "rows": [{ "cells": [
                { "kind": "button", "id": "a", "text": "A" },
                { "kind": "text", "text": "words" },
                { "kind": "button", "id": "b", "text": "B" },
                { "kind": "button", "id": "c", "text": "C" },
                { "kind": "button", "id": "d", "text": "D" },
                { "kind": "button", "id": "e", "text": "E" }
            ] }] }"#,
    );
    for slot in [
        Slot::MenuMessage,
        Slot::MenuUser,
        Slot::VoicePanel,
        Slot::CallActions,
    ] {
        assert!(slot.buttons_only(), "{slot:?}");
        assert!(slots.set("a.one", slot, five.clone()));
        let drawn = slots.drawn(slot).next().expect("drawn");
        let cells = &drawn.tree.rows[0].cells;
        assert_eq!(cells.len(), slot.buttons_each(), "{slot:?}");
        assert!(cells.iter().all(|cell| cell.kind == Kind::Button));
    }
    assert!(!Slot::ProfileSection.buttons_only());
    assert!(!Slot::PickerTab.buttons_only());
    assert_eq!(Slot::SettingsPage.limits(), Limits::PAGE);
    assert_eq!(Slot::Toast.limits(), Limits::SMALL);
}
