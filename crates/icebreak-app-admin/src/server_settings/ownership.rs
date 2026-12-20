//! Delete Server and Transfer Ownership, as Discord's client offers them to
//! a server's owner: deleting it, from the settings' sidebar, and giving it
//! to a member, from their menu on Members. Two-factor authentication
//! confirms either when the owner has it on; without it, typing the
//! server's name confirms deleting it, and a code Discord emails giving it
//! away. Unlike Discord's, each dialog waits for Discord's answer and shows
//! why not.

use super::*;
#[cfg(not(feature = "discord"))]
use icebreak_app_state::chat::RoleMember;
use icebreak_app_state::state::server_settings::ownership::{
    DeleteAsk, Ownership, OwnershipInput, TransferAsk,
};

/// What the window asks of this area.
pub trait ServerSettingsOwnershipQueries {
    /// Whether this account may delete a server or give it away: as its
    /// owner, with two-factor authentication on if its moderators need it,
    /// as Discord's client decides.
    fn may_give_up(&self, place: &str) -> bool;
}

#[doc(hidden)]
pub trait ServerSettingsOwnershipActions {
    /// Something done in Delete Server's or Transfer Ownership's dialogs.
    fn ownership_input(&mut self, input: OwnershipInput) -> Vec<Effect>;
    /// Discord deleted the server, which closes its settings, or didn't.
    fn server_deleted(&mut self, server: String, result: Result<(), String>);
    /// Discord gave the server away, which closes its settings, as
    /// Discord's client closes them, or didn't.
    fn server_transferred(&mut self, server: String, result: Result<(), String>);
    /// Discord emailed the code, which the dialog then asks for, or another,
    /// or didn't.
    fn server_pincode_sent(&mut self, server: String, result: Result<(), String>);

    /// Whether the open Members offers to give its server to `user`: not
    /// this account, nor a bot.
    fn may_transfer_to(&self, place: &str, user: &str) -> bool;
}

trait ServerSettingsOwnershipHelpers {
    /// Whether this account has two-factor authentication on.
    fn own_mfa(&self) -> bool;
    /// Whether Discord can email this account a code.
    fn own_email(&self) -> bool;
    fn ask_delete(&mut self, server: String) -> Vec<Effect>;
    fn ask_transfer(&mut self, server: String, user: String) -> Vec<Effect>;
    fn answer_ownership(&mut self, server: String, input: OwnershipInput) -> Vec<Effect>;
    fn transfer_ask(&mut self, server: &str) -> Option<&mut TransferAsk>;
}

impl ServerSettingsOwnershipQueries for Application {
    fn may_give_up(&self, place: &str) -> bool {
        #[cfg(feature = "discord")]
        if let Some((server, _, me)) = self.discord_place(place) {
            return server.owner_id.as_deref() == Some(me)
                && (self.own_mfa() || server.mfa_level == 0);
        }
        let _ = place;
        false
    }
}

impl ServerSettingsOwnershipActions for Application {
    fn ownership_input(&mut self, input: OwnershipInput) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
        else {
            return vec![];
        };
        match input {
            OwnershipInput::Delete => self.ask_delete(server),
            OwnershipInput::Transfer(user) => self.ask_transfer(server, user),
            input => self.answer_ownership(server, input),
        }
    }

    fn server_deleted(&mut self, server: String, result: Result<(), String>) {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.server == server)
        else {
            return;
        };
        let Some(Ownership::Delete(ask)) = &mut settings.ownership else {
            return;
        };
        match result {
            Ok(()) => self.state.server_settings = None,
            Err(error) => {
                ask.sending = false;
                ask.error = Some(error);
            }
        }
    }

    fn server_transferred(&mut self, server: String, result: Result<(), String>) {
        let Some(ask) = self.transfer_ask(&server) else {
            return;
        };
        match result {
            Ok(()) => self.state.server_settings = None,
            Err(error) => {
                ask.sending = false;
                ask.error = Some(error);
            }
        }
    }

    fn server_pincode_sent(&mut self, server: String, result: Result<(), String>) {
        let Some(ask) = self.transfer_ask(&server) else {
            return;
        };
        if ask.resending {
            ask.resending = false;
            match result {
                Ok(()) => ask.resent = true,
                Err(error) => ask.error = Some(error),
            }
            return;
        }
        ask.sending = false;
        match result {
            Ok(()) => ask.code = Some(String::new()),
            Err(error) => ask.error = Some(error),
        }
    }

    fn may_transfer_to(&self, place: &str, user: &str) -> bool {
        #[cfg(feature = "discord")]
        return self.may_give_up(place)
            && self
                .discord_place(place)
                .is_some_and(|(_, _, me)| me != user)
            && self
                .listed_member(place, user)
                .is_some_and(|member| !member.bot);
        #[cfg(not(feature = "discord"))]
        {
            let _ = (place, user);
            false
        }
    }
}

