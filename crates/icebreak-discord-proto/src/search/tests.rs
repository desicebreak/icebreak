use super::*;
use chrono::{FixedOffset, Utc};

/// A server with #general, #trip notes and two channels called trip,
/// and Bob and Carol in it; or a DM.
struct Place {
    server: bool,
}

impl Context for Place {
    fn has_channels(&self) -> bool {
        self.server
    }
    fn channels_named(&self, name: &str) -> Vec<String> {
        match name {
            "general" => vec!["11111111111111111".into()],
            "trip notes" => vec!["22222222222222222".into()],
            "trip" => vec!["33333333333333333".into(), "44444444444444444".into()],
            _ => vec![],
        }
    }
    fn person(&self, who: &Who) -> Option<String> {
        match who {
            Who::Me => Some("1".into()),
            Who::Username(name) if name.eq_ignore_ascii_case("bob") => Some("2".into()),
            Who::Tag(name, _) if name == "Carol M" => Some("3".into()),
            _ => None,
        }
    }
}

const SERVER: Place = Place { server: true };
const DM: Place = Place { server: false };

/// A Thursday afternoon.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 19, 15, 30, 0).unwrap()
}

fn params(text: &str) -> Vec<(&'static str, String)> {
    Query::parse(text, &SERVER, &now()).params()
}

fn pairs(pairs: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    pairs
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect()
}

fn day(year: i32, month: u32, day: u32) -> u64 {
    let midnight = Utc.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap();
    snowflake(u64::try_from(midnight.timestamp_millis()).unwrap())
}

#[test]
fn reads_filters_and_keeps_the_rest_as_words() {
    // The spaces between two filters are words too, which leave two
    // spaces in content, as the client sends it.
    assert_eq!(
        params("trip from:bob in:general has:image mentions:@me notes"),
        pairs(&[
            ("content", "trip  notes"),
            ("author_id", "2"),
            ("channel_id", "11111111111111111"),
            ("has", "image"),
            ("mentions", "1"),
        ])
    );
    // A space may come between a key and its answer.
    assert_eq!(params("from: bob"), pairs(&[("author_id", "2")]));
}

#[test]
fn answers_that_dont_check_out_are_words() {
    // Nobody called erin; @bob isn't a username; the box writes has:
    // and pinned: answers in small letters.
    assert_eq!(
        params("from:erin from:@bob has:Image pinned:True"),
        pairs(&[("content", "erin @bob Image True")])
    );
    assert_eq!(params("has:pictures"), pairs(&[("content", "pictures")]));
    // The same words twice count once, as the client's set of them does.
    assert_eq!(
        params("a from:bob a"),
        pairs(&[("content", "a"), ("author_id", "2")])
    );
}

#[test]
fn keys_alone_ask_nothing() {
    assert!(Query::parse("from: in: has:", &SERVER, &now()).is_empty());
    assert!(Query::parse("  ", &SERVER, &now()).is_empty());
    assert!(!Query::parse("has:link", &SERVER, &now()).is_empty());
    assert!(!asks_anything("from: has:", false));
    assert!(!asks_anything("in: ", true));
    for asks in ["from:bob", "in:general", "has:link", "in:x", "on:today"] {
        assert!(asks_anything(asks, true), "{asks}");
    }
}

#[test]
fn a_key_may_start_inside_a_word() {
    // As in the client, whose keys match anywhere: `on:` here.
    assert_eq!(
        params("person:bob https://example.com"),
        pairs(&[("content", "pers bob https://example.com")])
    );
}

