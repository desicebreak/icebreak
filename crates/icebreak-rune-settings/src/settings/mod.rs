//! User Settings overlay (`Ctrl+,` or Account bar gear button).
//! Persists window preferences to `layout.toml` via `Prefs` and dispatches
//! core preference and voice-device actions immediately.

use crate::settings::desktop::WindowSettingsDesktop;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::WindowPlugins;
mod about;
mod accessibility;
pub mod account;
mod advanced;
mod catalog;
pub mod connected_apps;
pub mod desktop;
mod discord;
mod form;
mod games;
mod keybinds;
mod language_time;
mod network;
mod pages;
mod picking;
#[cfg(feature = "plugins")]
mod plugins;
pub mod profiles;
mod restore;
mod search;
pub mod sounds;
mod theme;
mod voice;

use icebreak_app_state::Action;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, Tx, col, el, row, text};

#[cfg(any(test, feature = "testing"))]
pub use catalog::Key;
pub use catalog::Tab;
#[cfg(any(test, feature = "testing"))]
pub use icebreak_rune_kit::ui::settings::theme_look;
pub use sounds::apply_rings;
#[cfg(any(test, feature = "testing"))]
pub use theme::Packaged;
pub use theme::turn_off as turn_off_theme;

pub use icebreak_rune_kit::ui::settings::Section;
use icebreak_rune_kit::{
    icons,
    widgets::{avatar, line},
};
use icebreak_rune_kit::{look::type_, window::Window};

pub trait WindowSettings {
    fn show_settings(&mut self);
    fn toggle_settings(&mut self);
}

impl WindowSettings for Window {
    fn show_settings(&mut self) {
        self.settings.open = true;
        self.read_platform();
        self.dispatch(Action::Voice(icebreak_model::voice::Command::Devices));
    }

    fn toggle_settings(&mut self) {
        if self.settings.open {
            self.settings.open = false;
        } else {
            self.show_settings();
        }
    }
}

/// Settings, open on `section`: the hook the areas below Settings open it
/// with (`Window::open_settings_on`).
pub fn open_on(w: &mut Window, section: Section) {
    w.show_settings();
    w.show_section(section);
}

pub trait WindowSettings2 {
    /// Shows `section`, as its row in the list does: what it reads as it
    /// opens is read again.
    fn show_section(&mut self, section: Section);
}

impl WindowSettings2 for Window {
    fn show_section(&mut self, section: Section) {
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
            Section::Voice => self.dispatch(Action::Voice(icebreak_model::voice::Command::Devices)),
            Section::Appearance | Section::Themes | Section::Window => theme::opened(self),
            _ => {}
        }
    }
}

/// What Settings keeps that the core and the desktop take as the window
/// opens, past Voice's own.
pub fn apply(prefs: &icebreak_rune_kit::prefs::Prefs) {
    games::apply(prefs);
    prefs.apply_network_settings();
    language_time::apply_clock(prefs);
}

/// Settings' work each frame: Voice's meter and camera while it shows,
/// gone once it doesn't.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    voice::sync(w, tx)
}

pub fn picked(w: &mut Window, purpose: picking::Purpose, paths: &[std::path::PathBuf]) {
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
    let mut list = col().w_full().gap(4.0);
    for row in rows {
        list = list.child(row);
    }
    let mut nav = col()
        .w(w.side(253.0))
        .h_full()
        .px(16.)
        .pt(20.)
        .pb(12.)
        .gap(10.0)
        .fill(look.rail)
        .child(identity(w))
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
        Section::Networks => network::page(w),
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
                .h(50.0)
                .pl(20.0)
                .pr(10.)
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
                .child(icons::ghost_button(
                    look,
                    "settings/close",
                    &icons::X,
                    tr("Close Settings"),
                    (36., 20.),
                    look.secondary,
                    Some(|w: &mut Window| w.settings.open = false),
                )),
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
                .items_center()
                .child(
                    col()
                        .w_full()
                        .max_w(752.0)
                        .px(16.)
                        .pt(if w.compact() { 16. } else { 40. })
                        .pb(24.)
                        .gap(32.0)
                        .child(page),
                ),
        );

    let layout = w.mobile.layout();
    let bar = w.areas.titlebar.height.get();
    let card = if w.compact() {
        icebreak_rune_kit::mobile::sections(
            w,
            "settings",
            nav,
            right,
            w.mobile.detail && !searching,
        )
    } else {
        row()
            .key("settings")
            .w((layout.width - 80.0).max(0.0))
            .h((layout.height - 80.0).max(0.0))
            .border(1.0, look.line)
            .radius(12.0)
            .fill(look.chat)
            .child(nav)
            .child(el().w(1.).h_full().fill(look.line))
            .child(right)
    };

    col()
        .key("settings/backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(look.rail.alpha(0.75))
        .pb(bar)
        .center()
        .child(card)
}

