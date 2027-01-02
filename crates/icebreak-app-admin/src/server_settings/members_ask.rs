//! What Members asks before it does it: pruning, and banning the ticked
//! members or giving them a role; and the switch that lists Members over
//! the server's channels.

use super::*;
use icebreak_app_state::state::BAN_HISTORY;
use icebreak_app_state::state::server_settings::{MembersAsk, MembersDialog, PRUNE_DAYS};
use icebreak_protocol::chat::{MembersAction, MembersOutcome, PruneQuery};

/// What the window asks of this area.
pub trait ServerSettingsMembersAskQueries {
    /// Whether this account may prune a server: Manage Server and Kick
    /// Members, or Administrator where the server asks for it.
    fn may_prune(&self, server: &str) -> bool;
    /// Whether it may ban several members of a server at once, which takes
    /// Manage Server besides Ban Members.
    fn may_bulk_ban(&self, server: &str) -> bool;
    /// The roles it may give members of a server by hand, by id and name,
    /// highest first.
    fn givable_roles(&self, server: &str) -> Vec<(String, String)>;
}

#[doc(hidden)]
pub trait ServerSettingsMembersAskActions {
    /// What's done in Members' questions, or opens one.
    fn ask_members(&mut self, input: MemberInput) -> Vec<Effect>;
    /// What something Members did came to.
    fn members_done(
        &mut self,
        server: String,
        action: MembersAction,
        result: Result<MembersOutcome, String>,
    ) -> Vec<Effect>;
}

impl ServerSettingsMembersAskQueries for Application {
    fn may_prune(&self, server: &str) -> bool {
        let strict = match self.state.server_settings.as_ref().map(|open| &open.page) {
            Some(Some(Page::Members(page))) => page
                .settings
                .as_ref()
                .is_some_and(|settings| settings.has("PRUNE_REQUIRES_ADMIN")),
            _ => false,
        };
        self.may(server, Permission::Administrator)
            || !strict
                && self.may(server, Permission::ManageServer)
                && self.may(server, Permission::Kick)
    }

    fn may_bulk_ban(&self, server: &str) -> bool {
        self.may(server, Permission::Ban) && self.may(server, Permission::ManageServer)
    }

    fn givable_roles(&self, server: &str) -> Vec<(String, String)> {
        let directory = self.state.directory_of(server);
        directory
            .server_roles(server)
            .into_iter()
            .filter(|role| directory.may_grant(server, &role.id))
            .map(|role| (role.id, role.name))
            .collect()
    }
}

