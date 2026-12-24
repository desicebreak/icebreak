//! Where a web link really goes, for the tooltip over it and the question
//! before leaving: its host as the network will see it (an internationalised
//! name in punycode), whether its alphabets are mixed, its registrable
//! domain, and whether the text of a masked link shows another site's.
//!
//! Addresses are parsed by `url`, which turns a host to punycode through
//! `idna`; registrable domains come from the Public Suffix List that `psl`
//! compiles in, and scripts from the Unicode tables `idna` already carries.

use std::net::Ipv4Addr;

use icu_properties::{CodePointMapData, props::Script};
use url::{Host, Url};

/// What a web address leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    /// The host as the network sees it: lower case, an internationalised
    /// name as punycode (`xn--e1awd7f.com`), without a trailing dot, and an
    /// IPv6 address in brackets.
    pub host: String,
    /// The host in Unicode, when it has internationalised labels and each
    /// label keeps to one alphabet. Left out for a mixed host, which only
    /// ever shows as punycode.
    pub unicode: Option<String>,
    /// A label mixes alphabets, such as Cyrillic "а" among Latin letters:
    /// the usual way to imitate another site.
    pub mixed_script: bool,
    /// The domain a person or company registered, `example.co.uk` for
    /// `www.example.co.uk`; or the address itself for an IP address. `None`
    /// for a name with no registrable part, such as `localhost`.
    pub registrable: Option<String>,
}

/// A masked link whose text names another site than its address does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    /// The registrable domain (or IP address) the text shows.
    pub shown: String,
    /// The one the address leads to.
    pub actual: String,
}

/// Where `link` goes, or `None` when it isn't an address with a host.
pub fn destination(link: &str) -> Option<Destination> {
    let url = Url::parse(link.trim()).ok()?;
    destination_of(&url)
}

fn destination_of(url: &Url) -> Option<Destination> {
    let (host, registrable, mixed_script, unicode) = match url.host()? {
        Host::Domain(name) => {
            let host = name.trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty() {
                return None;
            }
            let registrable = registrable(&host);
            let (mixed, unicode) = if host.is_ascii() && !host.contains("xn--") {
                (false, None)
            } else {
                let (unicode, result) = idna::domain_to_unicode(&host);
                // A name `idna` can't decode back is odd enough to flag.
                let mixed = result.is_err() || unicode.split('.').any(mixes_alphabets);
                let unicode = (!mixed && unicode != host).then_some(unicode);
                (mixed, unicode)
            };
            (host, registrable, mixed, unicode)
        }
        Host::Ipv4(address) => (address.to_string(), Some(address.to_string()), false, None),
        Host::Ipv6(address) => {
            let host = format!("[{address}]");
            (host.clone(), Some(host), false, None)
        }
    };
    Some(Destination {
        host,
        unicode,
        mixed_script,
        registrable,
    })
}

/// `host`'s registrable domain by the Public Suffix List; none for a suffix
/// alone or a name without one.
fn registrable(host: &str) -> Option<String> {
    let domain = psl::domain(host.as_bytes())?;
    std::str::from_utf8(domain.as_bytes())
        .ok()
        .map(str::to_owned)
}

/// Whether one label of a host in Unicode uses more than one alphabet.
/// Digits and hyphens belong to every alphabet. Chinese, Japanese and Korean
/// writing count as one, and as the only one that may mix with Latin letters,
/// as in Unicode's "highly restrictive" profile (UTS 39).
fn mixes_alphabets(label: &str) -> bool {
    if label.is_ascii() {
        return false;
    }
    let scripts = CodePointMapData::<Script>::new();
    let mut first = None;
    let mut second = None;
    for character in label.chars() {
        let script = match scripts.get(character) {
            Script::Common | Script::Inherited | Script::Unknown => continue,
            Script::Hiragana | Script::Katakana | Script::Bopomofo | Script::Hangul => Script::Han,
            script => script,
        };
        if first.is_none() {
            first = Some(script);
        } else if first == Some(script) {
            continue;
        } else if second.is_none() {
            second = Some(script);
        } else if second != Some(script) {
            return true;
        }
    }
    match (first, second) {
        (Some(first), Some(second)) => !matches!(
            (first, second),
            (Script::Latin, Script::Han) | (Script::Han, Script::Latin)
        ),
        _ => false,
    }
}

/// How `destination` compares: its registrable domain, or its host.
fn identity(destination: &Destination) -> &str {
    destination
        .registrable
        .as_deref()
        .unwrap_or(&destination.host)
}

