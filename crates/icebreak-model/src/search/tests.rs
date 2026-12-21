use super::*;
use chrono::{FixedOffset, TimeZone, Utc};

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

/// A Thursday afternoon.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 19, 15, 30, 0).unwrap()
}

fn midnight(year: i32, month: u32, day: u32) -> u64 {
    let midnight = Utc.with_ymd_and_hms(year, month, day, 0, 0, 0).unwrap();
    u64::try_from(midnight.timestamp_millis()).unwrap()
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
fn dates_are_the_periods_starts_in_milliseconds() {
    let dates = |text: &str| {
        let query = Query::parse(text, &SERVER, &now());
        match &query.tokens.last().unwrap().kind {
            Kind::Answer(_, answer) => answer.clone(),
            kind => panic!("{text}: {kind:?}"),
        }
    };
    let between = |min, max| Answer::Dates { min, max };
    assert_eq!(
        dates("on:2026-10-13"),
        between(Some(midnight(2026, 10, 13)), Some(midnight(2026, 10, 14)))
    );
    assert_eq!(
        dates("before:month"),
        between(None, Some(midnight(2026, 11, 1)))
    );
    assert_eq!(
        dates("after:2026"),
        between(Some(midnight(2027, 1, 1)), None)
    );
    // A year before Discord's is only its first day, read as it's written.
    assert_eq!(
        dates("on:2014"),
        between(Some(midnight(2014, 1, 1)), Some(midnight(2014, 1, 2)))
    );
    let prague = FixedOffset::east_opt(3600).unwrap();
    let local = Query::parse("on:2026-10-13", &SERVER, &now().with_timezone(&prague));
    let start = prague.with_ymd_and_hms(2026, 10, 13, 0, 0, 0).unwrap();
    assert_eq!(
        local.tokens[1].kind,
        Kind::Answer(
            Filter::During,
            between(
                Some(u64::try_from(start.timestamp_millis()).unwrap()),
                Some(u64::try_from(start.timestamp_millis()).unwrap() + 86_400_000)
            )
        )
    );
}
