//! Test control file (`ICEBREAK_UI_TEST_CONTROL`) for `scripts/ui-session` on
//! the private test display (`ICEBREAK_FRAMEWORK_ISOLATED_DISPLAY=1`).

use std::{path::PathBuf, time::Duration};

use icebreak_core::{
    application::Action,
    chat::{ProfilePicture, ServerPicture},
};
use rune::Tx;

use crate::{look::Look, window::Window};

const EVERY: Duration = Duration::from_millis(500);

/// Returns the control file path only when running on the isolated test display.
pub fn path() -> Option<PathBuf> {
    (std::env::var("ICEBREAK_FRAMEWORK_ISOLATED_DISPLAY").as_deref() == Ok("1"))
        .then(|| std::env::var_os("ICEBREAK_UI_TEST_CONTROL"))
        .flatten()
        .map(PathBuf::from)
}

/// Spawns a background reader that forwards completed lines written to `path`
/// via `send`. What the file holds when it starts is skipped: an Icebreak that
/// restarts itself in place (the tray's Restart, an update) keeps its
/// environment and so this file, and would otherwise run every earlier
/// command again, closing itself into the tray.
pub fn watch(
    runtime: &icebreak_core::runtime::BackgroundRuntime,
    path: PathBuf,
    send: impl Fn(String) + Send + 'static,
) -> icebreak_core::runtime::BackgroundTask<()> {
    runtime.spawn(async move {
        let mut handled = std::fs::read_to_string(&path).map_or(0, |text| backlog(&text));
        loop {
            tokio::time::sleep(EVERY).await;
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            for line in finished_lines(&text, &mut handled) {
                send(line);
            }
        }
    })
}

/// How much of `text` is already written, to its last whole line.
fn backlog(text: &str) -> usize {
    text.rfind('\n').map_or(0, |end| end + 1)
}

fn finished_lines(text: &str, handled: &mut usize) -> Vec<String> {
    let Some(new) = text.get(*handled..) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for line in new.split_inclusive('\n') {
        let Some(command) = line.strip_suffix('\n') else {
            break;
        };
        *handled += line.len();
        lines.push(command.trim_end_matches('\r').to_owned());
    }
    lines
}

pub enum Command {
    Stats,
    Trim,
    Quit,
    Close,
    Destroy,
    Open,
    Hide,
    Show,
    Act(Action),
    Theme(String),
    Unknown,
}

pub fn parse(command: &str) -> Command {
    match command {
        "stats" => Command::Stats,
        "trim" => Command::Trim,
        "quit" => Command::Quit,
        "close" => Command::Close,
        "destroy" => Command::Destroy,
        "open" | "create" => Command::Open,
        "hide" => Command::Hide,
        "show" => Command::Show,
        _ => {
            if let Some(path) = command.strip_prefix("stage ") {
                Command::Act(Action::Stage(vec![PathBuf::from(path)]))
            } else if let Some(path) = command.strip_prefix("stage-aside ") {
                Command::Act(Action::StageAside(vec![PathBuf::from(path)]))
            } else if let Some(rest) = command.strip_prefix("pick ") {
                let (kind, path) = rest.split_once(' ').unwrap_or_default();
                Command::Act(pick(kind, PathBuf::from(path)))
            } else if let Some(id) = command.strip_prefix("theme ") {
                Command::Theme(id.to_owned())
            } else {
                Command::Unknown
            }
        }
    }
}

fn pick(kind: &str, path: PathBuf) -> Action {
    let server = |kind| Action::PickServerPicture {
        kind,
        path: path.clone(),
    };
    match kind {
        "icon" => server(ServerPicture::Icon),
        "server-banner" => server(ServerPicture::Banner),
        "splash" => server(ServerPicture::Splash),
        "role-icon" => server(ServerPicture::RoleIcon),
        "emoji" => server(ServerPicture::Emoji),
        "sticker" => server(ServerPicture::Sticker),
        "banner" => Action::PickProfilePicture {
            kind: ProfilePicture::Banner,
            path,
        },
        _ => Action::PickProfilePicture {
            kind: ProfilePicture::Avatar,
            path,
        },
    }
}

pub fn trim() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: malloc_trim only releases free memory held by the allocator.
        unsafe { malloc_trim(0) };
    }
}

pub fn allocator_stats() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_stats();
        }
        // SAFETY: malloc_stats only reads the allocator's own counters.
        unsafe { malloc_stats() };
    }
}

impl Window {
    pub(crate) fn run_control(&mut self, command: &str, tx: &mut Tx) {
        tracing::info!(command, "test window control");
        match parse(command) {
            Command::Stats => allocator_stats(),
            Command::Trim => trim(),
            Command::Quit => {
                self.around.quit();
                tx.quit();
            }
            Command::Close | Command::Destroy => {
                let _ = self.on_close_request(tx);
                self.around.close_window();
            }
            Command::Open | Command::Show => self.around.open_window(),
            Command::Hide => self.around.close_window(),
            Command::Act(action) => self.dispatch(action),
            Command::Theme(id) => {
                let (resolved, look) = Look::from_id(Some(&id));
                if resolved == id {
                    self.prefs.set_theme(resolved);
                    self.look = look;
                } else {
                    tracing::warn!(id, "no such theme");
                }
            }
            Command::Unknown => tracing::warn!(command, "unknown window control"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_written_lines_wait_for_newline() {
        let mut handled = 0;
        assert_eq!(finished_lines("stats\ntri", &mut handled), ["stats"]);
        assert_eq!(finished_lines("stats\ntrim\n", &mut handled), ["trim"]);
        assert!(finished_lines("stats\ntrim\n", &mut handled).is_empty());
    }

    #[test]
    fn lines_already_in_the_file_at_start_are_not_run_again() {
        let old = "close\nstats\nhalf";
        let mut handled = backlog(old);
        assert_eq!(handled, "close\nstats\n".len());
        assert!(finished_lines(old, &mut handled).is_empty());
        let now = "close\nstats\nhalf done\nopen\n";
        assert_eq!(finished_lines(now, &mut handled), ["half done", "open"]);
        assert_eq!(backlog(""), 0);
    }

    #[test]
    fn parses_ui_session_commands() {
        assert!(matches!(parse("stats"), Command::Stats));
        assert!(matches!(parse("close"), Command::Close));
        assert!(matches!(
            parse("stage testing/a.png"),
            Command::Act(Action::Stage(paths)) if paths == [PathBuf::from("testing/a.png")]
        ));
        assert!(matches!(
            parse("pick banner b.png"),
            Command::Act(Action::PickProfilePicture {
                kind: ProfilePicture::Banner,
                ..
            })
        ));
        assert!(matches!(parse("theme sakura"), Command::Theme(id) if id == "sakura"));
        assert!(matches!(parse("open"), Command::Open));
        assert!(matches!(parse("dance"), Command::Unknown));
    }
}