impl ServerSettingsOwnershipHelpers for Application {
    fn own_mfa(&self) -> bool {
        #[cfg(feature = "discord")]
        return self
            .discord
            .as_ref()
            .and_then(|snapshot| snapshot.account.as_ref())
            .is_some_and(|account| account.mfa_enabled);
        #[cfg(not(feature = "discord"))]
        false
    }

    fn own_email(&self) -> bool {
        #[cfg(feature = "discord")]
        return self
            .discord
            .as_ref()
            .and_then(|snapshot| snapshot.account.as_ref())
            .is_some_and(|account| account.has_email);
        #[cfg(not(feature = "discord"))]
        false
    }

    fn ask_delete(&mut self, server: String) -> Vec<Effect> {
        if !self.may_give_up(&server) {
            return vec![];
        }
        let by_name = !self.own_mfa();
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let name = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        settings.ownership = Some(Ownership::Delete(DeleteAsk {
            name,
            by_name,
            ..DeleteAsk::default()
        }));
        vec![]
    }

    fn ask_transfer(&mut self, server: String, user: String) -> Vec<Effect> {
        if !self.may_transfer_to(&server, &user) {
            return vec![];
        }
        #[cfg(feature = "discord")]
        let (to, verified) = {
            let to = self
                .listed_member(&server, &user)
                .map(|member| member.person.clone())
                .unwrap_or_default();
            let verified = self
                .discord_place(&server)
                .is_some_and(|(known, _, _)| known.verified);
            (to, verified)
        };
        #[cfg(not(feature = "discord"))]
        let (to, verified) = (RoleMember::default(), false);
        if let Some(settings) = self.state.server_settings.as_mut() {
            settings.ownership = Some(Ownership::Transfer(TransferAsk {
                to,
                verified,
                ..TransferAsk::default()
            }));
        }
        vec![]
    }

    fn answer_ownership(&mut self, server: String, input: OwnershipInput) -> Vec<Effect> {
        let emailed = !self.own_mfa() && self.own_email();
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let command = match (&mut settings.ownership, input) {
            (Some(Ownership::Delete(ask)), OwnershipInput::Type(text)) if !ask.sending => {
                ask.typed = text;
                return vec![];
            }
            (Some(Ownership::Transfer(ask)), OwnershipInput::Type(text)) if !ask.sending => {
                if let Some(code) = &mut ask.code {
                    *code = text;
                }
                return vec![];
            }
            (Some(Ownership::Transfer(ask)), OwnershipInput::Agree) if !ask.sending => {
                ask.agreed = !ask.agreed && !ask.verified;
                return vec![];
            }
            (Some(Ownership::Delete(ask)), OwnershipInput::Confirm) if !ask.sending => {
                // As Discord's: any case, nothing trimmed.
                if ask.by_name && ask.typed.to_lowercase() != ask.name.to_lowercase() {
                    ask.wrong = true;
                    return vec![];
                }
                ask.wrong = false;
                ask.sending = true;
                ask.error = None;
                DiscordCommand::DeleteServer { server }
            }
            (Some(Ownership::Transfer(ask)), OwnershipInput::Confirm) if ask.ready() => {
                ask.sending = true;
                ask.error = None;
                match &ask.code {
                    Some(code) => DiscordCommand::TransferServer {
                        server,
                        user: ask.to.id.clone(),
                        code: Some(code.clone()),
                    },
                    // Two-factor authentication confirms it, or nothing
                    // can without an email.
                    None if !emailed => DiscordCommand::TransferServer {
                        server,
                        user: ask.to.id.clone(),
                        code: None,
                    },
                    None => DiscordCommand::SendServerPincode { server },
                }
            }
            (Some(Ownership::Transfer(ask)), OwnershipInput::Resend)
                if ask.code.is_some() && !ask.sending && !ask.resending =>
            {
                ask.resending = true;
                ask.resent = false;
                ask.error = None;
                DiscordCommand::SendServerPincode { server }
            }
            (Some(Ownership::Delete(DeleteAsk { sending, .. })), OwnershipInput::Cancel)
            | (Some(Ownership::Transfer(TransferAsk { sending, .. })), OwnershipInput::Cancel) => {
                if !*sending {
                    settings.ownership = None;
                }
                return vec![];
            }
            _ => return vec![],
        };
        vec![Effect::Backend(Command::Discord(command))]
    }

    fn transfer_ask(&mut self, server: &str) -> Option<&mut TransferAsk> {
        match &mut self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.server == server)?
            .ownership
        {
            Some(Ownership::Transfer(ask)) => Some(ask),
            _ => None,
        }
    }
}
