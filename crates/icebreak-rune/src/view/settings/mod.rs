//! User Settings overlay (`Ctrl+,` or Account bar gear button).
//! Persists window preferences to `layout.json` via `Prefs` and dispatches
//! core preference and voice-device actions immediately.

mod about;
mod accessibility;
pub(crate) mod account;
mod advanced;
mod catalog;
pub(crate) mod connected_apps;
mod desktop;
mod discord;
mod form;
mod games;
mod keybinds;
mod language_time;
mod pages;
mod picking;
#[cfg(feature = "plugins")]
mod plugins;
pub(crate) mod profiles;
mod restore;
mod search;
mod sounds;
mod theme;
mod voice;

use icebreak_core::{application::Action, i18n::tr};
use rune::{El, ScrollSpec, Tx, col, el, row, text};

pub use catalog::{Card, Key, Tab};
pub use games::GamesUi;
pub(crate) use picking::{Purpose as PickPurpose, SettingsAsk, show as show_dialog};
pub use sounds::SoundsUi;
pub(crate) use sounds::apply_rings;
#[cfg(test)]
pub(crate) use theme::Packaged;
pub(crate) use theme::look as theme_look;
pub use theme::{Editor, Shelf, Trial};
pub(crate) use theme::{palette_of, turn_off as turn_off_theme};

use super::kit::{Kind, button, line};
use crate::{look::type_, window::Window};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Account,
    Profiles,
    Voice,
    Messages,
    LanguageTime,
    Accessibility,
    Notifications,
    Discord,
    Sounds,
    Advanced,
    Appearance,
    Themes,
    Window,
    Games,
    ConnectedApps,
    Keybinds,
    #[cfg(feature = "plugins")]
    Plugins,
    StreamerMode,
    About,
}

impl Section {
    fn key(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Profiles => "profiles",
            Self::Voice => "voice",
            Self::Messages => "messages",
            Self::LanguageTime => "language-time",
            Self::Accessibility => "accessibility",
            Self::Notifications => "notifications",
            Self::Discord => "discord",
            Self::Sounds => "sounds",
            Self::Advanced => "advanced",
            Self::Appearance => "appearance",
            Self::Themes => "themes",
            Self::Window => "window",
            Self::Games => "games",
            Self::ConnectedApps => "connected-apps",
            Self::Keybinds => "keybinds",
            #[cfg(feature = "plugins")]
            Self::Plugins => "plugins",
            Self::StreamerMode => "streamer-mode",
            Self::About => "about",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Account => tr("My Account"),
            Self::Profiles => tr("Profiles"),
            Self::Voice => tr("Voice & Video"),
            Self::Messages => tr("Messages"),
            Self::LanguageTime => tr("Language & Time"),
            Self::Accessibility => tr("Accessibility"),
            Self::Notifications => tr("Notifications"),
            Self::Discord => "Discord",
            Self::Sounds => tr("Sounds"),
            Self::Advanced => tr("Advanced"),
            Self::Appearance => tr("Appearance"),
            Self::Themes => tr("Themes"),
            Self::Window => tr("Window"),
            Self::Games => tr("Game Activity"),
            Self::ConnectedApps => tr("Connected Apps"),
            Self::Keybinds => tr("Keybinds"),
            #[cfg(feature = "plugins")]
            Self::Plugins => tr("Plugins"),
            Self::StreamerMode => tr("Streamer Mode"),
            Self::About => tr("About"),
        }
    }

    /// Whether the nav lists this section: Discord's own pages need a
    /// Discord account, not the preview.
    pub(super) fn shown(self, w: &Window) -> bool {
        let state = w.client.state();
        match self {
            // A phone has no keys to bind and no window to close to a tray.
            Self::Keybinds | Self::Window => !w.compact(),
            Self::Discord | Self::Games | Self::ConnectedApps => !state.preview,
            Self::Profiles => {
                !state.preview && (state.discord_linked || state.servers.iter().any(|s| s.discord))
            }
            _ => true,
        }
    }
}

#[derive(Default)]
pub struct SettingsUi {
    pub open: bool,
    pub section: Section,
    pub platform: desktop::Platform,
}

impl Window {
    pub fn open_settings(&mut self) {
        self.settings.open = true;
        self.read_platform();
        self.dispatch(Action::Voice(icebreak_core::voice::Command::Devices));
    }

    /// Settings, open on `section`, as a notification of a release opens
    /// About.
    pub fn open_settings_on(&mut self, section: Section) {
        self.open_settings();
        self.show_section(section);
    }

    pub fn toggle_settings(&mut self) {
        if self.settings.open {
            self.settings.open = false;
        } else {
            self.open_settings();
        }
    }
}

impl Window {
    /// Shows `section`, as its row in the list does: what it reads as it
    /// opens is read again.
    pub(crate) fn show_section(&mut self, section: Section) {
        self.mobile.detail = true;
        let left = self.settings.section;
        self.settings.section = section;
        if left != section {
            self.areas.settings.found = None;
            self.areas.settings.more = None;
        }
        match section {
            #[cfg(feature = "plugins")]
            Section::Plugins => self.open_plugin_page(),
            Section::Advanced => advanced::read_logs(self),
            Section::Voice => self.dispatch(Action::Voice(icebreak_core::voice::Command::Devices)),
            Section::Appearance | Section::Themes | Section::Window => theme::opened(self),
            _ => {}
        }
    }
}