#[test]
fn in_names_channels_by_name_quotes_or_id_and_only_in_servers() {
    assert_eq!(
        params(r#"in:#"trip notes" in:trip"#),
        pairs(&[
            ("channel_id", "22222222222222222"),
            ("channel_id", "33333333333333333"),
            ("channel_id", "44444444444444444"),
        ])
    );
    assert_eq!(
        params("in:12345678901234567"),
        pairs(&[("channel_id", "12345678901234567")])
    );
    assert_eq!(params("in:General"), pairs(&[("content", "General")]));
    let dm = Query::parse("in:general", &DM, &now()).params();
    assert_eq!(dm, pairs(&[("content", "in:general")]));
}

#[test]
fn people_by_id_tag_or_username() {
    assert_eq!(
        params("from:123456789012345678 mentions:Carol M#1234"),
        pairs(&[("author_id", "123456789012345678"), ("mentions", "3")])
    );
    assert_eq!(
        params("from:12345678901234567890"),
        pairs(&[("content", "12345678901234567890")])
    );
}

#[test]
fn has_and_author_type_negate_and_map_to_the_api() {
    assert_eq!(
        params("has:forward has:-link authorType:-bot authorType:webhook"),
        pairs(&[
            ("has", "snapshot"),
            ("has", "-link"),
            ("author_type", "-bot"),
            ("author_type", "webhook"),
        ])
    );
    // The longest kind that starts the word; the rest is words.
    assert_eq!(
        params("has:images"),
        pairs(&[("has", "image"), ("content", "s")])
    );
}

#[test]
fn typed_only_filters_take_any_word() {
    assert_eq!(
        params("linkFrom:youtube.com fileType:png fileName:notes.txt pinned:true"),
        pairs(&[
            ("link_hostname", "youtube.com"),
            ("attachment_extension", "png"),
            ("attachment_filename", "notes.txt"),
            ("pinned", "true"),
        ])
    );
}

#[test]
fn dates_name_days_months_years_and_this_period() {
    let between = |text: &str| {
        let params = Query::parse(text, &SERVER, &now()).params();
        let found = |name| {
            params
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| value.parse::<u64>().unwrap())
        };
        (found("min_id"), found("max_id"))
    };
    let on = |text: &str, start: u64, end: u64| {
        assert_eq!(between(text), (Some(start), Some(end)), "{text}");
    };
    on("during:2026-10-13", day(2026, 10, 13), day(2026, 10, 14));
    on("on:2026-2-3", day(2026, 2, 3), day(2026, 2, 4));
    on("on:2026-10", day(2026, 10, 1), day(2026, 10, 2));
    on("on:today", day(2026, 11, 19), day(2026, 11, 20));
    on("on:Yesterday", day(2026, 11, 18), day(2026, 11, 19));
    // The week starts on Sunday, as Discord's English client has it.
    on("on:week", day(2026, 11, 15), day(2026, 11, 22));
    on("on:monday", day(2026, 11, 16), day(2026, 11, 17));
    on("on:month", day(2026, 11, 1), day(2026, 12, 1));
    on("on:march", day(2026, 3, 1), day(2026, 4, 1));
    on("on:year", day(2026, 1, 1), day(2027, 1, 1));
    on("on:2020", day(2020, 1, 1), day(2021, 1, 1));
    // A year before Discord's is only its first day.
    on("on:2014", day(2014, 1, 1), day(2014, 1, 2));
    assert_eq!(
        between("before:2026-10-13"),
        (None, Some(day(2026, 10, 13)))
    );
    assert_eq!(between("after:2026-10-13"), (Some(day(2026, 10, 14)), None));
    // The last date says, for each end.
    assert_eq!(
        between("after:2026-01-01 before:2026-10-13 after:2026-05-05"),
        (Some(day(2026, 5, 6)), Some(day(2026, 10, 13)))
    );
    assert_eq!(between("before:2026-13-01"), (None, None));
    assert_eq!(between("before:soon"), (None, None));
}

#[test]
fn days_start_at_local_midnight() {
    let prague = FixedOffset::east_opt(3600).unwrap();
    let query = Query::parse("on:2026-10-13", &SERVER, &now().with_timezone(&prague));
    let midnight = prague.with_ymd_and_hms(2026, 10, 13, 0, 0, 0).unwrap();
    let expected = snowflake(u64::try_from(midnight.timestamp_millis()).unwrap());
    assert_eq!(query.params()[0], ("min_id", expected.to_string()));
    assert_eq!(snowflake(DISCORD_EPOCH + 1), 1 << 22);
}

#[test]
fn tokens_keep_their_place() {
    let query = Query::parse("hi from: bob", &SERVER, &now());
    let pieces: Vec<_> = query
        .tokens
        .iter()
        .map(|token| (&query.text[token.start..token.end], &token.kind))
        .collect();
    assert_eq!(
        pieces,
        [
            ("hi ", &Kind::Text),
            ("from:", &Kind::Key(Filter::From)),
            (
                " bob",
                &Kind::Answer(Filter::From, Answer::Value("author_id", "2".into()))
            ),
        ]
    );
    assert_eq!(query.filters(), 1);
}

#[test]
fn sorts_as_the_menu_does() {
    assert_eq!(
        Sort::Relevant.params(),
        [
            ("sort_by", "relevance".into()),
            ("sort_order", "desc".into())
        ]
    );
    assert_eq!(Sort::Oldest.params()[1], ("sort_order", "asc".into()));
}
