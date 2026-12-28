use std::{collections::HashMap, sync::Arc};

use super::*;
use crate::chat::{wire_edited, wire_emoji};

fn custom(text: &str, id: &str, usable: bool) -> CustomEmoji {
    CustomEmoji {
        text: text.into(),
        id: id.into(),
        animated: false,
        usable,
        picture: String::new(),
    }
}

#[test]
fn every_emoji_shows_discords_first_name_and_answers_to_every_name() {
    let mut names = 0;
    for emoji in table::all() {
        let (glyph, first) = (emoji.glyph(), emoji.name());
        assert_eq!(shortcode(glyph), format!(":{first}:"), "{glyph}");
        assert_eq!(table::by_glyph(glyph), Some(emoji), "{first}");
        for name in emoji.names() {
            assert_eq!(table::by_name(name), Some(emoji), "{name}");
            names += 1;
        }
    }
    assert_eq!(table::all().count(), 3975);
    assert_eq!(names, 6276);
    let listed: usize = (0..table::CATEGORIES)
        .map(|at| table::category(at).count())
        .sum();
    assert_eq!(listed, 1940);
}

#[test]
fn every_listed_emoji_keeps_its_favourite_name() {
    let none = HashMap::new();
    for emoji in (0..table::CATEGORIES).flat_map(table::category) {
        let name = discord_name(emoji.glyph()).unwrap();
        assert_eq!(name, emoji.name());
        assert_eq!(
            discord_key(&name, &none),
            Some((emoji.glyph().to_owned(), true))
        );
    }
}

#[test]
fn the_index_holds_positions_alone() {
    let (held, text) = table::index_bytes();
    println!("emoji index: {held} bytes beside {text} bytes of embedded text");
    assert!(held < 56 * 1024, "{held}");
}

#[test]
fn finds_emoji_by_discord_names() {
    let talk = custom(":talk:", "5", false);
    let custom = HashMap::from([("5", &talk)]);
    let key = |name| discord_key(name, &custom).map(|(key, _)| key);
    assert_eq!(key("skull_crossbones").as_deref(), Some("☠️"));
    assert_eq!(key("slight_smile").as_deref(), Some("🙂"));
    assert_eq!(key("joy").as_deref(), Some("😂"));
    assert_eq!(key("thumbsup_tone4").as_deref(), Some("👍🏾"));
    assert_eq!(key("thumbsup::skin-tone-4").as_deref(), Some("👍🏾"));
    assert_eq!(key("person_tone1_bald").as_deref(), Some("🧑🏻‍🦲"));
    assert_eq!(key("skin-tone-1").as_deref(), Some("🏻"));
    assert_eq!(key("piñata").as_deref(), Some("🪅"));
    assert_eq!(key("pinata").as_deref(), Some("🪅"));
    assert_eq!(key("Pinata"), None, "names are compared as written");
    assert_eq!(key("SMILE"), None);
    assert_eq!(key("hocho"), None, "GitHub's name, which Discord lacks");
    assert_eq!(key("thumbsup::skin-tone-6"), None);
    assert_eq!(key("6"), None, "a custom emoji not usable here");
    assert_eq!(key("no_such_emoji"), None);
    // Whether it may be used comes with a custom emoji.
    assert_eq!(discord_key("5", &custom), Some(("talk:5".into(), false)));
    // A number that's no custom emoji can be a Unicode emoji's name.
    assert_eq!(key("100").as_deref(), Some("💯"));
    assert_eq!(key("1234").as_deref(), Some("🔢"));
    assert_eq!(key("flag_fr").as_deref(), Some("🇫🇷"));
    assert_eq!(key("flag_cl").as_deref(), Some("🇨🇱"));
    assert_eq!(key("beach_umbrella").as_deref(), Some("⛱️"));
}

#[test]
fn names_an_emoji_as_discord_keeps_its_favourites() {
    let none = HashMap::new();
    for (key, name) in [
        ("☠️", "skull_crossbones"),
        ("☠", "skull_crossbones"),
        ("🙂", "slight_smile"),
        ("😂", "joy"),
        ("👍", "thumbsup"),
        ("📧", "e_mail"),
        ("🇫🇷", "flag_fr"),
        ("💯", "100"),
        ("talk:5", "5"),
    ] {
        assert_eq!(discord_name(key).as_deref(), Some(name), "{key}");
        if !key.contains(':') {
            let (found, _) = discord_key(name, &none).unwrap();
            assert_eq!(discord_name(&found).as_deref(), Some(name));
        }
    }
    // A skin tone is the emoji itself, which Discord's client stars.
    assert_eq!(discord_name("👍🏾").as_deref(), Some("thumbsup"));
    assert_eq!(discord_name("not an emoji"), None);
}