/// What Settings keeps that the core and the desktop take as the window
/// opens, past Voice's own.
pub(crate) fn apply(prefs: &crate::prefs::Prefs) {
    games::apply(prefs);
    language_time::apply_clock(prefs);
}

/// Settings' work each frame: Voice's meter and camera while it shows,
/// gone once it doesn't.
pub(crate) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    voice::sync(w, tx)
}

pub(crate) fn picked(w: &mut Window, purpose: picking::Purpose, paths: &[std::path::PathBuf]) {
    use picking::Purpose;
    match purpose {
        Purpose::Game | Purpose::NeverGame => {
            if let Some(path) = paths.first() {
                games::picked(w, purpose, path);
            }
        }
        Purpose::Icon(application) => {
            if let Some(path) = paths.first() {
                theme::picked_icon(w, application, path);
            }
        }
        _ => theme::picked(w, purpose, paths),
    }
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let mut rows = Vec::new();
    search::sections(w, &mut rows, |section, active| nav_row(w, section, active));
    let mut list = col().w_full().gap(1.0);
    for row in rows {
        list = list.child(row);
    }
    let mut nav = col()
        .w(w.side(220.0))
        .h_full()
        .padding(12.0)
        .gap(10.0)
        .fill(look.rail)
        .child(search::field(w))
        .child(
            col()
                .key("settings/nav")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    if let Some(notice) = about::update_notice(w) {
        nav = nav.child(notice);
    }

    let searching = !search::query(w).is_empty();
    let page = match w.settings.section {
        _ if searching => search::page(w),
        Section::Account => account::page(w),
        Section::Profiles => profiles::page(w),
        Section::LanguageTime => language_time::page(w),
        Section::Accessibility => accessibility::page(w),
        Section::Discord => discord::page(w),
        Section::Themes => theme::themes_page(w),
        Section::Games => games::page(w),
        Section::ConnectedApps => connected_apps::page(w),
        Section::Appearance => theme::appearance_page(w),
        Section::Messages => pages::messages_page(w),
        Section::Notifications => desktop::notifications_page(w),
        Section::Sounds => sounds::sounds_page(w),
        Section::Voice => voice::voice_page(w),
        Section::Window => desktop::window_page(w),
        Section::Keybinds => keybinds::keybinds_page(w),
        Section::StreamerMode => sounds::streamer_page(w),
        #[cfg(feature = "plugins")]
        Section::Plugins => plugins::plugins_page(w),
        Section::Advanced => advanced::page(w),
        Section::About => about::about_page(w),
    };

    let right = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(
            row()
                .w_full()
                .h(52.0)
                .px(20.0)
                .items_center()
                .child(
                    text(if searching {
                        tr("Search results")
                    } else {
                        w.settings.section.label()
                    })
                    .font(type_::TITLE)
                    .color(look.text)
                    .grow(1.0),
                )
                .child(
                    button(
                        look,
                        "settings/close",
                        tr("Close"),
                        Kind::Plain,
                        Some(|w| w.settings.open = false),
                    )
                    .label(tr("Close Settings")),
                ),
        )
        .child(line(look))
        .child(
            col()
                .key("settings/body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(col().w_full().padding(20.0).gap(14.0).child(page)),
        );

    let card = if w.compact() {
        super::mobile::sections(w, "settings", nav, right, w.mobile.detail && !searching)
    } else {
        row()
            .key("settings")
            .w(880.0)
            .h(700.0)
            .radius(12.0)
            .fill(look.chat)
            .child(nav)
            .child(right)
    };

    col()
        .key("settings/backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(look.rail.alpha(0.75))
        .center()
        .child(card)
}

fn nav_row(w: &Window, section: Section, active: bool) -> El {
    let look = &w.look;
    row()
        .key(format!("settings/nav/{}", section.key()))
        .role("button")
        .label(section.label())
        .focusable(true)
        .w_full()
        .h(30.0)
        .px(10.0)
        .items_center()
        .radius(6.0)
        .fill(if active { look.active } else { look.rail })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.areas.settings.query.replace_text("");
            w.show_section(section);
        })
        .child(
            text(section.label())
                .font(if active { type_::NAME } else { type_::ROW })
                .color(if active { look.text } else { look.secondary })
                .truncate(),
        )
}

pub(super) fn toggle_row(
    w: &Window,
    key: &str,
    label: &str,
    on: bool,
    on_toggle: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(on_toggle)
        .child(
            text(label)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        )
        .child(
            el().px(10.0)
                .py(4.0)
                .radius(12.0)
                .fill(if on { look.accent } else { look.sidebar })
                .child(
                    text(if on { "ON" } else { "OFF" })
                        .font(type_::SMALL)
                        .color(if on { look.on_accent } else { look.muted }),
                ),
        )
}

/// The theme pages' work each frame: the editor's colours as typed, and a
/// theme on trial counting down.
pub(crate) fn themes_sync(w: &mut Window, tx: &mut Tx) -> bool {
    theme::sync(w, tx)
}
