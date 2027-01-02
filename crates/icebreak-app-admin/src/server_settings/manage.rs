//! Manage on Integrations: a Twitch or YouTube integration's rules, and who
//! may use an app's commands. Each change is sent as it's made.

use icebreak_app_state::state::server_settings::extras::{IntegrationsPage, ServerExtraInput};
use icebreak_protocol::chat::{CommandOverwrite, CommandScope, ServerSettingsExtraAction};

/// What `input` asks of Discord; `roles` says whether this account may
/// manage roles, which an app's commands take.
pub(super) fn input(
    page: &mut IntegrationsPage,
    input: ServerExtraInput,
    roles: bool,
) -> Option<ServerSettingsExtraAction> {
    if let ServerExtraInput::Manage(id) = input {
        page.managing = id;
        page.removing = false;
        page.command = None;
        page.commands = None;
        return load(page, roles);
    }
    if let ServerExtraInput::Command(command) = input {
        page.command = command;
        return None;
    }
    if page.busy {
        return None;
    }
    let action = match input {
        ServerExtraInput::LoadCommands => {
            page.commands = None;
            return load(page, roles);
        }
        ServerExtraInput::ConnectService { kind, id } => {
            page.connectable()
                .find(|account| account.kind == kind && account.id == id)?;
            ServerSettingsExtraAction::ConnectService { kind, id }
        }
        ServerExtraInput::SyncService => {
            let app = page.managed().filter(|app| app.rules.is_some())?;
            ServerSettingsExtraAction::SyncService { id: app.id.clone() }
        }
        ServerExtraInput::ServiceRules(rules) => {
            let app = page.managed()?;
            app.rules.filter(|known| *known != rules)?;
            ServerSettingsExtraAction::ModifyService {
                id: app.id.clone(),
                rules,
            }
        }
        ServerExtraInput::Overwrite { id, scope, allow } if roles => {
            let app = page.managed()?.account.clone();
            let command = page.command.clone().unwrap_or_else(|| app.clone());
            let known = page.overwrites(&command)?;
            let overwrites = changed(known, id, scope, allow);
            if overwrites == known {
                return None;
            }
            ServerSettingsExtraAction::SetCommand {
                app,
                command,
                overwrites,
            }
        }
        _ => return None,
    };
    page.busy = true;
    Some(action)
}

/// Asks for the commands of the app Manage shows, when it has any.
fn load(page: &IntegrationsPage, roles: bool) -> Option<ServerSettingsExtraAction> {
    let app = page.managed().filter(|app| roles && app.has_commands())?;
    Some(ServerSettingsExtraAction::LoadCommands {
        app: app.account.clone(),
    })
}

/// `known` with what it says of one role, member or channel set, or taken
/// out.
fn changed(
    known: &[CommandOverwrite],
    id: String,
    scope: CommandScope,
    allow: Option<bool>,
) -> Vec<CommandOverwrite> {
    let mut list = known.to_vec();
    let at = list.iter().position(|one| one.id == id);
    match (at, allow) {
        (Some(at), Some(allow)) => list[at].allow = allow,
        (Some(at), None) => {
            list.remove(at);
        }
        (None, Some(allow)) => list.push(CommandOverwrite { id, scope, allow }),
        (None, None) => {}
    }
    list
}
