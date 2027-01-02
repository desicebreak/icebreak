//! Settings' list of sections under their groups, the search over them,
//! and what a search found, which shows in place of a page: each setting
//! that matches opens its page at it, and each place opens its page.

use crate::settings::WindowSettings2;
use icebreak_rune_kit::{icons, sheet};
use icebreak_text::i18n::{self, later, tr};
use rune::{El, col, row, text, text_input};

use super::{
    Section,
    catalog::{self, Key, Place},
    form,
};
use icebreak_rune_kit::{look::type_, window::Window};

/// The sections under the groups the list shows them in.
pub(super) const GROUPS: [(&str, &[Section]); 4] = [
    (
        later("Account"),
        &[
            Section::Account,
            Section::Profiles,
            Section::Discord,
            Section::ConnectedApps,
            Section::Games,
        ],
    ),
    (
        later("Experience"),
        &[
            Section::Voice,
            Section::Messages,
            Section::Notifications,
            Section::Sounds,
            Section::Keybinds,
            Section::Accessibility,
            Section::LanguageTime,
        ],
    ),
    (
        later("Look and feel"),
        &[
            Section::Appearance,
            Section::Themes,
            Section::Window,
            Section::StreamerMode,
            #[cfg(feature = "plugins")]
            Section::Plugins,
        ],
    ),
    (
        later("System"),
        &[Section::Networks, Section::Advanced, Section::About],
    ),
];

/// The search, as typed.
pub(super) fn query(w: &Window) -> &str {
    w.areas.settings.query.text.trim()
}

/// The search field over the sections.
pub(super) fn field(w: &Window) -> El {
    let look = &w.look;
    row()
        .key("settings/search-box")
        .w_full()
        .h(40.)
        .px(10.)
        .gap(8.)
        .items_center()
        .border(1., look.line)
        .radius(8.)
        .child(icons::draw(&icons::SEARCH, 16., look.secondary))
        .child(
            text_input(&w.areas.settings.query, type_::MENU)
                .key("settings/search")
                .h(38.)
                .grow(1.)
                .min_w(0.)
                .align_y(rune::Align::Center)
                .label(tr("Search settings"))
                .placeholder(tr("Search"), look.faint)
                .color(look.text)
                .on_edit(|w: &mut Window| &mut w.areas.settings.query),
        )
}

struct CachedSearch {
    query: String,
    language: i18n::Language,
    places: Vec<usize>,
    entries: Vec<usize>,
}

thread_local! {
    static SEARCH_CACHE: std::cell::RefCell<Option<CachedSearch>> = const { std::cell::RefCell::new(None) };
}

fn with_cached<R>(query: &str, f: impl FnOnce(&CachedSearch) -> R) -> R {
    let language = i18n::language();
    SEARCH_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let fresh = slot
            .as_ref()
            .is_some_and(|cached| cached.query == query && cached.language == language);
        if !fresh {
            let words = catalog::search_words(query);
            let places = catalog::PLACES
                .iter()
                .enumerate()
                .filter_map(|(i, place)| catalog::place_matches(place, &words).then_some(i))
                .collect();
            let entries = catalog::CATALOG
                .iter()
                .enumerate()
                .filter_map(|(i, entry)| catalog::entry_matches(entry, &words).then_some(i))
                .collect();
            *slot = Some(CachedSearch {
                query: query.to_owned(),
                language,
                places,
                entries,
            });
        }
        f(slot.as_ref().expect("search cache populated"))
    })
}

/// The sections the list shows: under each group's name, or while
/// searching, only those a search names or finds something on.
pub(super) fn sections(w: &Window, nav: &mut Vec<El>, row_of: impl Fn(Section, bool) -> El) {
    let look = &w.look;
    let query = query(w);
    if query.is_empty() {
        for (group, sections) in GROUPS {
            if !nav.is_empty() {
                nav.push(sheet::nav_divider(look));
            }
            nav.push(sheet::nav_heading(look, tr(group)));
            for &section in sections {
                if section.shown(w) {
                    nav.push(row_of(section, w.settings.section == section));
                }
            }
        }
        return;
    }
    let lower = query.to_lowercase();
    with_cached(query, |cached| {
        for (_, sections) in GROUPS {
            for &section in sections {
                if !section.shown(w) {
                    continue;
                }
                let named = catalog::contains_lower(section.label(), &lower);
                if !named && !finds_cached(w, section, cached) {
                    continue;
                }
                nav.push(row_of(section, false));
            }
        }
    });
}

