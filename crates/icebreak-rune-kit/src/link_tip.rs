//! Where a link really goes, shown on hover and before leaving: its host
//! as the network sees it, the address of a masked link, and a warning when
//! the link's text names another site or its host mixes alphabets. The facts
//! come from `icebreak_text::link_host`; this words them.

use icebreak_text::{
    i18n::{self, tr},
    link_host::{self, Destination},
    links,
};
use rune::{El, TextHelp, col, row, text};

use crate::{icons, look::type_, window::Window};

/// How soon the tooltip over a link opens, in seconds: sooner than a
/// button's, as the host is what the reader hovers to see.
const DELAY: f64 = 0.15;

/// What to say about a link.
pub struct Report {
    /// The host: punycode, and its Unicode form when it has one to trust.
    pub host: String,
    /// The address, for a masked link, cut to fit a tooltip.
    pub address: Option<String>,
    /// Why not to trust it, most important first.
    pub warnings: Vec<String>,
}

/// The facts about the link `id` leads to: a web address or one a masked
/// link from `links::mark_masked` carries, with the domain its text shows
/// when that isn't the one it goes to. `None` for anything else.
pub fn report(id: &str) -> Option<Report> {
    let masked = links::masked(id);
    let address = masked.or_else(|| links::openable(id).then_some(id))?;
    let destination = link_host::destination(address)?;
    let mut warnings = Vec::new();
    if let Some(shown) = links::masked_shown(id) {
        let actual = destination
            .registrable
            .as_deref()
            .unwrap_or(&destination.host);
        warnings.push(i18n::fill(
            tr("The text says {0}, but the link goes to {1}."),
            &[&shown, &actual],
        ));
    }
    if destination.mixed_script {
        warnings.push(tr("This address mixes alphabets, as sites imitating another do.").into());
    }
    Some(Report {
        host: host_line(&destination),
        address: masked.map(|address| link_host::shorten(address, 90)),
        warnings,
    })
}

fn host_line(destination: &Destination) -> String {
    match &destination.unicode {
        Some(unicode) => format!("{} ({unicode})", destination.host),
        None => destination.host.clone(),
    }
}

const TIP_CACHE_LIMIT: usize = 256;
const TIP_CACHE_MAX_ID: usize = 2048;

/// `report(id)` as a tooltip's lines, cached per thread and language.
fn tip(id: &str) -> Option<String> {
    use std::{cell::RefCell, collections::HashMap};
    thread_local! {
        static CACHE: RefCell<HashMap<String, (usize, Option<String>)>> =
            RefCell::new(HashMap::new());
    }
    let lang = i18n::language().index();
    let cacheable = id.len() <= TIP_CACHE_MAX_ID;
    if cacheable
        && let Some(hit) = CACHE.with_borrow(|cache| {
            cache
                .get(id)
                .filter(|(cached_lang, _)| *cached_lang == lang)
                .map(|(_, tip)| tip.clone())
        })
    {
        return hit;
    }
    let built = report(id).map(|report| {
        let mut lines = vec![report.host];
        lines.extend(report.address);
        lines.extend(report.warnings.into_iter().map(|line| format!("⚠ {line}")));
        lines.join("\n")
    });
    if cacheable {
        CACHE.with_borrow_mut(|cache| {
            if cache.len() >= TIP_CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(id.to_owned(), (lang, built.clone()));
        });
    }
    built
}

/// The tooltip over the link `id` in text at `range`.
pub fn help(range: std::ops::Range<usize>, id: &str) -> Option<TextHelp> {
    tip(id).map(|tip| TextHelp::new(range, tip).delay(DELAY))
}

/// `address` as a link from a title that may name another site, in the
/// form `report` and the question before leaving read.
pub fn titled(title: &str, address: &str) -> String {
    match link_host::mismatch(title, address) {
        Some(mismatch) => format!("{}{}/{address}", links::LEAVE_AS, mismatch.shown),
        None => address.to_owned(),
    }
}

/// The tooltip for an element that is one link, such as an embed's title.
pub fn element_tip(id: &str) -> String {
    tip(id).unwrap_or_else(|| id.to_owned())
}

/// Opens the web address `id` leads to in the browser. Only a link that may
/// mislead, by a warning of [`report`]'s, asks first ([`leaving`]).
pub fn open(w: &mut Window, id: &str) {
    match report(id) {
        Some(report) if report.warnings.is_empty() => visit(w, id),
        Some(_) => w.leaving = Some(id.to_owned()),
        None => tracing::warn!("a link leads to no web address Icebreak opens"),
    }
}

