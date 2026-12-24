//! User Settings' pages for the desktop around the window: Notifications,
//! and Window's starting and closing (starting with the computer, closing
//! into the tray) and Discord's links. What the desktop says of starting
//! at sign-in and of the links is read as Settings opens, not each frame,
//! as it reads files.

use crate::autostart::WindowAutostart;
use crate::desktop_scheme::AroundDesktopScheme;
use crate::desktop_scheme::WindowDesktopScheme;
use icebreak_protocol::desktop::Autostart;
use icebreak_text::i18n::{self, tr};
use rune::{El, col};

use super::{
    catalog::{Card, Key},
    form::{self, Words},
    restore::plain_flag,
    search::keeps_connected,
    voice::linked,
};
pub use icebreak_rune_kit::ui::settings::Platform;
use icebreak_rune_kit::window::Window;

pub trait WindowSettingsDesktop {
    /// Reads what the desktop says of starting at sign-in and the links.
    fn read_platform(&mut self);
    fn set_autostart(&mut self, mode: Autostart);
    fn set_discord_links(&mut self, on: bool);
}

impl WindowSettingsDesktop for Window {
    fn read_platform(&mut self) {
        let autostart = self.read_autostart();
        self.settings.platform = Platform {
            autostart,
            discord_links: self.around.discord_links(),
        };
    }

    fn set_autostart(&mut self, mode: Autostart) {
        self.change_autostart(mode);
        self.read_platform();
    }

    fn set_discord_links(&mut self, on: bool) {
        self.change_discord_links(on);
    }
}

/// Notifications: desktop notifications, what they show, and on Windows
/// the taskbar's flash.
pub(super) fn notifications_page(w: &Window) -> El {
    let prefs = &w.prefs;
    let on = prefs.notifications;
    let rules = if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix)
        && linked(w)
    {
        tr("Each Discord server's notification settings and your Matrix notification rules decide")
    } else if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix) {
        tr("Your Matrix notification rules decide")
    } else {
        tr("Each Discord server's notification settings decide")
    };
    let more = i18n::fill(
        tr("{} which messages notify: usually DMs and mentions."),
        &[&rules],
    );
    let mut rows = vec![form::switch_with(
        w,
        "settings/notifications",
        Key::Notifications,
        Words {
            more: Some(&more),
            ..Words::default()
        },
        on,
        |w| {
            let on = !w.prefs.notifications;
            w.prefs.set_notifications(on);
        },
    )];
    if on {
        rows.push(form::switch(
            w,
            "settings/notification-text",
            Key::NotificationText,
            prefs.notification_text,
            |w| {
                let on = !w.prefs.notification_text;
                w.prefs.set_notification_text(on);
            },
        ));
    } else {
        rows.push(form::setting(
            w,
            "settings/notification-text",
            Key::NotificationText,
            Some(form::pill(w, prefs.notification_text)),
        ));
        rows.push(form::note(
            w,
            if cfg!(desktop) {
                tr("Desktop notifications are off.")
            } else {
                tr("Notifications are off.")
            },
        ));
    }
    if w.around.phone.system.is_some() {
        phone_rows(w, &mut rows);
    }
    if cfg!(windows) {
        rows.push(flag_switch(w, "settings/flash-taskbar", Key::FlashTaskbar));
    }
    col()
        .w_full()
        .child(form::card(w, Card::Notifications, rows))
}

/// A phone's background connection, and what its alerts can and can't do.
fn phone_rows(w: &Window, rows: &mut Vec<El>) {
    if !keeps_connected(w) {
        rows.push(form::note(
            w,
            tr("This phone stops Icebreak in the background, so nothing notifies you until you open it."),
        ));
        return;
    }
    let kept = w.prefs.background_connection;
    rows.push(form::switch(
        w,
        "settings/background-connection",
        Key::BackgroundConnection,
        kept,
        |w| {
            let on = !w.prefs.background_connection;
            w.prefs.set_background_connection(on);
        },
    ));
    rows.push(form::note(
        w,
        if kept {
            tr("Notifications stop after a restart or a force stop until you open Icebreak, and can be late while the phone sleeps. Fluxer doesn't send any.")
        } else {
            tr("While this is off, nothing notifies you while Icebreak is in the background.")
        },
    ));
}

/// A switch kept under its `layout.toml` key alone.
pub(super) fn flag_switch(w: &Window, id: &str, key: Key) -> El {
    let (name, default) = plain_flag(w, key).unwrap_or(("", false));
    form::switch(w, id, key, w.prefs.flag(name, default), move |w| {
        w.prefs.toggle(name, default);
    })
}

/// Window: the desktop's icons, the see-through window, and how Icebreak
/// starts and closes.
pub(super) fn window_page(w: &Window) -> El {
    col()
        .w_full()
        .gap(16.0)
        .child(super::theme::window_cards(w))
        .child(startup_card(w))
}

/// Starting with the computer (Discord's two startup switches, where the
/// desktop has a startup entry), closing to the tray, and a second
/// Icebreak.
fn startup_card(w: &Window) -> El {
    let platform = w.settings.platform;
    let mut rows = Vec::new();
    if let Some(start) = platform.autostart {
        let open = start != Autostart::Off;
        let minimized = start == Autostart::Tray;
        rows.push(form::switch(
            w,
            "settings/open-on-startup",
            Key::OpenOnStartup,
            open,
            move |w| {
                let open = w.settings.platform.autostart != Some(Autostart::Off);
                w.set_autostart(if open {
                    Autostart::Off
                } else {
                    Autostart::Window
                });
            },
        ));
        if open {
            rows.push(form::switch(
                w,
                "settings/start-minimized",
                Key::StartMinimized,
                minimized,
                |w| {
                    let minimized = w.settings.platform.autostart == Some(Autostart::Tray);
                    w.set_autostart(if minimized {
                        Autostart::Window
                    } else {
                        Autostart::Tray
                    });
                },
            ));
        } else {
            rows.push(form::setting(
                w,
                "settings/start-minimized",
                Key::StartMinimized,
                Some(form::pill(w, false)),
            ));
            rows.push(form::note(
                w,
                tr("Icebreak doesn't open when your computer starts."),
            ));
        }
    }
    let tray_hint = (!w.around.tray_available() && w.around.has_window()).then_some(tr(
        "No system tray is running, so closing the window quits Icebreak.",
    ));
    rows.push(form::switch_with(
        w,
        "settings/close-to-tray",
        Key::CloseToTray,
        Words {
            hint: tray_hint,
            ..Words::default()
        },
        w.prefs.close_to_tray,
        |w| {
            let on = !w.prefs.close_to_tray;
            w.prefs.set_close_to_tray(on);
        },
    ));
    rows.push(flag_switch(
        w,
        "settings/multiple-windows",
        Key::MultipleWindows,
    ));
    form::card(w, Card::Startup, rows)
}
