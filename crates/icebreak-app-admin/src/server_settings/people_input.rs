//! What's done on Members and Invites, and what Discord answers.

use super::members_ask::ServerSettingsMembersAskActions;
use super::*;
use icebreak_app_state::state::server_settings::people_input::members;
use icebreak_protocol::chat::{InvitesAction, ListedMember, MembersQuery, ServerInvite};

#[doc(hidden)]
pub trait ServerSettingsPeopleInputActions {
    /// Something done on Members.
    fn member_input(&mut self, input: MemberInput) -> Vec<Effect>;
    /// Members searches again, as after one of them changed.
    fn members_again(&mut self) -> Vec<Effect>;
    /// The members Members asked for, unless it asked for others since.
    fn members_found(
        &mut self,
        server: String,
        query: MembersQuery,
        result: Result<(Vec<ListedMember>, Option<u64>), String>,
    ) -> Vec<Effect>;
    fn members_indexing(&mut self, server: String, query: MembersQuery);
    /// Something done on Invites.
    fn invite_input(&mut self, input: InviteInput) -> Vec<Effect>;
    /// Discord made an invite to `room`: an open Invites of its server
    /// lists it.
    fn invites_after(&mut self, room: &str) -> Vec<Effect>;
    fn invites_loaded(&mut self, server: String, result: Result<Vec<ServerInvite>, String>);
    fn invite_revoked(&mut self, server: String, code: String, result: Result<(), String>);
    fn server_paused(&mut self, server: String, result: Result<(Option<u64>, Option<u64>), String>);
}

trait ServerSettingsPeopleInputHelpers {
    /// The open Members, and its server's id, if it's `server`'s.
    fn members_page(&mut self, server: Option<&str>) -> Option<(String, &mut MembersPage)>;
    /// The open Invites, and its server's id, if it's `server`'s.
    fn invites_page(&mut self, server: Option<&str>) -> Option<(String, &mut InvitesPage)>;
}

impl ServerSettingsPeopleInputActions for Application {
    fn member_input(&mut self, input: MemberInput) -> Vec<Effect> {
        let Some((server, page)) = self.members_page(None) else {
            return vec![];
        };
        let query = match input {
            MemberInput::Search(text) => page.search(text),
            MemberInput::Sort(sort) => page.sort_by(sort),
            MemberInput::Filter(filter) => page.filter_by(filter),
            MemberInput::View(view) => page.look(view),
            MemberInput::Retry => page.retry(),
            MemberInput::Select(user) => {
                page.select(user);
                None
            }
            MemberInput::SelectAll => {
                page.select_all();
                None
            }
            MemberInput::SelectNone => {
                page.selected.clear();
                None
            }
            input => return self.ask_members(input),
        };
        query
            .map(|query| members(server, query))
            .into_iter()
            .collect()
    }

    fn members_again(&mut self) -> Vec<Effect> {
        let Some((server, page)) = self.members_page(None) else {
            return vec![];
        };
        vec![members(server, page.again())]
    }

    fn members_found(
        &mut self,
        server: String,
        query: MembersQuery,
        result: Result<(Vec<ListedMember>, Option<u64>), String>,
    ) -> Vec<Effect> {
        let Some((server, page)) = self
            .members_page(Some(&server))
            .filter(|(_, page)| page.asking.as_ref() == Some(&query))
        else {
            return vec![];
        };
        match result {
            Ok((found, total)) => {
                page.take(&query, found, total);
                // Scrolled past those that came, it asks for the next at
                // once.
                return page
                    .ahead()
                    .map(|query| members(server, query))
                    .into_iter()
                    .collect();
            }
            Err(error) => {
                page.asking = None;
                page.indexing = false;
                page.failed = Some((query, error));
            }
        }
        vec![]
    }

    fn members_indexing(&mut self, server: String, query: MembersQuery) {
        if let Some((_, page)) = self
            .members_page(Some(&server))
            .filter(|(_, page)| page.asking.as_ref() == Some(&query))
        {
            page.indexing = true;
        }
    }

