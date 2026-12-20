//! Starting Icebreak when the person signs in, through Rune's login item
//! (`rune::login_item`): an XDG autostart entry on Linux, a `Run` value on
//! Windows and the bundle's login item on macOS. The entry is the setting,
//! so one turned off in Task Manager or a deleted file shows as off here.
//!
//! The entries are the ones the iced window and the installer write, so a
//! person who had Icebreak start at sign-in has one entry and not two: on
//! Linux Rune names its file `<app id>.desktop`, as the iced window did, and
//! on Windows the `Run` value is `Icebreak`, which
//! is the installer's too (Rune names it by the app id, which here is the
//! reverse-DNS one the desktop entry has). Starting in the tray adds
//! `--background`, and a start from another data folder keeps
//! `--data-dir`, as before.
//!
//! Rune says whether an entry is there, not which arguments it has, so
//! whether it starts in the tray is kept in `layout.toml` (`autostart_tray`);
//! an entry that has no such note yet (the installer's, which starts in the
//! tray) is read once from its command (`legacy`).
//!
//! An entry that is there is written again at each start
//! ([`Window::refresh_autostart`]), so it names this Icebreak after its folder
//! moved or an update replaced it. On Windows, turning it on also turns it on
//! in Task Manager's Startup apps, where Rune leaves a person's "off" standing
//! (`windows_approval`).

use std::ffi::OsString;

use icebreak_core::desktop::Autostart;
use rune::login_item::{self, LoginItemOptions, LoginItemStatus};

use icebreak_rune_kit::window::Window;

#[path = "autostart/legacy.rs"]
mod legacy;

/// What starts Icebreak at sign-in: `--background` for the tray, and the data
/// folder this start was given, made absolute as the entry runs from
/// elsewhere.
fn launch_args(mode: Autostart, process: impl IntoIterator<Item = OsString>) -> Vec<String> {
    let mut args = Vec::new();
    if mode == Autostart::Tray {
        args.push("--background".to_owned());
    }
    let mut process = process.into_iter();
    if process.any(|argument| argument == "--data-dir")
        && let Some(folder) = process.next()
    {
        match std::path::absolute(&folder)
            .map_err(|error| error.to_string())
            .and_then(|folder| {
                folder
                    .into_os_string()
                    .into_string()
                    .map_err(|folder| format!("{folder:?} isn't valid Unicode"))
            }) {
            Ok(folder) => args.extend(["--data-dir".to_owned(), folder]),
            Err(error) => {
                tracing::warn!(%error, "the data folder is left out of starting at sign-in");
            }
        }
    }
    args
}

/// The `Run` value's name on Windows, which the installer writes too; on
/// Linux the app id names the entry's file.
fn entry_name(app_id: &str) -> &str {
    if cfg!(windows) { "Icebreak" } else { app_id }
}

fn options(app_id: &str, mode: Autostart) -> LoginItemOptions {
    let app_id = entry_name(app_id);
    let mut options = LoginItemOptions::new().display_name("Icebreak");
    if !app_id.is_empty() {
        options = options.app_id(app_id);
    }
    options.args(launch_args(mode, std::env::args_os().skip(1)))
}

pub(crate) trait WindowAutostart {
    fn autostart_options(&self, mode: Autostart) -> LoginItemOptions;
    /// How Icebreak starts at sign-in, or none where it can't, in the
    /// preview, or without a window to ask for it.
    fn read_autostart(&mut self) -> Option<Autostart>;
    /// How the entry the old name made starts Icebreak, as `layout.json` says
    /// or else as the entry does.
    fn legacy_entry_mode(&self) -> Autostart;
    /// Whether an entry that is there starts in the tray: as it was last
    /// set here, or else as the entry says.
    fn entry_mode(&mut self) -> Autostart;
    /// Changes how Icebreak starts at sign-in.
    fn change_autostart(&mut self, mode: Autostart);
    /// Writes an entry that is there again, as it starts now: this Icebreak's
    /// path, and the data folder this start has.
    fn refresh_autostart(&mut self);
}

impl WindowAutostart for Window {
    fn autostart_options(&self, mode: Autostart) -> LoginItemOptions {
        options(self.around.desktop().app_id(), mode)
    }

