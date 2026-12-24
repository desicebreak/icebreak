//! Web addresses in message text: which ones a click opens, where they end,
//! and what to take out of them.
use std::borrow::Cow;
use std::ops::Range;

/// What a masked link leads to instead of its address: a click asks before
/// opening the address that follows.
pub const LEAVE: &str = "icebreak:leave/";

/// [`LEAVE`] for a masked link whose text shows another site: the domain
/// the text shows, then `/` and the address. The question before leaving
/// says so.
pub const LEAVE_AS: &str = "icebreak:leave-as/";

/// Strips an ASCII case-insensitive `https://` or `http://` prefix.
fn strip_scheme(link: &str) -> Option<&str> {
    ["https://", "http://"].into_iter().find_map(|scheme| {
        let head = link.get(..scheme.len())?;
        head.eq_ignore_ascii_case(scheme)
            .then(|| &link[scheme.len()..])
    })
}

/// Whether a link's text is its address, with or without the scheme or a
/// trailing slash.
pub(crate) fn shows(text: &str, dest: &str) -> bool {
    fn bare(link: &str) -> &str {
        let link = link.trim().trim_end_matches('/');
        strip_scheme(link).unwrap_or(link)
    }
    bare(text).eq_ignore_ascii_case(bare(dest))
}

/// The address a masked link goes to, when it is one Icebreak opens: the
/// window leads such a link to [`LEAVE`] and its address.
pub fn masked(link: &str) -> Option<&str> {
    let address = match link.strip_prefix(LEAVE_AS) {
        Some(rest) => rest.split_once('/')?.1,
        None => link.strip_prefix(LEAVE)?,
    };
    openable(address).then_some(address)
}

/// The domain the text of a masked link shows, when it isn't the one the
/// link goes to.
pub fn masked_shown(link: &str) -> Option<&str> {
    let shown = link.strip_prefix(LEAVE_AS)?.split_once('/')?.0;
    masked(link).map(|_| shown)
}

/// A web address's host, as `example.com` in `https://user@example.com:8/a`.
pub fn host(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    // Without its port; an IPv6 address keeps its brackets and colons.
    match host.rsplit_once(':') {
        Some((name, port))
            if port.bytes().all(|byte| byte.is_ascii_digit())
                && (!name.starts_with('[') || name.ends_with(']')) =>
        {
            name
        }
        _ => host,
    }
}

/// Whether Icebreak opens a clicked link: only web pages, never local files or
/// other programs. A name and password before the host, as in
/// `https://discord.com@evil.example`, and invisible or direction-changing
/// characters only serve to make a link look like it goes somewhere else.
pub fn openable(link: &str) -> bool {
    let Some(rest) = strip_scheme(link) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !authority.is_empty()
        && !authority.contains('@')
        && !link.chars().any(|c| c.is_control() || hidden(c))
}

/// Unicode's format characters that matter in a link: zero-width ones,
/// and those that change the direction text reads in.
pub fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// `text` with the tracking parameters taken out of its web addresses:
/// those that only tell a site or an advertiser who shared a link and
/// where it was clicked. The rest of each address stays as typed.
pub fn without_tracking(text: &str) -> Cow<'_, str> {
    let mut clean = String::new();
    let mut copied = 0;
    for range in addresses(text) {
        let Some(link) = untracked(&text[range.clone()]) else {
            continue;
        };
        clean.push_str(&text[copied..range.start]);
        clean.push_str(&link);
        copied = range.end;
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    clean.push_str(&text[copied..]);
    Cow::Owned(clean)
}

/// `link` without its tracking parameters, or `None` when it has none.
fn untracked(link: &str) -> Option<String> {
    let (address, fragment) = match link.split_once('#') {
        Some((address, fragment)) => (address, Some(fragment)),
        None => (link, None),
    };
    let (base, query) = address.split_once('?')?;
    let raw_host = host(link);
    let host = if raw_host
        .get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case("www."))
    {
        &raw_host[4..]
    } else {
        raw_host
    };
    let shared = shared_tracking_params(host);
    let is_tracking = |parameter: &str| {
        let name = parameter.split('=').next().unwrap_or_default();
        tracks(shared, name)
    };
    if !query.split('&').any(is_tracking) {
        return None;
    }
    let mut clean = String::with_capacity(link.len());
    clean.push_str(base);
    let mut first = true;
    for parameter in query.split('&') {
        if is_tracking(parameter) {
            continue;
        }
        clean.push(if first { '?' } else { '&' });
        clean.push_str(parameter);
        first = false;
    }
    if let Some(fragment) = fragment {
        clean.push('#');
        clean.push_str(fragment);
    }
    Some(clean)
}

/// Site-specific share/tracking query parameters for `host` (without `www.`).
fn shared_tracking_params(host: &str) -> &'static [&'static str] {
    const TABLE: &[(&str, &[&str])] = &[
        ("youtube.com", &["si"]),
        ("m.youtube.com", &["si"]),
        ("music.youtube.com", &["si"]),
        ("youtu.be", &["si"]),
        ("open.spotify.com", &["si"]),
        ("instagram.com", &["igsh"]),
        ("twitter.com", &["s", "t", "ref_src"]),
        ("x.com", &["s", "t", "ref_src"]),
        ("reddit.com", &["share_id", "utm_name"]),
        ("old.reddit.com", &["share_id", "utm_name"]),
    ];
    TABLE
        .iter()
        .find(|(domain, _)| domain.eq_ignore_ascii_case(host))
        .map_or(&[], |(_, params)| params)
}