fn identity(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let account = state.discord();
    let name = account
        .name
        .as_deref()
        .or(state.primary().signed_in.as_deref())
        .unwrap_or_else(|| tr("Preview"));
    let mut details = col()
        .min_w(0.)
        .grow(1.)
        .child(text(name).font(type_::NAME).color(look.text).truncate());
    if let Some(username) = account.username.as_deref() {
        details = details.child(
            row()
                .gap(4.)
                .items_center()
                .help(username)
                .child(
                    text(tr("Edit Profiles"))
                        .font(type_::MENU)
                        .color(look.secondary)
                        .truncate(),
                )
                .child(icons::draw(&icons::PENCIL, 12., look.secondary)),
        );
    }
    // Discord's profiles are edited; another network's account is only shown.
    let section = if account.username.is_some() {
        Section::Profiles
    } else {
        Section::Account
    };
    row()
        .key("settings/identity")
        .role("button")
        .label(section.label())
        .focusable(true)
        .w_full()
        .h(60.)
        .px(10.)
        .items_center()
        .gap(12.)
        .radius(8.)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.areas.settings.query.replace_text("");
            w.show_section(section);
        })
        .child(avatar(
            w,
            account.avatar.as_deref(),
            name,
            40.,
            None,
            look.rail,
        ))
        .child(details)
}

fn section_icon(section: Section) -> &'static rune::Icon {
    match section {
        Section::Account => &icons::USER_CIRCLE,
        Section::Profiles => &icons::USER_PEN,
        Section::Discord => &icons::DISCORD,
        Section::ConnectedApps => &icons::LINK,
        Section::Games => &icons::GAMEPAD,
        Section::Voice => &icons::MIC,
        Section::Messages => &icons::MESSAGE_CIRCLE,
        Section::Notifications => &icons::BELL,
        Section::Sounds => &icons::VOLUME,
        Section::Keybinds => &icons::KEYBOARD,
        Section::Accessibility => &icons::ACCESSIBILITY,
        Section::LanguageTime => &icons::GLOBE,
        Section::Appearance => &icons::BRUSH,
        Section::Themes => &icons::PALETTE,
        Section::Window => &icons::PLATFORM_DESKTOP,
        Section::StreamerMode => &icons::VIDEO,
        #[cfg(feature = "plugins")]
        Section::Plugins => &icons::PLUGINS,
        Section::Networks => &icons::SIGNAL_HIGH,
        Section::Advanced => &icons::SETTINGS,
        Section::About => &icons::CIRCLE_INFO_FILLED,
    }
}

fn nav_row(w: &Window, section: Section, active: bool) -> El {
    let look = &w.look;
    row()
        .key(format!("settings/nav/{}", section.key()))
        .role("button")
        .label(section.label())
        .focusable(true)
        .w_full()
        .h(w.tap(36.0))
        .px(10.0)
        .gap(10.)
        .items_center()
        .radius(6.0)
        .fill(if active { look.active } else { look.rail })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.areas.settings.query.replace_text("");
            w.show_section(section);
        })
        .child(icons::draw(
            section_icon(section),
            18.,
            if active { look.text } else { look.secondary },
        ))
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
        .child(icebreak_rune_kit::form::track(look, on))
}

/// The theme pages' work each frame: the editor's colours as typed, and a
/// theme on trial counting down.
pub fn themes_sync(w: &mut Window, tx: &mut Tx) -> bool {
    theme::sync(w, tx)
}
