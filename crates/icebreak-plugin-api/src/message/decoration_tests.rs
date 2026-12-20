use super::*;

/// A chip names a reaction and adds pictures from Discord or short words;
/// a wrong one is refused with the others.
#[test]
fn reaction_chips_name_a_reaction_and_hold_a_few_discord_pictures() {
    let parsed = Decoration::parse(serde_json::json!({
        "reactions": [{ "key": "\u{1f44d}", "avatars": ["https://cdn.discordapp.com/avatars/1/a.png", "emoji:12"], "text": "+3" }]
    }))
    .expect("an answer");
    let chips = ReactionChip::check_all(parsed.reactions.as_ref().unwrap()).unwrap();
    assert_eq!(chips.len(), 1);
    assert_eq!(chips[0].addresses().count(), 2);
    for wrong in [
        serde_json::json!([{ "key": "", "text": "+3" }]),
        serde_json::json!([{ "key": "x" }]),
        serde_json::json!([{ "key": "x", "avatars": ["https://example.com/a.png"] }]),
        serde_json::json!([{ "key": "x", "avatars": vec!["emoji:1"; 9] }]),
        serde_json::json!([{ "key": "x", "text": "a".repeat(25) }]),
        serde_json::json!([{ "key": "x", "text": "+1", "extra": 1 }]),
    ] {
        assert!(ReactionChip::check_all(&wrong).is_err(), "{wrong}");
    }
    let many: Vec<_> = (0..21)
        .map(|n| serde_json::json!({ "key": n.to_string(), "text": "+1" }))
        .collect();
    assert!(ReactionChip::check_all(&serde_json::json!(many)).is_err());
}

