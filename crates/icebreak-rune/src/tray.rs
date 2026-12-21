//! Icebreak's icon in the system tray through Rune's `Tray`: a
//! StatusNotifierItem with its menu on Linux, a notification-area icon on
//! Windows, a status item on macOS. It keeps Icebreak running with the window
//! closed; clicking it opens the window, and its menu opens Icebreak, leaves
//! a call, checks for updates, restarts and quits. The icon's pictures are
//! drawn by the root crate (`Desktop::tray_icons`).

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    sync::Arc,
};

use icebreak_protocol::desktop::{Desktop, Heard, IconChoice, IconTarget, Tell, TrayChoice};
use icebreak_text::i18n::tr;
use rune::{TrayEvent, TrayIcon, TrayItem, TraySpec};

use icebreak_rune_kit::activation::Token;

/// The sizes the icon is drawn at; the host picks the nearest.
const SIZES: &[u32] = if cfg!(windows) {
    &[16, 20, 24, 32, 48]
} else if cfg!(target_os = "macos") {
    &[22, 44]
} else {
    &[32, 64]
};

const OPEN: &str = "open";
const DISCONNECT: &str = "disconnect";
const CHECK_FOR_UPDATES: &str = "check-for-updates";
const RESTART: &str = "restart";
const QUIT: &str = "quit";

/// Puts Icebreak's icon in the tray, telling `tell` what the person picks.
/// None where there's no tray or its icon can't be drawn.
pub fn start(
    desktop: Arc<dyn Desktop>,
    tell: Tell,
    root: &Path,
    source: IconTarget,
    choice: &IconChoice,
    token: Arc<Token>,
) -> Option<Box<dyn icebreak_protocol::desktop::Tray>> {
    let Some(icon) = icon(desktop.as_ref(), root, source, choice, false) else {
        tracing::info!("no tray icon: Icebreak's picture could not be drawn");
        return None;
    };
    let spec = TraySpec::new("icebreak", "Icebreak", icon)
        .tooltip(tooltip(false))
        .menu(menu(false));
    let tray = rune::Tray::new(spec, move |event| {
        if let Some(heard) = heard(event, &token) {
            tell(heard);
        }
    });
    match tray {
        Ok(tray) => Some(Box::new(Shown {
            tray,
            desktop,
            art: RefCell::new((root.to_owned(), source, choice.clone())),
            unread: Cell::new(false),
            call: Cell::new(false),
        })),
        Err(error) => {
            tracing::info!(%error, "no tray icon; closing the window quits Icebreak");
            None
        }
    }
}

struct Shown {
    tray: rune::Tray,
    desktop: Arc<dyn Desktop>,
    /// What the icon is drawn from, for the dot coming and going.
    art: RefCell<(PathBuf, IconTarget, IconChoice)>,
    unread: Cell<bool>,
    call: Cell<bool>,
}

impl Shown {
    fn redraw(&self) {
        let (root, source, choice) = &*self.art.borrow();
        let unread = self.unread.get();
        if let Some(icon) = icon(self.desktop.as_ref(), root, *source, choice, unread)
            && let Err(error) = self.tray.set_icon(icon)
        {
            tracing::debug!(%error, "could not change the tray icon");
        }
        self.tray.set_tooltip(tooltip(unread));
    }
}

impl icebreak_protocol::desktop::Tray for Shown {
    /// The host shows the icon now. Until Linux's bus says which, it does:
    /// the icon appears once a host starts, and `HostChanged` tells if none.
    fn available(&self) -> bool {
        self.tray.host_shown().unwrap_or(true)
    }

    fn show(&self, unread: bool, call: bool) {
        if self.unread.replace(unread) != unread {
            self.redraw();
        }
        if self.call.replace(call) != call {
            self.tray.set_menu(menu(call));
        }
    }

    fn set_icon(&self, root: &Path, source: IconTarget, choice: &IconChoice) {
        *self.art.borrow_mut() = (root.to_owned(), source, choice.clone());
        self.redraw();
    }
}