    fn invite_input(&mut self, input: InviteInput) -> Vec<Effect> {
        let now = icebreak_text::clock::now_ms() / 1000;
        let Some((server, page)) = self.invites_page(None) else {
            return vec![];
        };
        let action = match input {
            InviteInput::Revoke(code) => page
                .invites
                .iter()
                .any(|invite| invite.code == code)
                .then_some(InvitesAction::Revoke(code)),
            InviteInput::Create => return self.open_invite(server),
            InviteInput::Security => {
                page.open_security(now);
                None
            }
            InviteInput::Hours(hours) => {
                if let Some(draft) = page
                    .security
                    .as_mut()
                    .filter(|draft| PAUSE_HOURS.contains(&hours) && !draft.saving)
                {
                    draft.hours = hours;
                }
                None
            }
            InviteInput::PauseInvites | InviteInput::PauseDms => {
                if let Some(draft) = page.security.as_mut().filter(|draft| !draft.saving) {
                    if input == InviteInput::PauseInvites {
                        draft.invites = !draft.invites;
                    } else {
                        draft.dms = !draft.dms;
                    }
                }
                None
            }
            InviteInput::SaveSecurity => page.save_security(),
            InviteInput::CloseSecurity => {
                if page.security.as_ref().is_some_and(|draft| !draft.saving) {
                    page.security = None;
                }
                None
            }
        };
        action
            .map(|action| invites(server, action))
            .into_iter()
            .collect()
    }

    fn invites_after(&mut self, room: &str) -> Vec<Effect> {
        let server = self
            .state
            .servers
            .iter()
            .find(|server| server.channels.iter().any(|channel| channel == room))
            .map(|server| server.id.clone());
        let Some((server, _)) = server.and_then(|server| self.invites_page(Some(&server))) else {
            return vec![];
        };
        vec![invites(server, InvitesAction::Reload)]
    }

    fn invites_loaded(&mut self, server: String, result: Result<Vec<ServerInvite>, String>) {
        // Engagement puts one by its widget's image, and does without.
        if let Some(settings) = &mut self.state.server_settings
            && settings.server == server
            && let Some(Page::Engagement(page)) = &mut settings.page
        {
            page.take_invites(result.unwrap_or_default());
            return;
        }
        let Some((_, page)) = self.invites_page(Some(&server)) else {
            return;
        };
        let error = match result {
            Ok(invites) => {
                page.take(invites);
                None
            }
            Err(error) => Some(error),
        };
        if let Some(settings) = self.state.server_settings.as_mut() {
            settings.error = error;
        }
    }

    fn invite_revoked(&mut self, server: String, code: String, result: Result<(), String>) {
        let Some((_, page)) = self.invites_page(Some(&server)) else {
            return;
        };
        let error = match result {
            Ok(()) => {
                page.invites.retain(|invite| invite.code != code);
                None
            }
            Err(error) => Some(error),
        };
        if let Some(settings) = self.state.server_settings.as_mut() {
            settings.error = error;
        }
    }

    fn server_paused(
        &mut self,
        server: String,
        result: Result<(Option<u64>, Option<u64>), String>,
    ) {
        if let Some((_, page)) = self.invites_page(Some(&server)) {
            page.paused_now(result);
        }
    }
}

impl ServerSettingsPeopleInputHelpers for Application {
    fn members_page(&mut self, server: Option<&str>) -> Option<(String, &mut MembersPage)> {
        let settings = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| server.is_none_or(|server| settings.server == server))?;
        match settings.page.as_mut()? {
            Page::Members(page) => Some((settings.server.clone(), page)),
            _ => None,
        }
    }

    fn invites_page(&mut self, server: Option<&str>) -> Option<(String, &mut InvitesPage)> {
        let settings = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| server.is_none_or(|server| settings.server == server))?;
        match settings.page.as_mut()? {
            Page::Invites(page) => Some((settings.server.clone(), page)),
            _ => None,
        }
    }
}

fn invites(server: String, action: InvitesAction) -> Effect {
    Effect::Backend(Command::Server(ServerCommand::Invites { server, action }))
}
