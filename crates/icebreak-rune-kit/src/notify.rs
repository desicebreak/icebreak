//! Desktop notifications through `rune-notify`: the freedesktop service (or
//! the Flatpak portal) on Linux, toasts on Windows, the notification centre
//! on macOS, iOS and Android. A click on one opens its conversation, or a
//! plugin's button on it hands that plugin the press. The same code runs on
//! each platform.
//!
//! A click on a notification left in the notification centre after Icebreak quit
//! starts it again on Windows, where `Identity::activation` makes each toast
//! open a link on the `icebreak:` scheme (`icebreak://notification/<id>?room=…`)
//! that Rune registers for this program. That link comes to the window like
//! any other (`links.rs`), and [`room_of_link`] reads the conversation from
//! it. Linux has no such link: its servers hand a click back only to the
//! process that posted the notification, and the desktop entry hint only
//! raises an Icebreak that already runs.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use icebreak_protocol::{
    chat::Alert,
    desktop::{Desktop, Heard, Notifier, Tell},
};
use icebreak_text::i18n::tr;
use rune_notify::{Click, Identity, Notification, NotificationImage};

use crate::activation::Token;

/// The user-info key a notification carries its conversation under.
const ROOM: &str = "room";
/// What a plugin's button's id starts with, as the action Rune hands back.
const PLUGIN: &str = "plugin:";
/// The scheme a Windows toast's click arrives on; the one the installer
/// registers for Icebreak's own links.
const ACTIVATION: &str = "icebreak";

/// Gives this process Icebreak's name and icon for its notifications, which
/// Windows needs of an app without a package and Linux reads as the desktop
/// entry. Before the window opens, so Windows groups it under the same ID.
pub fn identity(desktop: &dyn Desktop, root: &Path) {
    let app_id = desktop.app_id();
    if app_id.is_empty() {
        return;
    }
    // The server finds Icebreak's picture through its desktop entry.
    let identity = Identity::new(app_id, "Icebreak").icon_name(app_id);
    // Clicks on toasts that outlive this process start Icebreak again.
    #[cfg(windows)]
    let identity = identity.activation(ACTIVATION);
    #[cfg(windows)]
    let identity = match icon_file(desktop, root) {
        Some(icon) => identity.icon(icon),
        None => identity,
    };
    #[cfg(not(windows))]
    let _ = root;
    if let Err(error) = rune_notify::register(&identity) {
        tracing::warn!(%error, "no desktop notifications");
    }
}

/// Icebreak's icon as a file in the data folder, which a toast takes its
/// picture from, written again only when it differs.
#[cfg(windows)]
fn icon_file(desktop: &dyn Desktop, root: &Path) -> Option<std::path::PathBuf> {
    let png = desktop.notification_icon()?;
    let folder = root.join("notifications");
    let path = folder.join("icon.png");
    let written = || {
        std::fs::create_dir_all(&folder)?;
        if std::fs::read(&path).ok().as_deref() != Some(png) {
            std::fs::write(&path, png)?;
        }
        std::io::Result::Ok(())
    };
    match written() {
        // Toasts take their pictures by absolute paths.
        Ok(()) => Some(std::path::absolute(&path).unwrap_or(path)),
        Err(error) => {
            tracing::warn!(%error, "could not keep the notification icon");
            None
        }
    }
}

/// Shows notifications and tells `tell` which conversation a click on one
/// opens. `token` gets the activation token a Wayland server sends with the
/// click, which lets the window come to the front.
pub fn start(tell: Tell, token: Arc<Token>) -> Box<dyn Notifier> {
    rune_notify::prepare();
    rune_notify::on_click(move |click| {
        let Some(room) = opened(&click) else {
            return;
        };
        if let Some(from) = click.activation_token() {
            token.set(from);
        }
        tell(Heard::Opened(room));
    });
    // Where the count starts: a phone keeps a notification up after its
    // process is gone, and the next process must not take its ID.
    let first = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    Box::new(Toasts {
        made: AtomicU64::new(first),
    })
}

struct Toasts {
    /// Counts those shown: each has an ID of its own, so one doesn't
    /// replace another.
    made: AtomicU64,
}