/// Whether `key` has a row on this desktop and account, which a search
/// may then lead to.
pub(super) fn offers(w: &Window, key: Key) -> bool {
    let state = w.client.state();
    let linked =
        !state.preview && (state.discord().linked || state.servers.iter().any(|s| s.discord));
    let platform = &w.settings.platform;
    let has = match key {
        Key::InputSensitivity
        | Key::NoiseSuppression
        | Key::NoiseStrength
        | Key::RoomEcho
        | Key::RawMicrophone
        | Key::StereoMicrophone
        | Key::Bitrate
        | Key::ConstantBitrate
        | Key::MicrophoneBoost
        | Key::SoundboardVolume
        | Key::EntranceSound
        | Key::HiddenChannels
        | Key::SyncReads
        | Key::ShowIdle
        | Key::HideBlocked => linked,
        Key::WindowsEffects => linked && cfg!(any(windows, target_os = "android")),
        Key::MicTest => icebreak_discord_voice::discord_audio::AVAILABLE,
        Key::FlashTaskbar => cfg!(windows),
        Key::Vibration => w.touch(),
        Key::BackgroundConnection => keeps_connected(w),
        Key::OpenOnStartup | Key::StartMinimized => platform.autostart.is_some(),
        Key::DiscordLinks => platform.discord_links.is_some(),
        _ => true,
    };
    has && key.section().shown(w)
}

/// Whether this is a phone that can keep the connection in the background.
pub(super) fn keeps_connected(w: &Window) -> bool {
    w.around
        .phone
        .system
        .as_ref()
        .is_some_and(|phone| phone.can_keep())
}

/// Whether a place is there for this account.
fn has_place(w: &Window, place: &Place) -> bool {
    let state = w.client.state();
    place.section.shown(w) && (!place.linked || (state.discord().linked && !state.preview))
}

fn finds_cached(w: &Window, section: Section, cached: &CachedSearch) -> bool {
    cached.entries.iter().any(|&i| {
        let entry = &catalog::CATALOG[i];
        entry.card.section() == section && offers(w, entry.key)
    }) || cached.places.iter().any(|&i| {
        let place = &catalog::PLACES[i];
        place.section == section && has_place(w, place)
    })
}

/// What a search found, under the pages it's on.
pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    let query = query(w);
    with_cached(query, |cached| {
        let mut page = col().key("settings/results").w_full().gap(16.0);
        let mut any = false;
        for section in GROUPS.iter().flat_map(|(_, sections)| sections.iter()) {
            let mut rows = Vec::new();
            for &index in &cached.places {
                let place = &catalog::PLACES[index];
                if place.section != *section || !has_place(w, place) {
                    continue;
                }
                rows.push(result(
                    w,
                    &format!("settings/place/{index}"),
                    tr(place.label),
                    tr(place.hint),
                    None,
                    move |w| open_place(w, index),
                ));
            }
            for &index in &cached.entries {
                let entry = &catalog::CATALOG[index];
                if entry.card.section() != *section || !offers(w, entry.key) {
                    continue;
                }
                let key = entry.key;
                rows.push(result(
                    w,
                    &format!("settings/found/{key:?}"),
                    tr(entry.label),
                    tr(entry.hint),
                    Some(tr(entry.card.title())),
                    move |w| jump(w, key),
                ));
            }
            if !rows.is_empty() {
                any = true;
                page = page.child(form::titled(w, section.label(), rows));
            }
        }
        if !any {
            page = page.child(
                text(i18n::fill(tr("No settings match \"{}\"."), &[&query]))
                    .font(type_::ROW)
                    .color(look.muted)
                    .w_full()
                    .wrap(),
            );
        }
        page
    })
}

fn result(
    w: &Window,
    id: &str,
    label: &str,
    hint: &str,
    badge: Option<&str>,
    open: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    let mut end = row().gap(8.0).items_center();
    if let Some(badge) = badge {
        end = end.child(
            text(badge)
                .font(type_::SMALL)
                .color(look.secondary)
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .fill(look.sidebar),
        );
    }
    end = end.child(rune::icon(&icons::CHEVRON_RIGHT, 18.0).color(look.muted));
    form::line_row(w, id, label, hint, Some(end))
        .role("button")
        .label(label)
        .focusable(true)
        .hover(look.hover)
        .on_press(open)
}

/// Opens `key`'s page, outlining its row, with its card open.
pub fn jump(w: &mut Window, key: Key) {
    let section = key.section();
    let card = key.card();
    let ui = &mut w.areas.settings;
    ui.query.replace_text("");
    if card.folds() && !ui.unfolded.contains(&card) {
        ui.unfolded.push(card);
    }
    w.show_section(section);
    w.areas.settings.found = Some(key);
}

/// Opens the page a place is on, on its tab.
fn open_place(w: &mut Window, index: usize) {
    let Some(place) = catalog::PLACES.get(index) else {
        return;
    };
    w.areas.settings.query.replace_text("");
    w.areas.settings.found = None;
    if let Some(tab) = place.tab {
        w.areas.themes.tab = tab;
    }
    w.show_section(place.section);
}