impl ServerSettingsMembersAskActions for Application {
    fn ask_members(&mut self, input: MemberInput) -> Vec<Effect> {
        let Some(settings) = self.state.server_settings.as_ref() else {
            return vec![];
        };
        let server = settings.server.clone();
        // Who of those ticked this account outranks, for the ban it asks.
        let bannable = match (&input, &settings.page) {
            (MemberInput::AskBan, Some(Page::Members(page))) if self.may_bulk_ban(&server) => {
                let directory = self.state.directory_of(&server);
                page.members
                    .iter()
                    .filter(|member| page.selected.contains(&member.person.id))
                    .filter(|member| directory.outranks(&server, &member.person.id, &member.roles))
                    .map(|member| member.person.id.clone())
                    .collect()
            }
            _ => vec![],
        };
        let may_prune = self.may_prune(&server);
        let may_manage = self.may(&server, Permission::ManageServer);
        let roles = match input {
            MemberInput::AskRole | MemberInput::PickRole(_) => self.givable_roles(&server),
            _ => vec![],
        };
        let Some(Page::Members(page)) = self
            .state
            .server_settings
            .as_mut()
            .and_then(|settings| settings.page.as_mut())
        else {
            return vec![];
        };
        let act = |action| {
            vec![Effect::Backend(Command::Server(
                ServerCommand::MembersAction {
                    server: server.clone(),
                    action,
                },
            ))]
        };
        let open = |ask| {
            Some(MembersDialog {
                ask,
                sending: false,
                error: None,
            })
        };
        match input {
            MemberInput::ShowInChannels => {
                let Some(on) = page.in_channels().filter(|_| may_manage && !page.switching) else {
                    return vec![];
                };
                page.switching = true;
                return act(MembersAction::ShowInChannels(!on));
            }
            MemberInput::AskPrune if may_prune => {
                let query = PruneQuery {
                    days: PRUNE_DAYS[1],
                    roles: vec![],
                };
                page.dialog = open(MembersAsk::Prune {
                    query: query.clone(),
                    count: None,
                });
                return act(MembersAction::PruneCount(query));
            }
            MemberInput::AskBan if !bannable.is_empty() => {
                page.dialog = open(MembersAsk::Ban {
                    users: bannable,
                    history: 0,
                });
            }
            MemberInput::AskRole if !roles.is_empty() && !page.selected.is_empty() => {
                page.dialog = open(MembersAsk::Role(None));
            }
            MemberInput::PruneDays(_) | MemberInput::PruneRole(_) => {
                let Some(MembersDialog {
                    ask: MembersAsk::Prune { query, count },
                    sending: false,
                    error,
                }) = &mut page.dialog
                else {
                    return vec![];
                };
                match input {
                    MemberInput::PruneDays(days) if PRUNE_DAYS.contains(&days) => query.days = days,
                    MemberInput::PruneRole(role) => {
                        match query.roles.iter().position(|known| *known == role) {
                            Some(at) => {
                                query.roles.remove(at);
                            }
                            None => query.roles.push(role),
                        }
                    }
                    _ => return vec![],
                }
                // Nothing is pruned before this count comes.
                *count = None;
                *error = None;
                return act(MembersAction::PruneCount(query.clone()));
            }
            MemberInput::BanHistory(at) if at < BAN_HISTORY.len() => {
                if let Some(MembersDialog {
                    ask: MembersAsk::Ban { history, .. },
                    sending: false,
                    ..
                }) = &mut page.dialog
                {
                    *history = at;
                }
            }
            MemberInput::PickRole(role) if roles.iter().any(|(id, _)| *id == role) => {
                if let Some(MembersDialog {
                    ask: MembersAsk::Role(chosen),
                    sending: false,
                    ..
                }) = &mut page.dialog
                {
                    *chosen = Some(role);
                }
            }
            MemberInput::Confirm(reason) => {
                let Some(dialog) = page.dialog.as_mut().filter(|dialog| !dialog.sending) else {
                    return vec![];
                };
                let action = match &dialog.ask {
                    MembersAsk::Prune {
                        query,
                        count: Some(1..),
                    } => MembersAction::Prune(query.clone()),
                    MembersAsk::Ban { users, history } => MembersAction::Ban {
                        users: users.clone(),
                        delete_seconds: BAN_HISTORY[*history],
                        reason,
                    },
                    MembersAsk::Role(Some(role)) => MembersAction::GiveRole {
                        role: role.clone(),
                        // Those who hold it already need nothing.
                        users: page
                            .members
                            .iter()
                            .filter(|member| page.selected.contains(&member.person.id))
                            .filter(|member| !member.roles.contains(role))
                            .map(|member| member.person.id.clone())
                            .collect(),
                    },
                    _ => return vec![],
                };
                dialog.sending = true;
                dialog.error = None;
                return act(action);
            }
            MemberInput::Cancel if page.dialog.as_ref().is_some_and(|dialog| !dialog.sending) => {
                page.dialog = None;
            }
            _ => {}
        }
        vec![]
    }

    fn members_done(
        &mut self,
        server: String,
        action: MembersAction,
        result: Result<MembersOutcome, String>,
    ) -> Vec<Effect> {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.server == server)
        else {
            return vec![];
        };
        let Some(Page::Members(page)) = settings.page.as_mut() else {
            return vec![];
        };
        match (action, result) {
            (MembersAction::ShowInChannels(_), result) => {
                page.switching = false;
                match result {
                    Ok(MembersOutcome::Settings(now)) => {
                        page.settings = Some(now);
                        settings.error = None;
                    }
                    Ok(_) => {}
                    Err(error) => settings.error = Some(error),
                }
            }
            (MembersAction::PruneCount(asked), result) => {
                // Unless another count was asked for since.
                if let Some(MembersDialog {
                    ask: MembersAsk::Prune { query, count },
                    error,
                    ..
                }) = &mut page.dialog
                    && *query == asked
                {
                    match result {
                        Ok(MembersOutcome::Pruned(pruned)) => *count = pruned,
                        Ok(_) => {}
                        Err(why) => *error = Some(why),
                    }
                }
            }
            (action, Ok(_)) => {
                page.dialog = None;
                if let MembersAction::Ban { users, .. } = &action {
                    // Discord's search may list them a while longer.
                    page.forget(users);
                    return vec![];
                }
                page.selected.clear();
                return self.members_again();
            }
            (_, Err(error)) => {
                if let Some(dialog) = &mut page.dialog {
                    dialog.sending = false;
                    dialog.error = Some(error);
                }
            }
        }
        vec![]
    }
}
