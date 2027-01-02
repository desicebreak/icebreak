//! Manage's command permissions: for all of an app's commands or one of
//! them, the roles, members and channels that may use it.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{IntegrationsPage, ServerExtraInput, ServerSettings};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::{CommandOverwrite, CommandScope, ServerIntegration};
use icebreak_rune_kit::{
    form, icons,
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use super::{Drop, send};

/// Discord's ids for everyone in a server and all its channels: its own,
/// and the one before.
fn all(server: &str) -> Option<(String, String)> {
    let id: u64 = server.rsplit(':').next()?.parse().ok()?;
    Some((id.to_string(), id.checked_sub(1)?.to_string()))
}

pub fn commands(
    w: &Window,
    core: &ServerSettings,
    page: &IntegrationsPage,
    app: &ServerIntegration,
) -> El {
    let look = &w.look;
    let part = col()
        .w_full()
        .gap(10.0)
        .child(form::heading(look, tr("Command Permissions")));
    if !w.client.app.may(&core.server, Permission::ManageRoles) {
        return part.child(form::note(
            look,
            tr("Choosing who may use its commands takes the Manage Roles permission."),
        ));
    }
    let rules = match &page.commands {
        None => return part.child(form::note(look, tr("Loading..."))),
        Some(Err(why)) => {
            return part
                .child(form::error(look, why))
                .child(row().child(small_button(
                    look,
                    "server-settings/commands/retry",
                    tr("Try Again"),
                    Kind::Plain,
                    |w| w.dispatch(send(ServerExtraInput::LoadCommands)),
                )));
        }
        Some(Ok(rules)) => rules,
    };
    let Some((everyone, everywhere)) = all(&core.server) else {
        return part;
    };
    let chosen = page.command.as_deref();
    let mut labels = vec![tr("All commands").to_owned()];
    let mut picks = vec![form::act(ServerExtraInput::Command(None), send)];
    for command in &rules.commands {
        // Those with rules of their own stand out.
        let own = rules
            .overwrites
            .get(&command.id)
            .is_some_and(|own| !own.is_empty());
        labels.push(if own {
            fill(tr("{} (its own rules)"), &[&command.name])
        } else {
            command.name.clone()
        });
        picks.push(form::act(
            ServerExtraInput::Command(Some(command.id.clone())),
            send,
        ));
    }
    let at = chosen
        .and_then(|id| rules.commands.iter().position(|one| one.id == id))
        .map_or(0, |at| at + 1);
    let general = page.overwrites(&app.account).unwrap_or_default();
    let own = chosen
        .and_then(|id| page.overwrites(id))
        .unwrap_or(if chosen.is_some() { &[] } else { general });
    let find = |list: &[CommandOverwrite], id: &str| {
        list.iter().find(|one| one.id == id).map(|one| one.allow)
    };
    // What everyone or every channel gets: this command's, else the app's.
    let whole = |id: &str| find(own, id).unwrap_or_else(|| find(general, id).unwrap_or(true));
    let roles = w.client.app.server_roles(&core.server);
    let channels = w.client.app.settings_channels(&core.server, false);

    let mut people = col().w_full().child(rule(
        w,
        page,
        (&everyone, CommandScope::Role),
        "@everyone",
        whole(&everyone),
        false,
    ));
    let mut places = col().w_full().child(rule(
        w,
        page,
        (&everywhere, CommandScope::Channel),
        tr("All channels"),
        whole(&everywhere),
        false,
    ));
    for one in own
        .iter()
        .filter(|one| one.id != everyone && one.id != everywhere)
    {
        let id = one.id.as_str();
        let name = match one.scope {
            CommandScope::Role => roles
                .iter()
                .find(|role| role.id == id)
                .map(|role| role.name.clone()),
            CommandScope::User => w.client.state().person(id).map(|person| person.name),
            CommandScope::Channel => channels
                .iter()
                .find(|(known, _)| known == id)
                .map(|(_, name)| format!("#{name}")),
        }
        .unwrap_or_else(|| id.to_owned());
        let line = rule(w, page, (id, one.scope), &name, one.allow, true);
        if one.scope == CommandScope::Channel {
            places = places.child(line);
        } else {
            people = people.child(line);
        }
    }
    let free = |id: &str| find(own, id).is_none();
    let roles = roles
        .iter()
        .filter(|role| free(&role.id))
        .map(|role| (role.id.clone(), role.name.clone()))
        .collect();
    let places_left = channels
        .iter()
        .filter(|(id, _)| free(id))
        .map(|(id, name)| (id.clone(), format!("#{name}")))
        .collect();
    part.child(form::dropdown(w, Drop::Command, labels, at, picks, true))
        .child(people)
        .child(add(w, page, Drop::CommandRole, CommandScope::Role, roles))
        .child(places)
        .child(add(
            w,
            page,
            Drop::CommandChannel,
            CommandScope::Channel,
            places_left,
        ))
}

fn set(id: &str, scope: CommandScope, allow: Option<bool>) -> ServerExtraInput {
    ServerExtraInput::Overwrite {
        id: id.to_owned(),
        scope,
        allow,
    }
}

/// Whether a role, a member or a channel may use it, and the button that
/// takes the rule away.
fn rule(
    w: &Window,
    page: &IntegrationsPage,
    (id, scope): (&str, CommandScope),
    name: &str,
    allow: bool,
    removable: bool,
) -> El {
    let look = &w.look;
    let key = format!("server-settings/command-rule/{id}");
    let press = (!page.busy).then(|| form::act(set(id, scope, Some(!allow)), send));
    let line = row().w_full().gap(8.0).items_center().child(
        form::switch(look, key.clone(), name, None, allow, press)
            .grow(1.0)
            .w(0.0),
    );
    if !removable {
        return line;
    }
    let gone = set(id, scope, None);
    line.child(icons::icon_button(
        look,
        format!("{key}/remove"),
        &icons::X,
        &fill(tr("Remove {}"), &[&name]),
        Kind::Plain,
        move |w| w.dispatch(send(gone.clone())),
    ))
}

/// A list to give one more role or channel a rule from.
fn add(
    w: &Window,
    page: &IntegrationsPage,
    drop: Drop,
    scope: CommandScope,
    choices: Vec<(String, String)>,
) -> El {
    let title = if scope == CommandScope::Role {
        tr("Add a role")
    } else {
        tr("Add a channel")
    };
    if choices.is_empty() {
        return text("").font(type_::SMALL).h(0.0);
    }
    // The first is the list's own name, and picking it changes nothing.
    let mut labels = vec![title.to_owned()];
    let mut picks = vec![form::act(
        ServerExtraInput::Command(page.command.clone()),
        send,
    )];
    for (id, name) in choices {
        labels.push(name);
        picks.push(form::act(set(&id, scope, Some(true)), send));
    }
    form::dropdown(w, drop, labels, 0, picks, !page.busy)
}