    fn read_autostart(&mut self) -> Option<Autostart> {
        if !self.around.has_window() || self.client.state().preview {
            return None;
        }
        match login_item::status_with(&self.autostart_options(Autostart::Window)) {
            LoginItemStatus::Enabled => Some(self.entry_mode()),
            // Turned off in Task Manager or macOS' settings.
            LoginItemStatus::Disabled | LoginItemStatus::RequiresApproval => Some(Autostart::Off),
            // An entry the old name made is the setting until Icebreak's own
            // replaces it (`refresh_autostart`).
            LoginItemStatus::NotFound if crate::areas::settings::legacy::autostart_exists() => {
                Some(self.legacy_entry_mode())
            }
            LoginItemStatus::NotFound | LoginItemStatus::Unsupported => None,
        }
    }

    fn legacy_entry_mode(&self) -> Autostart {
        let tray = self.prefs.autostart_tray.unwrap_or_else(|| {
            legacy::mode(crate::areas::settings::legacy::autostart_name()) == Autostart::Tray
        });
        if tray {
            Autostart::Tray
        } else {
            Autostart::Window
        }
    }

    fn entry_mode(&mut self) -> Autostart {
        let tray = self.prefs.autostart_tray.unwrap_or_else(|| {
            let tray = legacy::mode(entry_name(self.around.desktop().app_id())) == Autostart::Tray;
            self.prefs.set_autostart_tray(tray);
            tray
        });
        if tray {
            Autostart::Tray
        } else {
            Autostart::Window
        }
    }

    fn change_autostart(&mut self, mode: Autostart) {
        if !self.around.has_window() {
            return;
        }
        let options = self.autostart_options(mode);
        let result = match mode {
            Autostart::Off => login_item::disable_with(&options),
            Autostart::Window | Autostart::Tray => login_item::enable_with(&options),
        };
        match result {
            Ok(_) => {
                crate::areas::settings::legacy::remove_autostart();
                windows_approval(entry_name(self.around.desktop().app_id()));
                if mode != Autostart::Off {
                    self.prefs.set_autostart_tray(mode == Autostart::Tray);
                }
            }
            Err(error) => tracing::warn!(%error, "could not change starting at sign-in"),
        }
    }

    fn refresh_autostart(&mut self) {
        if !self.around.has_window() || self.client.state().preview {
            return;
        }
        let status = login_item::status_with(&self.autostart_options(Autostart::Window));
        let old = status == LoginItemStatus::NotFound
            && crate::areas::settings::legacy::autostart_exists();
        if status != LoginItemStatus::Enabled && !old {
            return;
        }
        let mode = if old {
            self.legacy_entry_mode()
        } else {
            self.entry_mode()
        };
        if let Err(error) = login_item::enable_with(&self.autostart_options(mode)) {
            tracing::warn!(%error, "could not update starting at sign-in");
        } else {
            // Icebreak's entry replaces the one the old name made.
            crate::areas::settings::legacy::remove_autostart();
        }
    }
}

/// Task Manager keeps an entry a person turned off in its own list, which
/// Rune's status reads as needing approval. Turning the entry on or off here
/// clears that, so the choice made last is the one that stands.
#[cfg(windows)]
fn windows_approval(name: &str) {
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    let removed = windows_registry::CURRENT_USER
        .options()
        .read()
        .write()
        .open(APPROVED)
        .and_then(|key| key.remove_value(name));
    // A value that was never there needs no clearing.
    if let Err(error) = removed
        && error.code().0 != 0x8007_0002_u32 as i32
    {
        tracing::debug!(%error, "could not clear Task Manager's note on starting at sign-in");
    }
}

#[cfg(not(windows))]
fn windows_approval(_name: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_tray_adds_background_and_the_folder_stays() {
        assert!(launch_args(Autostart::Window, arguments(&[])).is_empty());
        assert_eq!(
            launch_args(Autostart::Tray, arguments(&["--preview"])),
            ["--background"]
        );
        let folder = std::path::absolute("data").unwrap();
        assert_eq!(
            launch_args(Autostart::Tray, arguments(&["--data-dir", "data"])),
            [
                "--background".to_owned(),
                "--data-dir".to_owned(),
                folder.to_string_lossy().into_owned()
            ]
        );
    }

    #[test]
    fn a_data_folder_flag_without_a_folder_is_left_out() {
        assert!(launch_args(Autostart::Window, arguments(&["--data-dir"])).is_empty());
    }
}