#[test]
fn suggests_emoji_for_the_name_being_typed() {
    assert_eq!(query("look :thu", 9), Some((5, "thu")));
    assert_eq!(query(":+1", 3), Some((0, "+1")));
    assert_eq!(query("(:pizza", 7), Some((1, "pizza")));
    assert_eq!(query(":piñ", ":piñ".len()), Some((0, "piñ")));
    assert_eq!(query("look :t", 7), None, "two letters at least");
    assert_eq!(query("at 10:30", 8), None, "not after a letter or digit");
    assert_eq!(query(":thumbs up", 10), None, "a space ends it");
    assert_eq!(query(":pog:", 5), None, "a closed name");

    let custom = [EmojiSet {
        id: "90".into(),
        server: "Games".into(),
        icon: None,
        emoji: vec![custom(":thunk:", "5", true)],
    }];
    let all = |_: &str| true;
    let found = suggestions("thu", &custom, all, 10);
    assert_eq!(found[0].key, "thunk:5", "a server's emoji first");
    assert_eq!(found[0].name, ":thunk:");
    assert!(
        found[1..]
            .iter()
            .any(|found| found.key == "👍" && found.name == ":thumbsup:")
    );
    assert!(found.len() <= 10);
    let first = |query| {
        let found = suggestions(query, &[], all, 10);
        (found[0].key.clone(), found[0].name.clone())
    };
    // Every name matches, and Discord's first is shown.
    assert_eq!(first("+1"), ("👍".into(), ":thumbsup:".into()));
    assert_eq!(first("satisfied"), ("😆".into(), ":laughing:".into()));
    assert_eq!(first("pinata"), ("🪅".into(), ":piñata:".into()));
    assert_eq!(first("PIZZA"), ("🍕".into(), ":pizza:".into()));
    assert_eq!(
        first("thumbsup_tone2"),
        ("👍🏼".into(), ":thumbsup_tone2:".into())
    );
    assert!(suggestions("zzzzzz", &[], all, 10).is_empty());
    assert!(
        suggestions("pizza", &[], |_| false, 10).is_empty(),
        "only what the client draws"
    );
}

#[test]
fn regional_indicators_use_discord_names_and_unicode_glyphs() {
    let custom = HashMap::new();
    for index in 0..26u8 {
        let name = format!("regional_indicator_{}", char::from(b'a' + index));
        let glyph = char::from_u32(0x1F1E6 + u32::from(index))
            .unwrap()
            .to_string();
        assert_eq!(discord_key(&name, &custom), Some((glyph.clone(), true)));
        assert_eq!(discord_name(&glyph).as_deref(), Some(name.as_str()));
        assert_eq!(unicode_glyph(&glyph), Some(glyph.as_str()));
    }
    assert_eq!(discord_key("regional_indicator_aa", &custom), None);
}

#[test]
fn names_reactions_as_discord_and_preserves_other_keys() {
    for (key, expected) in [
        ("👍", ":thumbsup:"),
        ("👍🏼", ":thumbsup_tone2:"),
        ("🎉", ":tada:"),
        ("❤", ":heart:"),
        (":talk:", ":talk:"),
        ("talk:5", "talk:5"),
    ] {
        assert_eq!(shortcode(key), expected);
    }
}

#[test]
fn tones_only_the_emoji_that_have_them() {
    assert_eq!(with_tone("👋", 3), "👋🏽");
    assert_eq!(with_tone("👋🏻", 3), "👋🏽");
    assert_eq!(with_tone("🤝", 2), "🤝🏼");
    assert_eq!(with_tone("🔥", 3), "🔥");
    assert_eq!(with_tone("👋", 0), "👋");
}

#[test]
fn sends_a_typed_name_as_its_emoji() {
    let smile = custom(":smile:", "9", true);
    let sends = |text: &str| wire_emoji(text, std::slice::from_ref(&smile));
    assert_eq!(sends("hi :tada::+1:"), "hi 🎉👍");
    assert_eq!(sends(":thumbsup::skin-tone-2: ok"), "👍🏼 ok");
    assert_eq!(sends(":thumbsup_tone2:"), "👍🏼");
    assert_eq!(sends(":v: :piñata:"), "✌️ 🪅");
    assert_eq!(
        sends(":smile:"),
        "😄",
        "Unicode's has the name, as on Discord"
    );
    assert_eq!(sends(":smile~1:"), "<:smile:9>");
    let own = [custom(":smile:", "8", false)];
    assert_eq!(
        wire_edited(":smile: :smile~1:", &own, std::slice::from_ref(&smile)),
        "<:smile:8> <:smile:9>",
        "an edited message's own emoji stays"
    );
    assert_eq!(sends(":slight_smile:"), "🙂");
    assert_eq!(wire_emoji(":smile:", &[]), "😄");
    for kept in [
        "`:tada:`",
        "```\n:tada:\n```",
        "\\:tada:",
        "<:tada:4>",
        "<a:tada:4>",
        "<t:1234:R>",
        "https://example.com/x:tada:",
        ":Tada:",
        ":no_such_emoji:",
        "10:30",
    ] {
        assert_eq!(sends(kept), kept);
    }
}

#[test]
fn the_picker_has_discords_categories_and_searches_every_name() {
    let groups = picker::groups(|_| true);
    let titles: Vec<_> = groups.iter().map(|group| group.title).collect();
    assert_eq!(
        titles,
        [
            "People",
            "Nature",
            "Food",
            "Activities",
            "Travel",
            "Objects",
            "Symbols",
            "Flags"
        ]
    );
    assert_eq!(groups.iter().map(|g| g.entries.len()).sum::<usize>(), 1940);
    assert_eq!(groups[0].entries[0].name(), "grinning");
    let found = |query| {
        groups
            .iter()
            .flat_map(|group| group.matching(query).to_vec())
            .count()
    };
    assert_eq!(found("regional_indicator_"), 26);
    for query in ["👍", "thumbsup", "+1", "pinata"] {
        assert!(found(query) > 0, "{query}");
    }
    assert!(
        groups
            .iter()
            .all(|group| Arc::ptr_eq(&group.entries, &group.matching("")))
    );
}

#[test]
fn emoji_in_a_text_are_found_whole() {
    let all = |text: &str| -> Vec<String> {
        let found = found(text).into_iter();
        found.map(|at| text[at].to_owned()).collect()
    };
    assert_eq!(all("hi 😭😭 there 👍🏽!"), ["😭", "😭", "👍🏽"]);
    assert_eq!(all("🇩🇰👨‍👩‍👧❤️"), ["🇩🇰", "👨‍👩‍👧", "❤️"]);
    assert_eq!(all("© 2026, æøå, 日本 → 1"), Vec::<String>::new());
}