impl Notifier for Toasts {
    fn show(&self, alert: Alert, text: bool) {
        let id = self.made.fetch_add(1, Ordering::Relaxed);
        if !rune_notify::post(&build(&alert, text, id)) {
            tracing::debug!("no notification service to show a notification");
        }
    }
}

/// The notification for `alert`. On a computer Icebreak plays its own sounds,
/// and rings for a call itself, so it is silent; a phone's app is hidden
/// when it shows one, so the system sounds and vibrates for it.
fn build(alert: &Alert, text: bool, id: u64) -> Notification {
    let mut notification = Notification::new(format!("icebreak-{id}"), alert.title.as_str())
        .body(body(alert, text))
        .info(ROOM, alert.room.as_str())
        .sound(cfg!(any(target_os = "android", target_os = "ios")) && !alert.quiet);
    if let Some(picture) = &alert.picture {
        notification = notification.avatar(NotificationImage::rgba(
            picture.width,
            picture.height,
            picture.rgba.straight_rgba(),
        ));
    }
    if let Some(from) = &alert.plugin {
        // A plugin's buttons, after the notification's own click.
        for (button, label) in &from.buttons {
            notification = notification.action(format!("{PLUGIN}{button}"), label.as_str());
        }
    }
    notification
}

/// The body of a notification: the message, or for privacy only that there
/// is one. A call's says only that it's ringing.
fn body(alert: &Alert, text: bool) -> String {
    if text || alert.call {
        alert.body.clone()
    } else {
        tr("New message").into()
    }
}

/// The conversation a notification's activation link opens (and the plugin
/// button pressed, as [`opened`] writes it), for a link a Windows toast made
/// that started Icebreak or reached it: none for any other link.
pub fn room_of_link(link: &str) -> Option<String> {
    opened(&rune_notify::click_from_url_with_scheme(link, ACTIVATION)?)
}

/// What a click opens: the notification's conversation, and after a unit
/// separator the plugin's button that was pressed, as the window hears it.
fn opened(click: &Click) -> Option<String> {
    let room = click.get(ROOM)?;
    Some(match click.action().and_then(|a| a.strip_prefix(PLUGIN)) {
        Some(button) => format!("{room}\u{1f}{button}"),
        None => room.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(info: &[(&str, &str)]) -> Click {
        Click {
            id: "icebreak-0".into(),
            info: info
                .iter()
                .map(|(key, value)| ((*key).into(), (*value).into()))
                .collect(),
        }
    }

    #[test]
    fn a_click_opens_its_conversation() {
        assert_eq!(opened(&click(&[(ROOM, "riley")])).as_deref(), Some("riley"));
        assert_eq!(opened(&click(&[])), None, "not one of Icebreak's own");
    }

    #[test]
    fn a_toasts_link_opens_its_conversation() {
        let link = "icebreak://notification/icebreak-3?room=riley";
        assert_eq!(room_of_link(link).as_deref(), Some("riley"));
        assert_eq!(
            room_of_link("ICEBREAK://Notification/icebreak-3?room=a%20b").as_deref(),
            Some("a b")
        );
        assert_eq!(room_of_link("icebreak://channels/1/2"), None);
        assert_eq!(room_of_link("discord://-/library"), None);
        assert_eq!(
            room_of_link("icebreak://notification/icebreak-3"),
            None,
            "not Icebreak's own"
        );
    }

    #[test]
    fn a_plugin_button_names_its_notification_and_the_button() {
        let pressed = click(&[
            (ROOM, "icebreak:plugin-alert:3"),
            ("rune.action", "plugin:ok"),
        ]);
        assert_eq!(
            opened(&pressed).as_deref(),
            Some("icebreak:plugin-alert:3\u{1f}ok")
        );
    }

    #[test]
    fn the_body_says_only_that_there_is_a_message_for_privacy() {
        let mut alert = Alert {
            room: "r".into(),
            title: "Riley".into(),
            body: "the secret".into(),
            picture: None,
            call: false,
            from: None,
            mention: false,
            quiet: false,
            volume: None,
            plugin: None,
        };
        assert_eq!(body(&alert, true), "the secret");
        assert_eq!(body(&alert, false), "New message");
        alert.call = true;
        assert_eq!(body(&alert, false), "the secret", "a call says it rings");
    }
}