fn visit(w: &mut Window, id: &str) {
    let address = links::masked(id).or_else(|| links::openable(id).then_some(id));
    if let Some(address) = address {
        w.client.queue_open_url(address.to_owned());
    }
}

/// The question before leaving Icebreak for a web address, a dialog over
/// whatever shows: where it goes, in the host's own form, with a warning
/// that stands out when its text showed another site or its host mixes
/// alphabets.
pub fn leaving(w: &Window, id: &str) -> El {
    use crate::{
        chrome::modal,
        widgets::{Kind, button},
    };
    let look = &w.look;
    let address = links::masked(id).unwrap_or(id);
    let report = report(id);
    let host = report
        .as_ref()
        .map_or_else(|| links::host(address).to_owned(), |r| r.host.clone());
    let shown = text(address.to_owned())
        .font(type_::SMALL)
        .color(look.secondary)
        .selectable(true);
    // With no pointer to hover, a phone shows all of the address.
    let shown = if w.compact() {
        shown.w_full().wrap().wrap_anywhere()
    } else {
        shown.truncate().help(address)
    };
    let mut body = vec![
        col()
            .w_full()
            .gap(4.0)
            .child(
                text(tr("This link goes to"))
                    .font(type_::SMALL)
                    .color(look.secondary),
            )
            .child(
                text(host)
                    .key("leaving/host")
                    .font(type_::NAME)
                    .color(look.text)
                    .wrap()
                    .selectable(true),
            )
            .child(shown),
    ];
    for (index, warning) in report.iter().flat_map(|r| &r.warnings).enumerate() {
        body.push(
            row()
                .key(format!("leaving/warning/{index}"))
                .w_full()
                .padding(8.0)
                .gap(8.0)
                .items_center()
                .fill(look.danger)
                .radius(6.0)
                .child(icons::draw(&icons::TRIANGLE_ALERT, 18.0, look.on_danger))
                .child(
                    text(warning.clone())
                        .font(type_::NAME)
                        .color(look.on_danger)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    }
    let buttons = vec![
        w.tapped(button(
            look,
            "leaving/cancel",
            tr("Go back"),
            Kind::Plain,
            Some(|w| w.leaving = None),
        )),
        w.tapped(button(
            look,
            "leaving/open",
            tr("Visit site"),
            Kind::Primary,
            Some(|w| {
                if let Some(id) = w.leaving.take() {
                    visit(w, &id);
                }
            }),
        )),
    ];
    let card = modal::panel(w, "leaving", tr("Leaving Icebreak"), body, buttons);
    // Keeps the keys too, so Enter doesn't send what the composer behind holds.
    modal::backdrop("leaving-over", w.clear(card), |w| w.leaving = None)
        .modal(false, |w: &mut Window| w.leaving = None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_link_says_only_its_host() {
        let report = report("https://www.example.com/a?b=1").unwrap();
        assert_eq!(report.host, "www.example.com");
        assert!(report.address.is_none() && report.warnings.is_empty());
    }

    #[test]
    fn a_masked_link_adds_its_address_and_a_warning_for_other_text() {
        let quiet = report("icebreak:leave/https://example.com/guide").unwrap();
        assert_eq!(quiet.address.as_deref(), Some("example.com/guide"));
        assert!(quiet.warnings.is_empty());
        let loud = report("icebreak:leave-as/paypal.com/https://evil.xyz/login").unwrap();
        assert_eq!(loud.host, "evil.xyz");
        assert_eq!(loud.warnings.len(), 1);
        assert!(loud.warnings[0].contains("paypal.com") && loud.warnings[0].contains("evil.xyz"));
    }

    #[test]
    fn a_host_in_unicode_shows_beside_its_punycode_unless_it_mixes_alphabets() {
        let single = report("https://пример.рф/").unwrap();
        assert_eq!(single.host, "xn--e1afmkfd.xn--p1ai (пример.рф)");
        let mixed = report("https://p\u{430}ypal.com/").unwrap();
        assert!(mixed.host.starts_with("xn--") && !mixed.host.contains('('));
        assert_eq!(mixed.warnings.len(), 1);
    }

    #[test]
    fn what_is_not_a_web_link_has_no_report() {
        assert!(report("file:///etc/passwd").is_none());
        assert!(report("icebreak:user/2").is_none());
        assert!(tip("https://example.com").is_some());
    }

    #[test]
    fn a_title_that_names_another_site_marks_its_link() {
        assert_eq!(
            titled("paypal.com", "https://evil.xyz/"),
            "icebreak:leave-as/paypal.com/https://evil.xyz/"
        );
        assert_eq!(titled("Status", "https://evil.xyz/"), "https://evil.xyz/");
    }
}
