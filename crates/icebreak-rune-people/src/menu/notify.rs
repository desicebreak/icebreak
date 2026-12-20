//! The notification rows of a place's menu: how long to mute for, the
//! levels, a server's two switches, and a folder's servers, each changing
//! its own.

use icebreak_app_state::AppState;
use icebreak_model::chat::{Muting, NotificationChange, NotifyLevel, ServerNotifications};
use icebreak_text::i18n::tr;

use super::{Act, Check, Row, labels::level_name};
pub use icebreak_rune_kit::ui::menu::Notify;
pub use icebreak_rune_kit::ui::menu::mute_times;
pub use icebreak_rune_kit::ui::menu::mute_times_with;
pub use icebreak_rune_kit::ui::menu::muted_until;
pub use icebreak_rune_kit::ui::menu::until;

/// The three levels, one checked when `shared` says so, then the two
/// switches, ticked as `everyone` and `roles` say, each as `act` makes it.
fn levels_and_switches(
    shared: impl Fn(NotifyLevel) -> bool,
    everyone: bool,
    roles: bool,
    act: fn(NotificationChange) -> Act,
) -> Vec<Row> {
    let mut rows: Vec<Row> = [
        NotifyLevel::All,
        NotifyLevel::Mentions,
        NotifyLevel::Nothing,
    ]
    .into_iter()
    .map(|level| Row {
        check: if shared(level) {
            Check::Current
        } else {
            Check::None
        },
        ..Row::plain(
            act(NotificationChange::Level(Some(level))),
            level_name(level),
        )
    })
    .collect();
    rows.push(Row {
        separated: true,
        check: Check::Box(everyone),
        ..Row::plain(
            act(NotificationChange::SuppressEveryone(!everyone)),
            tr("Suppress @everyone and @here"),
        )
    });
    rows.push(Row {
        check: Check::Box(roles),
        ..Row::plain(
            act(NotificationChange::SuppressRoles(!roles)),
            tr("Suppress all role @mentions"),
        )
    });
    rows
}

/// The levels a server's notification submenu offers, the one that
/// applies checked, then its switches.
pub fn server_levels(known: &ServerNotifications) -> Vec<Row> {
    let current = known.own.level.unwrap_or(known.own.inherited);
    levels_and_switches(
        |level| level == current,
        known.suppress_everyone,
        known.suppress_roles,
        Act::Notify,
    )
}

/// How each of a folder's Discord servers notifies, in the rail's order.
pub type FolderKnown = Vec<(String, Option<ServerNotifications>)>;

/// A folder's notification levels and switches, for all its servers: a
/// level checked when they all have it, a switch ticked when they all have
/// it on, which turns it on for all of them, or off when it was.
pub fn folder_levels(known: &FolderKnown) -> Vec<Row> {
    let known: Vec<_> = known.iter().filter_map(|(_, known)| *known).collect();
    let shared = |level: NotifyLevel| {
        !known.is_empty()
            && known
                .iter()
                .all(|known| known.own.level.unwrap_or(known.own.inherited) == level)
    };
    let everyone = !known.is_empty() && known.iter().all(|known| known.suppress_everyone);
    let roles = !known.is_empty() && known.iter().all(|known| known.suppress_roles);
    levels_and_switches(shared, everyone, roles, Act::Notify)
}

/// When the last of a folder's timed mutes ends, if every server is muted
/// for a time; none while one is muted for good.
pub fn folder_muted_until(known: &FolderKnown) -> Option<u64> {
    known
        .iter()
        .map(|(_, known)| known.and_then(|known| known.own.muted_until))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()
}

/// A folder's menu's last row: Servers, a list of its servers, each
/// saying how it notifies; a click opens it.
pub fn folder_rows(state: &AppState, folder: &str, known: &FolderKnown) -> Vec<Row> {
    let servers: Vec<Row> = state
        .folder_servers(folder)
        .map(|server| {
            let own = known
                .iter()
                .find(|(id, _)| *id == server.id)
                .and_then(|(_, known)| *known);
            let notifies = own.map(|known| {
                let own = known.own;
                if own.muted {
                    own.muted_until
                        .map_or_else(|| tr("Muted").to_owned(), |until| muted_until(until / 1000))
                } else {
                    level_name(own.level.unwrap_or(own.inherited)).to_owned()
                }
            });
            Row {
                subtitle: notifies,
                submenu: own
                    .map(|own| server_choices(&server.id, &own))
                    .unwrap_or_default(),
                ..Row::plain(Act::GoServer, server.name.clone()).key(server.id.clone())
            }
        })
        .collect();
    let mut rows = Vec::new();
    if !servers.is_empty() {
        let count = servers.len();
        rows.push(Row {
            separated: true,
            subtitle: Some(if count == 1 {
                "1 server".to_owned()
            } else {
                format!("{count} servers")
            }),
            submenu: servers,
            ..Row::plain(Act::Event, tr("Servers"))
        });
    }
    // Close all folders, while the rail has one open.
    if !state.open_folders.is_empty() {
        rows.push(Row {
            separated: rows.is_empty(),
            ..Row::plain(Act::CloseFolders, tr("Close all folders"))
        });
    }
    rows
}

/// A folder's server's own choices: mute for each time (or Unmute server
/// while it's muted, saying till when), its levels and its two switches.
/// Each changes that server alone, by its id in the rows' keys.
fn server_choices(server: &str, known: &ServerNotifications) -> Vec<Row> {
    let own = known.own;
    let mut rows: Vec<Row> = if own.muted {
        vec![Row {
            subtitle: own.muted_until.map(|until| muted_until(until / 1000)),
            ..Row::plain(
                Act::NotifyServer(NotificationChange::Mute(Muting::Off)),
                tr("Unmute server"),
            )
        }]
    } else {
        mute_times(Act::NotifyServer)
    };
    let current = own.level.unwrap_or(own.inherited);
    let mut tail = levels_and_switches(
        |level| level == current,
        known.suppress_everyone,
        known.suppress_roles,
        Act::NotifyServer,
    );
    if let Some(first) = tail.first_mut() {
        first.separated = true;
    }
    rows.extend(tail);
    rows.into_iter()
        .map(|row| row.key(server.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_menu_closes_all_folders_while_one_is_open() {
        let mut state = AppState::default();
        assert!(folder_rows(&state, "f", &Vec::new()).is_empty());
        state.open_folders.insert("f".into());
        let rows = folder_rows(&state, "f", &Vec::new());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "Close all folders");
        assert!(matches!(rows[0].act, Act::CloseFolders));
    }
}