#[test]
fn author_badges_are_short_and_few() {
    let parsed =
        Decoration::parse(serde_json::json!({ "author": [{ "text": "MOD" }] })).expect("an answer");
    let badges = AuthorBadge::check_all(parsed.author.as_ref().unwrap()).unwrap();
    assert_eq!(badges[0].tone, "accent");
    for wrong in [
        serde_json::json!([{ "text": "" }]),
        serde_json::json!([{ "text": "x".repeat(25) }]),
        serde_json::json!([{ "text": "a" }, { "text": "b" }, { "text": "c" }, { "text": "d" }, { "text": "e" }]),
        serde_json::json!([{ "text": "a", "tone": "link" }]),
    ] {
        assert!(AuthorBadge::check_all(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn an_author_badge_may_be_pictures_alone() {
    let one = serde_json::json!([{ "images": [
        { "src": "https://cdn.discordapp.com/badge-icons/a.png", "tooltip": "Early Supporter" },
        { "src": "https://cdn.discordapp.com/badge-icons/b.png" }
    ] }]);
    let badges = AuthorBadge::check_all(&one).unwrap();
    assert_eq!(badges[0].images.len(), 2);
    assert_eq!(badges[0].images[0].tooltip, "Early Supporter");
    for wrong in [
        serde_json::json!([{ "images": [{ "src": "http://cdn.discordapp.com/a.png" }] }]),
        serde_json::json!([{ "images": [{ "src": "file:///etc/passwd" }] }]),
        serde_json::json!([{ "images": [{ "src": "https://x.test/a.png", "tooltip": "x".repeat(121) }] }]),
        serde_json::json!([{ "images": (0..25).map(|i| serde_json::json!({ "src": format!("https://x.test/{i}.png") })).collect::<Vec<_>>() }]),
        serde_json::json!([{ "images": [] }]),
    ] {
        assert!(AuthorBadge::check_all(&wrong).is_err(), "{wrong}");
    }
}

#[test]
fn new_marks_pictures_tips_and_emoji_check_out() {
    let marks = serde_json::json!([
        { "text": "secret", "style": "spoiler" },
        { "text": "docs", "style": "link", "url": "https://example.com/a", "tooltip": "the docs" },
        { "text": "yay", "style": "rainbow" },
    ]);
    let checked = Mark::check_all(&marks).unwrap();
    assert!(checked[2].style.moves() && !checked[0].style.moves());
    for wrong in [
        serde_json::json!([{ "text": "a", "style": "link" }]),
        serde_json::json!([{ "text": "a", "style": "link", "url": "javascript:alert(1)" }]),
        serde_json::json!([{ "text": "a", "style": "bold", "url": "https://example.com" }]),
        serde_json::json!([{ "text": "a", "style": "bold", "tooltip": "" }]),
    ] {
        assert!(Mark::check_all(&wrong).is_err(), "{wrong}");
    }
    let pictures = InlinePicture::check_all(&serde_json::json!([
        { "src": "emoji:12", "text": "France", "after": true },
        { "src": "https://cdn.discordapp.com/avatars/1/a.png", "mention": "1", "round": true },
        { "src": "https://cdn.discordapp.com/role-icons/30/i.png", "role": "30" },
    ]))
    .unwrap();
    assert_eq!(pictures[2].role, "30");
    assert_eq!(
        pictures[0].address().as_deref(),
        Some("https://cdn.discordapp.com/emojis/12.webp?size=48")
    );
    for wrong in [
        serde_json::json!([{ "src": "https://example.com/a.png", "text": "a" }]),
        serde_json::json!([{ "src": "emoji:x", "text": "a" }]),
        serde_json::json!([{ "src": "emoji:1" }]),
        serde_json::json!([{ "src": "emoji:1", "text": "a", "mention": "2" }]),
        serde_json::json!([{ "src": "emoji:1", "role": "3", "mention": "2" }]),
    ] {
        assert!(InlinePicture::check_all(&wrong).is_err(), "{wrong}");
    }
    assert!(
        LinkTip::check_all(&serde_json::json!([{ "link": "https://a.b", "text": "x" }])).is_ok()
    );
    assert!(LinkTip::check_all(&serde_json::json!([{ "text": "x" }])).is_err());
    let swaps = EmojiSwap::check_all(&serde_json::json!([
        { "emoji": "12" },
        { "emoji": ":kekw:", "with": "lol" },
        { "emoji": "\u{2764}", "with_emoji": "34" },
    ]))
    .unwrap();
    assert_eq!(swaps[0].id(), Some("12"));
    assert!(
        swaps[2]
            .replacement()
            .is_some_and(|url| url.contains("/emojis/34."))
    );
    assert!(
        EmojiSwap::check_all(
            &serde_json::json!([{ "emoji": "a", "with": "b", "with_emoji": "1" }])
        )
        .is_err()
    );
    let parsed = Decoration::parse(serde_json::json!({ "emoji": [{ "emoji": "12" }] })).unwrap();
    assert!(parsed.emoji.is_some(), "emoji alone is an answer");
}

#[test]
fn a_bare_tree_is_still_a_decoration() {
    let tree = serde_json::json!({ "rows": [{ "cells": [{ "kind": "text", "text": "hi" }] }] });
    let parsed = Decoration::parse(tree.clone()).unwrap();
    assert_eq!(parsed.tree, Some(tree));
    assert!(!parsed.hide && !parsed.hide_media);
}

#[test]
fn hiding_media_or_a_row_is_an_answer_on_its_own() {
    let parsed = Decoration::parse(serde_json::json!({ "hide_media": true })).unwrap();
    assert!(parsed.hide_media);
    let blurred = Decoration::parse(serde_json::json!({ "blur_media": true })).unwrap();
    assert!(blurred.blur_media && !blurred.hide_media);
    assert!(blurred.blur_label.is_empty(), "the spoiler's own word");
    let collapsed =
        Decoration::parse(serde_json::json!({ "hide": true, "collapse": true })).unwrap();
    assert!(collapsed.hide && collapsed.collapse && !blurred.collapse);
    let worded = Decoration::parse(serde_json::json!({
        "blur_media": true,
        "blur_label": "  NSFW\n content that goes on past twenty four characters ",
    }))
    .unwrap();
    assert_eq!(worded.blur_label, "NSFW content that goes");
    assert_eq!(parsed.tree, None);
    assert!(
        !Decoration::parse(serde_json::json!({ "hide": true }))
            .unwrap()
            .hide_media
    );
    let both = Decoration::parse(serde_json::json!({ "hide": true, "hide_media": false })).unwrap();
    assert!(both.hide && !both.hide_media);
}

#[test]
fn an_annotation_or_marks_are_an_answer_on_their_own() {
    let parsed = Decoration::parse(serde_json::json!({
        "annotation": { "text": "hello (French)" },
        "marks": [{ "text": "bonjour", "style": "highlight" }],
    }))
    .unwrap();
    assert!(parsed.tree.is_none() && !parsed.hide);
    let annotation = Annotation::check(parsed.annotation.as_ref().unwrap()).unwrap();
    assert_eq!(
        annotation.tone, "muted",
        "an annotation is muted unless it says"
    );
    let marks = Mark::check_all(parsed.marks.as_ref().unwrap()).unwrap();
    assert_eq!(marks[0].style, MarkStyle::Highlight);
}

#[test]
fn an_author_badge_may_wear_a_status_dot_s_colour() {
    for tone in ["status_online", "status_idle", "status_dnd", "danger"] {
        let badges = AuthorBadge::check_all(
            &serde_json::json!([{ "text": "", "icon": "platform-vr", "tone": tone }]),
        );
        assert!(badges.is_ok(), "{tone}: {badges:?}");
    }
    assert!(
        AuthorBadge::check_all(&serde_json::json!([{ "text": "x", "tone": "status_other" }]))
            .is_err()
    );
}

#[test]
fn an_annotation_is_one_short_line_in_a_tone_that_isn_t_icebreak_s() {
    let check = |value: serde_json::Value| Annotation::check(&value);
    assert!(check(serde_json::json!({ "text": "" })).is_err());
    assert!(check(serde_json::json!({ "text": "a\nb" })).is_err());
    assert!(check(serde_json::json!({ "text": "x".repeat(Annotation::MAX_CHARS + 1) })).is_err());
    assert!(check(serde_json::json!({ "text": "moc.elgoog\u{202E}" })).is_err());
    assert!(
        check(serde_json::json!({ "text": "ok", "tone": "danger" })).is_err(),
        "danger is Icebreak's own tone"
    );
    assert!(
        check(serde_json::json!({ "text": "ok", "author": "someone else" })).is_err(),
        "an annotation has no field that reaches the author"
    );
    assert!(check(serde_json::json!({ "text": "ok", "tone": "accent" })).is_ok());
}

#[test]
fn marks_are_capped_and_name_words_rather_than_change_them() {
    let many: Vec<serde_json::Value> = (0..=Mark::MAX_MARKS)
        .map(|_| serde_json::json!({ "text": "a", "style": "bold" }))
        .collect();
    assert!(Mark::check_all(&serde_json::Value::Array(many)).is_err());
    assert!(Mark::check_all(&serde_json::json!([{ "text": "", "style": "bold" }])).is_err());
    assert!(
        Mark::check_all(&serde_json::json!([{ "text": "a", "style": "danger" }])).is_err(),
        "no mark wears Icebreak's danger tone"
    );
    assert!(
        Mark::check_all(&serde_json::json!([{ "text": "a", "style": "bold", "replace": "b" }]))
            .is_err(),
        "a mark has no field that changes the words"
    );
}

#[test]
fn nothing_and_nonsense_are_no_answer() {
    assert!(Decoration::parse(serde_json::Value::Null).is_none());
    assert!(Decoration::parse(serde_json::json!({})).is_none());
    assert!(Decoration::parse(serde_json::json!("hello")).is_none());
    assert!(Decoration::parse(serde_json::json!({ "hide": "yes" })).is_none());
}
