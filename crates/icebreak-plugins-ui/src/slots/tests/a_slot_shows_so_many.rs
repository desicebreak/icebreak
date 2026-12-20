use super::*;

/// A slot shows its first plugins and keeps the rest waiting, so a
/// crowd of plugins can't push Icebreak's own controls away.
#[test]
pub(super) fn a_slot_shows_so_many_plugins() {
    let names: Vec<PluginName> = (0..6)
        .map(|index| PluginName {
            id: format!("a.p{index}"),
            name: format!("P{index}"),
        })
        .collect();
    let mut slots = Slots::new(names);
    let button =
        tree(r#"{ "rows": [{ "cells": [{ "kind": "button", "id": "go", "text": "Go" }] }] }"#);
    for index in 0..6 {
        assert!(slots.set(&format!("a.p{index}"), Slot::HoverBar, button.clone()));
    }
    assert_eq!(
        slots.drawn(Slot::HoverBar).count(),
        Slot::HoverBar.most_plugins()
    );
    assert!(slots.any(Slot::HoverBar));
    assert!(!slots.any(Slot::CallActions));
    assert!(
        slots.drawn_by("a.p5", Slot::HoverBar).is_some(),
        "kept, waiting"
    );
    // One that shows goes, and the next waiting one shows.
    assert!(slots.clear("a.p0", Slot::HoverBar));
    assert!(slots.drawn(Slot::HoverBar).any(|drawn| drawn.plugin == 2));
}

#[test]
pub(super) fn each_toast_is_a_drawing_of_its_own() {
    let mut slots = slots();
    let toast = |text: &str, name: Option<&str>| {
        let mut drawn = tree(&format!(
            r#"{{ "rows": [{{ "cells": [{{ "text": "{text}" }}] }}] }}"#
        ));
        drawn.subject = name.map(str::to_owned);
        drawn
    };
    let words = |slots: &Slots| -> Vec<String> {
        slots
            .drawn(Slot::Toast)
            .map(|drawn| drawn.tree.rows[0].cells[0].text.clone())
            .collect()
    };
    assert!(slots.set("a.one", Slot::Toast, toast("first", Some("n:1"))));
    assert!(slots.set("a.one", Slot::Toast, toast("second", Some("n:2"))));
    assert!(slots.set("a.one", Slot::Toast, toast("drawn", None)));
    // A toast of the same name changes in place.
    assert!(slots.set("a.one", Slot::Toast, toast("first again", Some("n:1"))));
    assert_eq!(words(&slots), ["first again", "second", "drawn"]);
    // One goes alone; none named, all of them.
    assert!(slots.clear_for("a.one", Slot::Toast, Some("n:2")));
    assert_eq!(words(&slots), ["first again", "drawn"]);
    assert!(slots.clear_for("a.one", Slot::Toast, None));
    assert!(!slots.any(Slot::Toast));
    // A plugin keeps its last few.
    for index in 0..TOASTS_EACH + 4 {
        let name = format!("n:{index}");
        assert!(slots.set("a.one", Slot::Toast, toast("x", Some(&name))));
    }
    assert_eq!(slots.drawn(Slot::Toast).count(), TOASTS_EACH);
    assert_eq!(
        slots
            .drawn(Slot::Toast)
            .next()
            .and_then(|drawn| drawn.tree.subject.as_deref()),
        Some("n:4"),
        "the oldest went"
    );
}

#[test]
pub(super) fn a_profile_slot_keeps_one_drawing_per_person() {
    let mut slots = slots();
    let for_person = |text: &str, person: Option<&str>| {
        let mut drawn = tree(&format!(
            r#"{{ "rows": [{{ "cells": [{{ "text": "{text}" }}] }}] }}"#
        ));
        drawn.subject = person.map(str::to_owned);
        drawn
    };
    let words = |slots: &Slots, person: &str| -> Vec<String> {
        slots
            .drawn_for(Slot::ProfileSection, person)
            .iter()
            .map(|drawn| drawn.tree.rows[0].cells[0].text.clone())
            .collect()
    };
    assert!(slots.set(
        "a.one",
        Slot::ProfileSection,
        for_person("Ann's", Some("1"))
    ));
    assert!(slots.set("a.one", Slot::ProfileSection, for_person("Bo's", Some("2"))));
    assert!(slots.set("a.one", Slot::ProfileSection, for_person("anyone's", None)));
    assert_eq!(words(&slots, "1"), ["Ann's"]);
    assert_eq!(words(&slots, "2"), ["Bo's"], "not the last one drawn");
    assert_eq!(words(&slots, "3"), ["anyone's"]);
    assert!(slots.clear_for("a.one", Slot::ProfileSection, Some("2")));
    assert_eq!(words(&slots, "2"), ["anyone's"]);
    assert_eq!(words(&slots, "1"), ["Ann's"], "the others stay");
    for person in 0..40 {
        let person = person.to_string();
        slots.set(
            "a.one",
            Slot::ProfileSection,
            for_person("x", Some(&person)),
        );
    }
    let kept = slots
        .all_drawn()
        .iter()
        .filter(|drawn| drawn.tree.subject.is_some())
        .count();
    assert_eq!(kept, icebreak_plugin_api::call::SetSlot::PEOPLE);
    assert_eq!(
        words(&slots, "77"),
        ["anyone's"],
        "the one for everyone stays"
    );
}

#[test]
pub(super) fn a_badge_takes_a_look_and_an_icon_and_may_be_an_icon_alone() {
    use icebreak_plugin_api::message::BadgeLook;
    let parse = |value| Badge::parse(&value);
    let plain = parse(serde_json::json!({ "text": "3:42 PM", "tone": "muted" })).expect("a badge");
    assert_eq!(plain.look, BadgeLook::Plain, "a muted badge is words");
    let tag = parse(serde_json::json!({ "text": "MOD", "tone": "accent" })).expect("a badge");
    assert_eq!(tag.look, BadgeLook::Solid, "a coloured one is a tag");
    let tint = parse(serde_json::json!({ "text": "x", "look": "tint" })).expect("a badge");
    assert_eq!(tint.look, BadgeLook::Tint);
    let icon = parse(serde_json::json!({ "icon": "crown", "tone": "warning" })).expect("an icon");
    assert_eq!((icon.text.as_str(), icon.icon.as_str()), ("", "crown"));
    assert!(
        parse(serde_json::json!({ "icon": "no-such-icon" })).is_err(),
        "nothing to show"
    );
    assert!(parse(serde_json::json!({ "text": "x", "look": "round" })).is_err());
}

/// An icon badge carries its own tooltip and tone, and the badges after
/// it (one icon per platform); a badge after another has none after it.
#[test]
pub(super) fn a_badge_carries_a_tooltip_and_more_badges_after_it() {
    let parsed = Badge::parse(&serde_json::json!({
        "text": "", "icon": "platform-desktop", "tone": "status_online", "tooltip": "Online on Desktop",
        "also": [{ "text": "", "icon": "platform-mobile", "tone": "status_dnd", "tooltip": "Do not disturb on Mobile" }],
    }))
    .unwrap();
    assert_eq!(parsed.tooltip, "Online on Desktop");
    let all: Vec<_> = parsed
        .all()
        .map(|badge| (badge.icon.as_str(), badge.tone))
        .collect();
    assert_eq!(
        all,
        [
            ("platform-desktop", Tone::StatusOnline),
            ("platform-mobile", Tone::StatusDnd)
        ]
    );
    assert!(
        Badge::parse(&serde_json::json!({
            "icon": "platform-desktop",
            "also": [{ "icon": "globe", "also": [{ "icon": "gamepad" }] }],
        }))
        .is_err()
    );
}

#[test]
pub(super) fn a_badge_may_be_pictures_alone_and_they_are_listed_for_the_window() {
    let picture = serde_json::json!({ "images": [{ "src": "https://cdn.discordapp.com/badge-icons/a.png", "tooltip": "Staff" }] });
    let badge = Badge::parse(&picture).expect("pictures alone are a badge");
    assert_eq!(badge.images.len(), 1);
    assert!(
        Badge::parse(&serde_json::json!({ "images": [{ "src": "http://a.test/a.png" }] })).is_err()
    );
    assert!(Badge::parse(&serde_json::json!({})).is_err());
    let mut slots = slots();
    assert!(slots.badge("a.one", "p1", Some(badge)));
    let listed: Vec<&str> = slots.badge_pictures().map(|(_, src)| src).collect();
    assert_eq!(listed, ["https://cdn.discordapp.com/badge-icons/a.png"]);
}

/// A badge's Discord pictures are asked of the core's picture store with
/// the avatars on screen, and kept while a badge names them: one nothing
/// asked for never came, and drew a gap after the name.
#[test]
pub(super) fn badge_pictures_are_asked_for_and_kept_with_the_avatars() {
    let staff = "https://cdn.discordapp.com/badge-icons/staff.png";
    let nitro = "https://cdn.discordapp.com/badge-icons/nitro.png";
    let mut slots = slots();
    let author = icebreak_plugin_api::message::AuthorBadge::check_all(
        &serde_json::json!([{ "images": [{ "src": staff, "tooltip": "Discord Staff" }] }]),
    )
    .expect("a picture badge");
    assert!(slots.decorate_with(
        "a.one",
        "m1",
        None,
        Hidden::default(),
        Inline {
            author,
            ..Inline::default()
        }
    ));
    let member = Badge::parse(&serde_json::json!({ "images": [{ "src": nitro }] }))
        .expect("a picture badge");
    assert!(slots.badge("a.one", "p1", Some(member)));
    let wanted = slots.discord_pictures();
    assert!(wanted.iter().any(|url| url == staff), "{wanted:?}");
    assert!(wanted.iter().any(|url| url == nitro), "{wanted:?}");
}

/// A plugin answering again moves its entry to the back of the kept
/// lists; what a row draws stays in the plugins' order, so the badges
/// beside a name never trade places as answers come in.
#[test]
pub(super) fn answers_again_keep_the_plugins_order_on_a_row() {
    let badge = |text: &str| Badge::parse(&serde_json::json!({ "text": text })).expect("a badge");
    let note = |text: &str| Inline {
        annotation: Some(
            icebreak_plugin_api::message::Annotation::check(&serde_json::json!({ "text": text }))
                .expect("an annotation"),
        ),
        ..Inline::default()
    };
    let mut slots = slots();
    slots.decorate_with("a.one", "m1", None, Hidden::default(), note("one"));
    slots.decorate_with("a.two", "m1", None, Hidden::default(), note("two"));
    slots.badge("a.one", "p1", Some(badge("ONE")));
    slots.badge("a.two", "p1", Some(badge("TWO")));
    let mut frames = Vec::new();
    for again in ["a.one", "a.two", "a.one"] {
        let text = if again == "a.one" { "one" } else { "two" };
        slots.decorate_with(again, "m1", None, Hidden::default(), note(text));
        slots.badge(again, "p1", Some(badge(&text.to_uppercase())));
        let under: Vec<usize> = slots.decorations("m1").map(|kept| kept.plugin).collect();
        let beside: Vec<&str> = slots
            .badges("p1")
            .map(|(_, badge)| badge.text.as_str())
            .collect();
        frames.push((under, beside.join(",")));
    }
    for (under, beside) in &frames {
        assert_eq!(under, &[0, 1], "{frames:?}");
        assert_eq!(beside, "ONE,TWO", "{frames:?}");
    }
}

/// A new snapshot of the same member list asks every plugin again and
/// keeps what each said drawn until it answers.
#[test]
pub(super) fn a_refreshed_member_list_keeps_its_badges_until_answered() {
    let badge = Badge::parse(&serde_json::json!({ "text": "Mod" })).expect("a badge");
    let mut slots = slots();
    slots.badge("a.one", "p1", Some(badge.clone()));
    slots.badge("a.two", "p1", None);
    assert_eq!(slots.members_asked("p1"), 2);
    assert!(slots.members_refreshed());
    assert_eq!(slots.members_asked("p1"), 0, "both asked again");
    assert_eq!(slots.badges("p1").count(), 1, "and the badge still shows");
    assert!(!slots.badge("a.one", "p1", Some(badge)), "the same answer");
    assert_eq!(slots.badges("p1").count(), 1);
    assert!(slots.members_changed(), "another room's list");
    assert_eq!(slots.badges("p1").count(), 0);
}

#[test]
pub(super) fn a_rebadge_keeps_the_badge_and_asks_again() {
    let mut slots = slots();
    let badge = Badge {
        text: "Mod".into(),
        tone: Tone::Normal,
        colour: None,
        text_colour: None,
        look: Default::default(),
        icon: String::new(),
        images: Vec::new(),
        tooltip: String::new(),
        also: Vec::new(),
    };
    assert!(slots.badge("a.one", "p1", Some(badge.clone())));
    assert!(!slots.badge("a.two", "p1", None));
    assert_eq!(slots.members_asked("p1"), 2);
    assert!(slots.rebadge("a.one"));
    assert!(!slots.rebadge("a.nobody"));
    assert_eq!(slots.members_asked("p1"), 1, "a.one is asked again");
    assert_eq!(slots.badges("p1").count(), 1, "and its badge still shows");
    assert!(!slots.badge("a.one", "p1", Some(badge)), "the same answer");
    assert_eq!(slots.members_asked("p1"), 2);
}

#[test]
pub(super) fn a_hidden_row_leaves_a_placeholder_when_every_hider_asks_and_shows_once_clicked() {
    let hide = |collapse| Hidden {
        row: true,
        collapse,
        ..Hidden::default()
    };
    let mut slots = slots();
    assert!(slots.decorate_with("a.one", "m1", None, hide(true), Inline::default()));
    let hidden = slots.hidden("m1");
    assert!(hidden.row && hidden.collapse, "a placeholder");
    // Another plugin hides it for good: nothing is left in its place.
    assert!(slots.decorate_with("a.two", "m1", None, hide(false), Inline::default()));
    assert!(slots.hidden("m1").row && !slots.hidden("m1").collapse);
    // Only the placeholder's message can be shown.
    assert!(slots.decorate_with("a.two", "m1", None, hide(true), Inline::default()));
    slots.reveal("m1");
    assert_eq!(slots.hidden("m1"), Hidden::default(), "the message again");
    assert!(slots.hidden_changed());
}