/// The site a link's text shows, when all of it reads as an address or a
/// domain (`paypal.com`, `www.paypal.com/login`, `https://paypal.com`),
/// and not as words that mention one.
fn shown_by(text: &str) -> Option<Destination> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let typed_scheme = lower.starts_with("https://") || lower.starts_with("http://");
    if !typed_scheme && lower.contains("://") {
        return None;
    }
    let url = if typed_scheme {
        Url::parse(text).ok()?
    } else {
        Url::parse(&format!("https://{text}")).ok()?
    };
    // `https://paypal.com@evil.example` shows paypal.com to the eye.
    let username = url.username();
    if !username.is_empty()
        && let Some(shown) = shown_by(username).filter(|_| username.contains('.'))
    {
        return Some(shown);
    }
    let shown = destination_of(&url)?;
    if typed_scheme {
        return Some(shown);
    }
    // Without a scheme only a name with a part before a suffix the list knows
    // reads as a domain (`file.txt`, `click` and `1.2.3` don't), and a number
    // only as the four parts of an IPv4 address, as the URL parser reads
    // `1.2` as 1.0.0.2.
    match url.host()? {
        Host::Domain(name) => (shown.registrable.is_some()
            && psl::suffix(name.trim_end_matches('.').as_bytes())
                .is_some_and(|suffix| suffix.is_known()))
        .then_some(shown),
        Host::Ipv4(_) => typed_host(text)
            .parse::<Ipv4Addr>()
            .is_ok()
            .then_some(shown),
        Host::Ipv6(_) => Some(shown),
    }
}

/// The host as typed in `text`, `1.2` where the URL parser would say
/// `1.0.0.2`: after any name and password, and before the port and the path.
fn typed_host(text: &str) -> &str {
    let authority = text.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    match host.rsplit_once(':') {
        Some((name, port)) if !port.contains(']') => name,
        _ => host,
    }
}

/// Whether a masked link, `[text](link)`, shows one site and goes to
/// another: the text reads as an address or a domain whose registrable
/// domain isn't the address's. `www.` and other subdomains, ports, paths and
/// a trailing dot make no difference.
pub fn mismatch(text: &str, link: &str) -> Option<Mismatch> {
    let actual = destination(link)?;
    let shown = shown_by(text)?;
    let (shown, actual) = (identity(&shown), identity(&actual));
    (shown != actual).then(|| Mismatch {
        shown: shown.to_owned(),
        actual: actual.to_owned(),
    })
}

