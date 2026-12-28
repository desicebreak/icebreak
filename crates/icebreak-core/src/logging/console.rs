//! The log as a terminal shows it: shorter than in the file, and coloured.

use std::{fmt::Write as _, io::IsTerminal};

use chrono::{DateTime, Local, TimeZone};

const DIM: &str = "\x1b[2m";
const CYAN: &str = "\x1b[36m";
const RESET: &str = "\x1b[0m";

/// Whether standard output is a terminal that shows colours. `NO_COLOR` turns
/// them off (<https://no-color.org>). An older Windows console would print the
/// codes themselves, so there it stays plain.
pub(super) fn colours() -> bool {
    cfg!(unix)
        && std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|set| set.is_empty())
        && std::env::var_os("TERM").is_none_or(|term| term != "dumb")
}

/// `text`'s lines, coloured, with their times in this computer's time zone.
pub(super) fn paint(text: &str) -> String {
    paint_in(text, &Local)
}

fn paint_in<Zone: TimeZone>(text: &str, zone: &Zone) -> String
where
    Zone::Offset: std::fmt::Display,
{
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.split_inclusive('\n') {
        let (line, end) = line
            .strip_suffix('\n')
            .map_or((line, ""), |line| (line, "\n"));
        if entry(&mut out, line, zone).is_none() && !line.is_empty() {
            // A library's own words, or a message's next line.
            let _ = write!(out, "{DIM}{line}{RESET}");
        }
        out.push_str(end);
    }
    out
}

/// Writes a line of the log's own, or nothing when `line` isn't one.
fn entry<Zone: TimeZone>(out: &mut String, line: &str, zone: &Zone) -> Option<()>
where
    Zone::Offset: std::fmt::Display,
{
    let (time, rest) = line.split_once(' ')?;
    let time = DateTime::parse_from_rfc3339(time).ok()?.with_timezone(zone);
    let (level, rest) = rest.trim_start().split_once(' ')?;
    let colour = match level {
        "ERROR" => "\x1b[1;31m",
        "WARN" => "\x1b[33m",
        "INFO" => "\x1b[32m",
        "DEBUG" => "\x1b[34m",
        "TRACE" => "\x1b[35m",
        _ => return None,
    };
    let (target, rest) = rest.split_once(": ")?;
    let target = target.strip_prefix("icebreak_").unwrap_or(target);
    let (message, fields) = rest.split_at(fields(rest));
    let _ = write!(
        out,
        "{DIM}{}{RESET} {colour}{level:<5}{RESET} {CYAN}{target}{RESET} ",
        time.format("%H:%M:%S%.3f"),
    );
    // What went wrong stands out, not only its level.
    if matches!(level, "ERROR" | "WARN") {
        let _ = write!(out, "{colour}{message}{RESET}");
    } else {
        out.push_str(message);
    }
    if !fields.is_empty() {
        let _ = write!(out, "{DIM}{fields}{RESET}");
    }
    Some(())
}

/// Where in `rest` the message ends and its ` name=value` fields start.
fn fields(rest: &str) -> usize {
    rest.match_indices(' ')
        .find(|(at, _)| {
            rest[at + 1..].split_once('=').is_some_and(|(name, _)| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'))
            })
        })
        .map_or(rest.len(), |(at, _)| at)
}

/// Whether `line` is what a graphics library says each time it's loaded and
/// all is well: VA-API's steps, and Mesa's driver for phones' chips not
/// finding one.
pub(super) fn chatter(line: &[u8]) -> bool {
    let line = line.trim_ascii_end();
    line.starts_with(b"libva info: ")
        || line.starts_with(b"MESA: ") && line.ends_with(b": failed to connect to vdrm backend")
        || line == b"MESA: error: failed to connect: No such file or directory"
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    fn painted(text: &str) -> String {
        paint_in(text, &FixedOffset::east_opt(3600).unwrap())
    }

    #[test]
    fn a_line_is_shorter_and_coloured_by_its_level() {
        assert_eq!(
            painted(
                "2026-12-28T09:42:47.500093Z  INFO icebreak_media::share: the first frame: sent after_ms=18 to=\"a b=c\"\n"
            ),
            "\x1b[2m10:42:47.500\x1b[0m \x1b[32mINFO \x1b[0m \x1b[36mmedia::share\x1b[0m \
             the first frame: sent\x1b[2m after_ms=18 to=\"a b=c\"\x1b[0m\n"
        );
        assert_eq!(
            painted("2026-12-28T09:42:47.500093Z ERROR icebreak::update: it broke"),
            "\x1b[2m10:42:47.500\x1b[0m \x1b[1;31mERROR\x1b[0m \x1b[36micebreak::update\x1b[0m \
             \x1b[1;31mit broke\x1b[0m"
        );
    }

    #[test]
    fn what_isnt_the_logs_own_keeps_its_words() {
        assert_eq!(
            painted("libva error: no driver\n\nx"),
            "\x1b[2mlibva error: no driver\x1b[0m\n\n\x1b[2mx\x1b[0m"
        );
        assert_eq!(painted(""), "");
    }

    #[test]
    fn only_what_libraries_say_when_all_is_well_is_chatter() {
        for line in [
            "libva info: va_openDriver() returns 0\n",
            "MESA: warning: failed to connect to vdrm backend\n",
            "MESA: error: failed to connect to vdrm backend\r\n",
            "MESA: error: failed to connect: No such file or directory\n",
        ] {
            assert!(chatter(line.as_bytes()), "{line}");
        }
        for line in [
            "libva error: vaGetDriverNames() failed\n",
            "MESA: error: ZINK: failed to choose pdev\n",
            "2026-12-28T09:42:47.500093Z  INFO icebreak: libva info: \n",
        ] {
            assert!(!chatter(line.as_bytes()), "{line}");
        }
    }
}
