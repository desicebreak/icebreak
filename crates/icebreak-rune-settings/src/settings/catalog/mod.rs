//! Every setting Settings' pages show, in one table ([`table`]): its name,
//! the card and page it's on, one line saying what it does, the longer
//! explanation behind its info button, and words a search finds it by.
//!
//! The pages draw a setting's row from here (`form::setting`), the search
//! lists the rows that match ([`found`]), and a card's Reset puts back
//! those of its settings that have a default (`restore`). What a page has
//! that isn't a setting (an editor, a list, a button) is a [`Place`] in
//! [`PLACES`]: the search finds it and opens its page.

pub use icebreak_rune_kit::ui::settings_catalog::{CATALOG, Entry, Key};
use icebreak_text::i18n::{later, tr};

use super::Section;
pub use icebreak_rune_kit::ui::settings::Card;
pub use icebreak_rune_kit::ui::settings::Tab;

/// The settings on `card`, in their order.
pub fn keys(card: Card) -> impl Iterator<Item = Key> {
    CATALOG
        .iter()
        .filter(move |entry| entry.card == card)
        .map(|entry| entry.key)
}

/// Returns true if `haystack` contains `needle` using ASCII case-insensitive matching.
pub(in crate::settings) fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// Returns true if `haystack` contains `needle_lower` (already lowercased),
/// avoiding heap allocation for `haystack`.
pub(in crate::settings) fn contains_lower(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        return contains_ignore_ascii_case(haystack, needle_lower);
    }
    haystack
        .char_indices()
        .any(|(idx, _)| starts_with_lower(&haystack[idx..], needle_lower))
}

fn starts_with_lower(mut haystack: &str, needle_lower: &str) -> bool {
    let mut needle_chars = needle_lower.chars();
    while let Some(n) = needle_chars.next() {
        let Some(h) = haystack.chars().next() else {
            return false;
        };
        haystack = &haystack[h.len_utf8()..];
        let mut lower = h.to_lowercase();
        if lower.next() != Some(n) {
            return false;
        }
        for extra in lower {
            if needle_chars.next() != Some(extra) {
                return false;
            }
        }
    }
    true
}

/// Zero-allocation case-insensitive string ordering.
pub(in crate::settings) fn cmp_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        for (x, y) in a.bytes().zip(b.bytes()) {
            let ord = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        return a.len().cmp(&b.len());
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

pub(in crate::settings) fn search_words(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn matches_words(words: &[String], texts: &[&str]) -> bool {
    !words.is_empty()
        && words
            .iter()
            .all(|word| texts.iter().any(|text| contains_lower(text, word)))
}

pub(in crate::settings) fn entry_matches(entry: &Entry, words: &[String]) -> bool {
    matches_words(
        words,
        &[
            entry.label,
            entry.hint,
            entry.more,
            entry.words,
            entry.card.title(),
            entry.card.section().label(),
            tr(entry.label),
            tr(entry.hint),
            tr(entry.more),
            tr(entry.card.title()),
        ],
    )
}

pub(in crate::settings) fn place_matches(place: &Place, words: &[String]) -> bool {
    matches_words(
        words,
        &[
            place.label,
            place.hint,
            place.words,
            place.section.label(),
            tr(place.label),
            tr(place.hint),
        ],
    )
}

/// Something a page has that isn't a setting with a row in the table: an
/// editor, a list, a button. A search finds it and opens its page, on
/// its tab where the page has tabs.
pub struct Place {
    pub section: Section,
    pub label: &'static str,
    pub hint: &'static str,
    pub words: &'static str,
    /// Only there with a Discord account linked, outside the preview.
    pub linked: bool,
    /// The tab of Themes it's on.
    pub tab: Option<Tab>,
}

const fn place(
    section: Section,
    label: &'static str,
    hint: &'static str,
    words: &'static str,
) -> Place {
    Place {
        section,
        label,
        hint,
        words,
        linked: false,
        tab: None,
    }
}

const fn linked(place: Place) -> Place {
    Place {
        linked: true,
        ..place
    }
}

const fn on_tab(place: Place, tab: Tab) -> Place {
    Place {
        tab: Some(tab),
        ..place
    }
}

/// The places, in their pages' order.
pub const PLACES: &[Place] = &[
    linked(place(
        Section::Account,
        later("Username"),
        later("Change your Discord username."),
        "name handle rename",
    )),
    linked(place(
        Section::Account,
        later("Custom status"),
        later("The line and emoji under your name."),
        "emoji away message",
    )),
    place(
        Section::Account,
        later("Sign out"),
        later("Leave this account on this device."),
        "log out logout switch account",
    ),
    place(
        Section::Profiles,
        later("Main profile"),
        later("Your display name, pronouns, avatar, banner and bio."),
        "about me nickname picture colour edit",
    ),
    place(
        Section::Profiles,
        later("Per-server profiles"),
        later("A name, avatar, banner and bio for one server."),
        "nickname guild edit",
    ),
    place(
        Section::ConnectedApps,
        later("Connections"),
        later("Accounts linked to your Discord account, such as Steam, Spotify or GitHub."),
        "link twitch youtube xbox playstation reddit",
    ),
    place(
        Section::ConnectedApps,
        later("Authorized apps"),
        later("Apps and bots allowed to use your Discord account."),
        "oauth bot deauthorize permissions",
    ),
    place(
        Section::Keybinds,
        later("Custom keybinds"),
        later("Mute, deafen or talk from any app."),
        "global hotkey shortcut push to talk push to mute toggle mute toggle deafen vad",
    ),
    on_tab(
        place(
            Section::Themes,
            later("Installed themes"),
            later("Apply, update or remove the themes you have."),
            "uninstall delete",
        ),
        Tab::Installed,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Theme marketplace"),
            later("Browse themes people made and install one."),
            "download get more store",
        ),
        Tab::Marketplace,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Add a theme from a URL"),
            later("Install a theme from its GitHub repository."),
            "link import",
        ),
        Tab::AddFromUrl,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Create a theme"),
            later("Make a theme of your own from a colour or a picture."),
            "custom new editor make",
        ),
        Tab::Create,
    ),
];