/// Icebreak's icon with or without its unread dot, in each of [`SIZES`].
fn icon(
    desktop: &dyn Desktop,
    root: &Path,
    source: IconTarget,
    choice: &IconChoice,
    unread: bool,
) -> Option<TrayIcon> {
    let mut frames = desktop
        .tray_icons(root, source, choice, unread, SIZES)
        .into_iter();
    let (pixels, width, height) = frames.next()?;
    Some(frames.fold(
        TrayIcon::rgba(width, height, pixels),
        |icon, (pixels, width, height)| icon.with_rgba(width, height, pixels),
    ))
}

fn tooltip(unread: bool) -> String {
    if unread {
        format!("Icebreak: {}", tr("Unread messages"))
    } else {
        "Icebreak".into()
    }
}

/// Open Icebreak, Disconnect in a call, then Check for updates and Restart,
/// then Quit.
fn menu(call: bool) -> Vec<TrayItem> {
    let item = |id: &str, label: &str| TrayItem::Action {
        id: id.into(),
        label: label.into(),
        enabled: true,
    };
    let mut menu = vec![item(OPEN, tr("Open Icebreak"))];
    if call {
        menu.push(item(DISCONNECT, tr("Disconnect")));
    }
    menu.push(TrayItem::Separator);
    menu.push(item(CHECK_FOR_UPDATES, tr("Check for updates")));
    menu.push(item(RESTART, tr("Restart Icebreak")));
    menu.push(TrayItem::Separator);
    menu.push(item(QUIT, tr("Quit")));
    menu
}

/// What the window hears of the tray, from the tray's own thread.
fn heard(event: TrayEvent, token: &Token) -> Option<Heard> {
    Some(Heard::Tray(match event {
        TrayEvent::Activate { token: from } => {
            // KDE Plasma sends one with a click on the icon; most other
            // trays, such as Waybar, send none.
            if let Some(from) = from {
                token.set(&from);
            }
            TrayChoice::Open
        }
        TrayEvent::Menu(id) => match id.as_str() {
            OPEN => TrayChoice::Open,
            DISCONNECT => TrayChoice::Disconnect,
            CHECK_FOR_UPDATES => TrayChoice::CheckForUpdates,
            RESTART => TrayChoice::Restart,
            QUIT => TrayChoice::Quit,
            _ => return None,
        },
        // A tray came or went, which decides what closing the window does.
        TrayEvent::HostChanged(_) => TrayChoice::Available,
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[TrayItem]) -> Vec<&str> {
        items
            .iter()
            .filter_map(|item| match item {
                TrayItem::Action { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn disconnect_is_in_the_menu_only_in_a_call() {
        assert_eq!(
            labels(&menu(false)),
            [OPEN, CHECK_FOR_UPDATES, RESTART, QUIT]
        );
        assert_eq!(
            labels(&menu(true)),
            [OPEN, DISCONNECT, CHECK_FOR_UPDATES, RESTART, QUIT]
        );
    }

    #[test]
    fn what_the_tray_says_is_what_the_window_hears() {
        let token = Token::default();
        let tray = |event| match heard(event, &token) {
            Some(Heard::Tray(choice)) => Some(choice),
            _ => None,
        };
        assert_eq!(
            tray(TrayEvent::Menu(DISCONNECT.into())),
            Some(TrayChoice::Disconnect)
        );
        assert_eq!(tray(TrayEvent::Menu(QUIT.into())), Some(TrayChoice::Quit));
        assert_eq!(tray(TrayEvent::Menu("other".into())), None);
        assert_eq!(
            tray(TrayEvent::HostChanged(false)),
            Some(TrayChoice::Available)
        );
        assert_eq!(tray(TrayEvent::MenuOpened), None);
    }

    #[test]
    fn a_click_hands_over_its_activation_token_once() {
        let token = Token::default();
        let event = TrayEvent::Activate {
            token: Some("abc".into()),
        };
        assert!(matches!(
            heard(event, &token),
            Some(Heard::Tray(TrayChoice::Open))
        ));
        assert_eq!(token.take().as_deref(), Some("abc"));
        assert_eq!(token.take(), None);
    }
}
