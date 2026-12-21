//! How an entry that is already there starts Icebreak: `--background` right
//! after the program means the tray. Rune writes an entry and says whether it
//! is there but not what its command holds, and the installer's and the iced
//! window's entries have no note of it in `layout.toml` yet, so it is read
//! from the entry once. The entry's own command is the only record.

use icebreak_protocol::desktop::Autostart;

/// How the entry named `name` (the `Run` value on Windows, the app id on
/// Linux) starts Icebreak; the window where it can't be read.
pub(super) fn mode(name: &str) -> Autostart {
    command(name).map_or(Autostart::Window, |command| command_mode(&command))
}

#[cfg(target_os = "linux")]
fn command(app_id: &str) -> Option<String> {
    command_in(directories::BaseDirs::new()?.config_dir(), app_id)
}

/// The command of `app_id`'s autostart entry under the config folder `config`.
#[cfg(target_os = "linux")]
fn command_in(config: &std::path::Path, app_id: &str) -> Option<String> {
    let path = config.join("autostart").join(format!("{app_id}.desktop"));
    freedesktop_desktop_entry::DesktopEntry::from_path::<&str>(path, None)
        .ok()?
        .exec()
        .map(str::to_owned)
}

#[cfg(windows)]
fn command(name: &str) -> Option<String> {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|run| run.get_string(name))
        .ok()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn command(_: &str) -> Option<String> {
    None
}

/// The startup entries we write put the optional tray flag immediately
/// after the executable and before any data-folder argument.
fn command_mode(command: &str) -> Autostart {
    let command = command.trim_start();
    let arguments = if let Some(quoted) = command.strip_prefix('"') {
        let mut escaped = false;
        let end = quoted.find(|character| {
            if escaped {
                escaped = false;
                return false;
            }
            escaped = character == '\\';
            character == '"'
        });
        end.map_or("", |end| &quoted[end + 1..])
    } else {
        command
            .find(char::is_whitespace)
            .map_or("", |end| &command[end..])
    };
    match arguments.split_whitespace().next() {
        Some("--background" | "\"--background\"") => Autostart::Tray,
        _ => Autostart::Window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry as Rune writes it, in the folder Rune writes it to.
    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_entry_rune_writes() {
        let config = tempfile::tempdir().unwrap();
        let autostart = config.path().join("autostart");
        let args = |tray: bool| -> Vec<String> {
            let mut args = if tray {
                vec!["--background".to_owned()]
            } else {
                Vec::new()
            };
            args.extend(["--data-dir".to_owned(), "/home/a/my data".to_owned()]);
            args
        };
        for tray in [true, false] {
            rune::login_item::linux::enable_in_dir(
                &autostart,
                "io.test.App",
                "Test",
                "/opt/Icebreak Builds/icebreak",
                &args(tray),
            )
            .unwrap();
            let command = command_in(config.path(), "io.test.App").unwrap();
            let expected = if tray {
                Autostart::Tray
            } else {
                Autostart::Window
            };
            assert_eq!(command_mode(&command), expected, "{command}");
        }
        assert_eq!(command_in(config.path(), "io.test.Other"), None);
    }

    #[test]
    fn reads_the_startup_mode_from_the_flag_after_the_program() {
        assert_eq!(
            command_mode(r#""C:\Program Files\Icebreak\icebreak.exe" --background"#),
            Autostart::Tray,
        );
        assert_eq!(
            command_mode(r#""/opt/Icebreak \"local\"/icebreak" --background --data-dir /tmp/data"#),
            Autostart::Tray,
        );
        assert_eq!(
            command_mode(r#"icebreak --data-dir "/tmp/ --background files""#),
            Autostart::Window,
        );
    }
}
