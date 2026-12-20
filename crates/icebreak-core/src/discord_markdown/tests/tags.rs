//! `<…>` tags, found in the text as Discord sent it.

use crate::discord_markdown::{Tag, tags};

fn found(raw: &str) -> Vec<(&str, Tag<'_>)> {
    tags(raw)
        .into_iter()
        .map(|(range, tag)| (&raw[range], tag))
        .collect()
}

#[test]
fn every_kind_of_tag_is_found() {
    let raw = "<@1> <@!2> <@&3> <#4> <:a:5> <a:b:6> <t:1618953630:R> <t:-2177452800> \
               </cmd:7> </cmd sub:8> </cmd group sub:9> <id:customize> <123:linked-roles:4> @everyone @here";
    let kinds: Vec<Tag<'_>> = found(raw).into_iter().map(|(_, tag)| tag).collect();
    assert_eq!(
        kinds,
        [
            Tag::User("1"),
            Tag::User("2"),
            Tag::Role("3"),
            Tag::Channel("4"),
            Tag::Emoji {
                name: "a",
                id: "5",
                animated: false
            },
            Tag::Emoji {
                name: "b",
                id: "6",
                animated: true
            },
            Tag::Time {
                seconds: 1_618_953_630,
                style: Some("R")
            },
            Tag::Time {
                seconds: -2_177_452_800,
                style: None
            },
            Tag::Command {
                name: "cmd",
                id: "7"
            },
            Tag::Command {
                name: "cmd sub",
                id: "8"
            },
            Tag::Command {
                name: "cmd group sub",
                id: "9"
            },
            Tag::Navigation("customize"),
            Tag::Navigation("linked-roles:4"),
            Tag::Everyone,
            Tag::Here,
        ]
    );
}

#[test]
fn a_tag_is_where_it_was_typed() {
    let raw = "hi <@1>, see <#2>!";
    assert_eq!(tags(raw)[0].0, 3..7);
    assert_eq!(tags(raw)[1].0, 13..17);
}

#[test]
fn a_tag_in_code_or_after_a_backslash_is_none() {
    for raw in [
        "`<@123456789012345678>` `<t:1618953630>` `<:x:123456789012345678>`",
        "```\n<@1> @everyone\n```",
        "\\<@123456789012345678>",
        "\\@everyone",
        "``<@1>``",
    ] {
        assert!(tags(raw).is_empty(), "{raw:?} {:?}", tags(raw));
    }
}

#[test]
fn a_lone_backtick_covers_nothing() {
    assert_eq!(
        found("it`s a trap @everyone"),
        [("@everyone", Tag::Everyone)]
    );
    assert_eq!(found("`a` @here ``b``").len(), 1);
}

#[test]
fn tags_are_found_in_spoilers_quotes_headings_and_lists() {
    let raw = "||<@1>|| > <@2>\n> <@3>\n# <@4>\n- <@5>\n-# <@6>";
    assert_eq!(tags(raw).len(), 6);
}

#[test]
fn what_is_not_quite_a_tag_is_none() {
    for raw in [
        "<@abc>",
        "<@>",
        "<#x>",
        "<:a:x>",
        "<::5>",
        "<t:1:x>",
        "<t:>",
        "</:5>",
        "</a b c d:5>",
        "<id:other>",
        "<@ 1>",
        "<@1",
        "@everyon",
        "<3 and >",
    ] {
        assert!(tags(raw).is_empty(), "{raw:?} {:?}", tags(raw));
    }
}

#[test]
fn the_same_name_twice_is_two_tags() {
    let raw = "<:a:111111111111111111> <:a:222222222222222222>";
    let ids: Vec<&str> = tags(raw)
        .into_iter()
        .filter_map(|(_, tag)| match tag {
            Tag::Emoji { id, .. } => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["111111111111111111", "222222222222222222"]);
}