/// Whether a query parameter named `name` only tracks: the campaign tags any
/// site gets, the click ids ad networks add, and the site's `shared` ids.
fn tracks(shared: &[&str], name: &str) -> bool {
    const ANYWHERE: &[&str] = &[
        "fbclid",
        "gclid",
        "dclid",
        "gbraid",
        "wbraid",
        "msclkid",
        "yclid",
        "twclid",
        "ttclid",
        "li_fat_id",
        "mc_cid",
        "mc_eid",
        "_hsenc",
        "_hsmi",
        "mkt_tok",
        "igshid",
    ];
    name.get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case("utm_"))
        || ANYWHERE
            .iter()
            .any(|param| param.eq_ignore_ascii_case(name))
        || shared.iter().any(|param| param.eq_ignore_ascii_case(name))
}
/// Byte ranges of `http://` and `https://` addresses, without the
/// punctuation that usually follows one in a sentence.
pub fn addresses(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..]
        .bytes()
        .position(|byte| byte == b'h' || byte == b'H')
    {
        let start = from + offset;
        let in_word = text[..start]
            .chars()
            .next_back()
            .is_some_and(|before| before.is_alphanumeric());
        match address_end(text, start).filter(|_| !in_word) {
            Some(end) => {
                found.push(start..end);
                from = end;
            }
            None => from = start + 1,
        }
    }
    found
}

/// Where the `http://` or `https://` address that starts at `start` ends,
/// without the punctuation that usually follows one in a sentence; none
/// when there is no address there.
pub fn address_end(text: &str, start: usize) -> Option<usize> {
    let rest = text.get(start..)?;
    let scheme = ["https://", "http://"].into_iter().find(|scheme| {
        rest.get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    })?;
    let length = rest
        .find(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"'))
        .unwrap_or(rest.len());
    let mut end = start + length;
    // Counted once and kept as the end moves back: counting again for
    // each character let a run of brackets take seconds.
    let count = |wanted: u8| {
        text.as_bytes()[start..end]
            .iter()
            .filter(|&&byte| byte == wanted)
            .count()
    };
    let (mut parentheses, mut brackets) = ((count(b'('), count(b')')), (count(b'['), count(b']')));
    while let Some(last) = text[start..end].chars().next_back() {
        if matches!(
            last,
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*' | '~' | '|'
        ) || (last == ')' && parentheses.0 < parentheses.1)
            || (last == ']' && brackets.0 < brackets.1)
        {
            match last {
                ')' => parentheses.1 -= 1,
                ']' => brackets.1 -= 1,
                _ => {}
            }
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    (end > start + scheme.len()).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_tracking_out_of_links_and_leaves_the_rest() {
        assert_eq!(
            without_tracking(
                "look https://example.com/a?id=4&utm_source=x&UTM_medium=y#top and https://youtu.be/abc?si=Q1&t=30."
            ),
            "look https://example.com/a?id=4#top and https://youtu.be/abc?t=30."
        );
        assert_eq!(
            without_tracking("(https://x.com/a/status/1?s=20&t=abc)"),
            "(https://x.com/a/status/1)"
        );
        // Another site's `si` or `t` may mean something.
        let kept = "https://example.org/?si=1&t=2 and https://example.org/plain";
        assert!(matches!(without_tracking(kept), Cow::Borrowed(text) if text == kept));
    }

    #[test]
    fn finds_addresses_but_not_in_words() {
        let text = "see https://example.com/a_b?c=1. and (http://x.org/wiki/A_(b))!";
        let found: Vec<&str> = addresses(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(
            found,
            ["https://example.com/a_b?c=1", "http://x.org/wiki/A_(b)"]
        );
        assert!(addresses("https:// xhttps://no.example").is_empty());
        assert_eq!(addresses("HTTPS://UP.example").len(), 1);
    }

    #[test]
    fn says_whether_a_link_shows_its_address() {
        assert!(shows("https://a.example/", "https://a.example"));
        assert!(shows("a.example", "https://A.example/"));
        assert!(!shows("discord.com", "https://evil.example/a%20b"));
        assert_eq!(
            masked("icebreak:leave/https://evil.example/a%20b"),
            Some("https://evil.example/a%20b")
        );
        assert_eq!(masked("icebreak:leave/javascript:alert(1)"), None);
        assert_eq!(host("https://evil.example:8080/x?y#z"), "evil.example");
        assert_eq!(host("https://[::1]:8/x"), "[::1]");
    }

    #[test]
    fn opens_only_web_pages() {
        assert!(openable("https://example.com"));
        assert!(openable("HTTP://example.com"));
        assert!(!openable("file:///etc/passwd"));
        assert!(!openable("javascript:alert(1)"));
        assert!(!openable("https://"));
        assert!(!openable("https://discord.com@evil.example/"));
        assert!(!openable("https://evil.example/\u{202e}moc.drocsid"));
        assert!(!openable("https://disc\u{200b}ord.com"));
        assert!(openable("https://example.com/a@b?c=@d#@e"));
    }

    #[test]
    fn trims_long_bracket_runs_quickly() {
        let text = format!("http://a{}", ")".repeat(100_000));
        let started = std::time::Instant::now();
        assert_eq!(addresses(&text).len(), 1);
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }
}
