//! The diagnostics' rows: whether memory is short, and what was given back.

use icebreak_text::i18n::{fill, later};

use crate::{Source, Status};

/// How the rows' words are said: the window's `tr`, or the words as written.
pub type Words = fn(&'static str) -> &'static str;

fn source(source: Source, words: Words) -> &'static str {
    words(match source {
        Source::Stalls => later("programs are waiting for memory"),
        Source::LowMemory => later("the system is low on memory"),
        Source::VideoMemory => later("the graphics card's memory is full"),
        Source::System => later("the system warned"),
        Source::Test => later("forced by a test"),
    })
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

/// The rows for `status`. A row whose value nothing gave isn't listed.
pub fn rows(status: &Status, words: Words) -> Vec<(&'static str, String)> {
    let now = status.short.map_or_else(
        || words(later("Not short")).to_owned(),
        |(why, for_how_long)| {
            fill(
                words(later("Short for {0} s: {1}")),
                &[&for_how_long.as_secs(), &source(why, words)],
            )
        },
    );
    let mut rows = vec![(words(later("Memory:")), now)];
    if status.times == 0 {
        return rows;
    }
    rows.push((words(later("Times short:")), status.times.to_string()));
    let given = status.given;
    if given.pictures > 0 {
        rows.push((
            words(later("Pictures let go:")),
            format!("{} ({})", given.pictures, megabytes(given.picture_bytes)),
        ));
    }
    if given.preview_bytes > 0 {
        rows.push((
            words(later("Spare previews let go:")),
            megabytes(given.preview_bytes),
        ));
    }
    if given.heap_bytes > 0 {
        rows.push((
            words(later("Free heap given back:")),
            megabytes(given.heap_bytes),
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::Given;

    fn english(text: &'static str) -> &'static str {
        text
    }

    #[test]
    fn says_the_state_and_what_was_given_back() {
        assert_eq!(
            rows(&Status::default(), english),
            [("Memory:", "Not short".to_owned())]
        );
        let status = Status {
            short: Some((Source::Stalls, Duration::from_secs(12))),
            times: 2,
            given: Given {
                pictures: 38,
                picture_bytes: 2_400_000,
                preview_bytes: 6_100_000,
                heap_bytes: 0,
            },
        };
        assert_eq!(
            rows(&status, english),
            [
                (
                    "Memory:",
                    "Short for 12 s: programs are waiting for memory".to_owned()
                ),
                ("Times short:", "2".to_owned()),
                ("Pictures let go:", "38 (2.4 MB)".to_owned()),
                ("Spare previews let go:", "6.1 MB".to_owned()),
            ]
        );
    }
}