/// `link` cut to at most `max` characters for a tooltip, with … where it was
/// cut. The scheme goes, as the host above it says the rest.
pub fn shorten(link: &str, max: usize) -> String {
    let link = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"))
        .unwrap_or(link);
    match link.char_indices().nth(max) {
        Some((cut, _)) if max > 0 => {
            let mut short = link[..cut].to_owned();
            short.pop();
            short.push('…');
            short
        }
        _ => link.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(link: &str) -> String {
        destination(link).expect(link).host
    }

    fn registrable_of(link: &str) -> Option<String> {
        destination(link).expect(link).registrable
    }

    #[test]
    fn the_host_is_the_one_the_network_sees() {
        assert_eq!(host("https://Example.COM:8443/a?b#c"), "example.com");
        assert_eq!(host("https://example.com./x"), "example.com");
        // Everything before the @ is a name and password, not the site.
        assert_eq!(host("https://paypal.com@evil.xyz/login"), "evil.xyz");
        assert_eq!(host("https://paypal.com:x@evil.xyz"), "evil.xyz");
        assert_eq!(host("http://[::1]:8080/x"), "[::1]");
        assert_eq!(host("http://192.168.0.1/"), "192.168.0.1");
        assert_eq!(host("http://0x7f.1/"), "127.0.0.1");
        assert!(destination("mailto:a@b.example").is_none());
        assert!(destination("https://").is_none());
        assert!(destination("not a link").is_none());
    }

    #[test]
    fn the_registrable_domain_is_not_the_host() {
        assert_eq!(
            registrable_of("https://www.example.com").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            registrable_of("https://a.b.example.co.uk/x").as_deref(),
            Some("example.co.uk")
        );
        // A private suffix: each user's page is its own site.
        assert_eq!(
            registrable_of("https://alice.github.io").as_deref(),
            Some("alice.github.io")
        );
        assert_eq!(
            registrable_of("https://[2001:db8::1]/").as_deref(),
            Some("[2001:db8::1]")
        );
        assert_eq!(
            registrable_of("http://10.0.0.1").as_deref(),
            Some("10.0.0.1")
        );
        assert_eq!(registrable_of("http://localhost:3000"), None);
    }

    #[test]
    fn an_internationalised_host_shows_as_punycode() {
        let single = destination("https://пример.рф/").unwrap();
        assert_eq!(single.host, "xn--e1afmkfd.xn--p1ai");
        assert_eq!(single.unicode.as_deref(), Some("пример.рф"));
        assert!(!single.mixed_script);
        let accents = destination("https://café.example").unwrap();
        assert_eq!(accents.host, "xn--caf-dma.example");
        assert_eq!(accents.unicode.as_deref(), Some("café.example"));
        // Plain ASCII has nothing to add.
        assert_eq!(destination("https://example.com").unwrap().unicode, None);
    }

    #[test]
    fn mixed_alphabets_are_flagged_and_never_shown_as_unicode() {
        // The Cyrillic "а" (U+0430) among Latin letters.
        let spoof = destination("https://p\u{430}ypal.com/").unwrap();
        assert!(spoof.mixed_script);
        assert_eq!(spoof.unicode, None);
        assert!(spoof.host.starts_with("xn--"));
        // Greek among Latin, in a later label.
        assert!(
            destination("https://www.\u{3b1}pple.example")
                .unwrap()
                .mixed_script
        );
        // A Cyrillic name under a Latin suffix is two labels of one alphabet each.
        assert!(!destination("https://пример.com").unwrap().mixed_script);
        // Digits and hyphens belong to every alphabet.
        assert!(!destination("https://пример-2.рф").unwrap().mixed_script);
        // Latin with Japanese is an ordinary mix; Cyrillic with Japanese is not.
        assert!(
            !destination("https://shop日本.example")
                .unwrap()
                .mixed_script
        );
        assert!(
            destination("https://\u{43f}日本.example")
                .unwrap()
                .mixed_script
        );
        assert!(!destination("https://example.com").unwrap().mixed_script);
    }

    #[test]
    fn text_that_shows_another_site_is_a_mismatch() {
        let found = mismatch("paypal.com", "https://evil.xyz/login").unwrap();
        assert_eq!(found.shown, "paypal.com");
        assert_eq!(found.actual, "evil.xyz");
        for text in [
            "https://paypal.com",
            "https://www.paypal.com/signin?x=1",
            "www.paypal.com",
            "PAYPAL.COM",
            "paypal.com:443",
            "paypal.com.",
            "paypal.com@evil.xyz",
            "https://paypal.com@evil.xyz",
            "paypal.com/login",
        ] {
            assert!(
                mismatch(text, "https://evil.xyz/login").is_some(),
                "{text} should differ"
            );
        }
    }

    #[test]
    fn the_same_registrable_domain_is_not_a_mismatch() {
        let target = "https://login.paypal.com:8443/x?y#z";
        for text in [
            "paypal.com",
            "www.paypal.com",
            "https://paypal.com/",
            "PayPal.com",
            "login.paypal.com:8443",
        ] {
            assert!(mismatch(text, target).is_none(), "{text}");
        }
        // Two sites on one private suffix are two sites.
        assert!(mismatch("alice.github.io", "https://bob.github.io").is_some());
    }

    #[test]
    fn words_and_file_names_are_not_domains() {
        for text in [
            "click here",
            "Visit paypal.com now",
            "see https://paypal.com",
            "file.txt",
            "1.2.3",
            "v1.2",
            "",
            "ftp://paypal.com",
            "@evil",
        ] {
            assert!(
                mismatch(text, "https://evil.xyz").is_none(),
                "{text:?} is not a domain"
            );
        }
    }

    #[test]
    fn ip_addresses_compare_as_themselves() {
        assert!(mismatch("192.168.0.1", "http://10.0.0.1/").is_some());
        assert!(mismatch("192.168.0.1", "http://192.168.0.1:81/x").is_none());
        assert!(mismatch("http://[::1]", "http://[::2]/").is_some());
        // An address typed as a domain and a domain typed as an address differ.
        assert!(mismatch("paypal.com", "http://10.0.0.1/").is_some());
        assert!(mismatch("10.0.0.1", "https://paypal.com/").is_some());
        // Three parts aren't an address, even though the parser fills one in.
        assert!(mismatch("10.0.1", "https://paypal.com/").is_none());
    }

    #[test]
    fn a_lookalike_in_the_text_shows_as_another_site() {
        // Cyrillic "а": the text looks like paypal.com and isn't.
        let found = mismatch("p\u{430}ypal.com", "https://paypal.com").unwrap();
        assert!(found.shown.starts_with("xn--"));
        assert_eq!(found.actual, "paypal.com");
    }

    #[test]
    fn long_addresses_are_cut_without_their_scheme() {
        assert_eq!(shorten("https://a.example/b", 40), "a.example/b");
        assert_eq!(shorten("https://a.example/bcdefgh", 10), "a.example…");
        assert_eq!(shorten("https://é.example/é", 3), "é.…");
        assert_eq!(shorten("http://a.example", 0), "a.example");
    }
}
