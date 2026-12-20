//! A Discord server's settings, as Discord's client shows them: a page for
//! each part of the server, listed by what this account may change. Only
//! the open page's settings are held, from when it opens to when it
//! closes. Each page edits a draft against what Discord has; once the draft
//! differs, Discord's bar offers to reset or save it, and leaving the page
//! waits until one is chosen. See "Server settings" in docs/discord/server-settings.md.

use crate::prelude::*;
use crate::*;
pub use expressions::emoji_name;
pub use expressions::{ServerSettingsExpressionsActions, ServerSettingsExpressionsQueries};
pub use extras::ServerSettingsExtrasActions;
use icebreak_app_state::state::PictureEdit;
use icebreak_app_state::state::server_settings::audit_log::Known;
use icebreak_app_state::state::server_settings::audit_log::{AuditInput, AuditLogPage};
use icebreak_app_state::state::server_settings::bans::{BanInput, BansPage};
use icebreak_app_state::state::server_settings::boost::BoostPage;
use icebreak_app_state::state::server_settings::engagement::{AFK_TIMEOUTS, EngagementPage};
use icebreak_app_state::state::server_settings::expressions::EmojiUpload;
use icebreak_app_state::state::server_settings::invites::{InviteInput, InvitesPage, PAUSE_HOURS};
use icebreak_app_state::state::server_settings::members::{MemberInput, MembersPage};
use icebreak_app_state::state::server_settings::ownership::{DeleteAsk, Ownership, TransferAsk};
use icebreak_app_state::state::server_settings::profile::SettingsText;
use icebreak_app_state::state::server_settings::roles::{
    ADD_MEMBERS_LIMIT, AddMembers, DEFAULT_ROLE_COLOR, ROLE_ICON_LIMIT, RoleConfirm, RoleDraft,
    RoleRules, RoleTab, RolesPage,
};
use icebreak_app_state::state::server_settings::safety::{MfaRule, SafetyChoice};
use icebreak_app_state::state::server_settings::{
    Page, ServerSettings, SettingsChoice, SettingsToggle,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::{
    AuditLog, AuditQuery, Ban, BansAction, GuildSettings, PickedPicture, ServerPicture,
    ServerSettingsPage, SettingsSection,
};
pub use ownership::{ServerSettingsOwnershipActions, ServerSettingsOwnershipQueries};
pub use people_input::ServerSettingsPeopleInputActions;
pub use role_input::{ServerSettingsRoleInputActions, ServerSettingsRoleInputQueries};
pub use soundboard::ServerSettingsSoundboardActions;

/// What the window asks of this area.
pub trait ServerSettingsQueries {
    /// The pages of a Discord server's settings this account may open, in
    /// the order the sidebar lists them.
    fn settings_sections(&self, server: &str) -> Vec<SettingsSection>;
    /// Who may change whether a server's moderators need two-factor
    /// authentication: its owner, with it on.
    fn mfa_rule(&self, server: &str) -> MfaRule;
    /// The text channels a server's system messages may go to, or its
    /// voice channels for the inactive channel: each Discord id and name,
    /// in the sidebar's order.
    fn settings_channels(&self, server: &str, voice: bool) -> Vec<(String, String)>;
}

mod actions;
mod audit_log;
mod bans;
mod boost;
mod engagement;
mod expressions;
mod extras;
mod helpers;
mod ownership;
mod people_input;
mod permissions;
mod profile;
mod role_input;
mod roles;
mod safety;
mod saving;
mod soundboard;

use helpers::ServerSettingsHelpers;

pub use actions::ServerSettingsActions;
pub use saving::ServerSettingsSaveActions;
impl ServerSettingsQueries for Application {
    fn settings_sections(&self, server: &str) -> Vec<SettingsSection> {
        let mut sections = vec![];
        if !self.may(server, Permission::Settings) {
            return sections;
        }
        if self.may(server, Permission::ManageServer) {
            sections.extend([
                SettingsSection::Profile,
                SettingsSection::Engagement,
                SettingsSection::BoostPerks,
            ]);
        }
        // Discord's Expression.
        if self.may(server, Permission::ManageExpressions)
            || self.may(server, Permission::CreateExpressions)
        {
            sections.extend([
                SettingsSection::Emoji,
                SettingsSection::Stickers,
                SettingsSection::Soundboard,
            ]);
        }
        // Discord's People.
        let moderates = [
            Permission::ManageServer,
            Permission::Ban,
            Permission::Kick,
            Permission::Moderate,
            Permission::ManageRoles,
            Permission::ManageNicknames,
        ];
        if moderates.into_iter().any(|bit| self.may(server, bit)) {
            sections.push(SettingsSection::Members);
        }
        if self.may(server, Permission::ManageRoles) {
            sections.push(SettingsSection::Roles);
        }
        if self.may(server, Permission::ManageServer) {
            sections.push(SettingsSection::Invites);
        }
        // Discord's Apps.
        if self.may(server, Permission::ManageWebhooks)
            || self.may(server, Permission::ManageServer)
        {
            sections.push(SettingsSection::Integrations);
        }
        // Discord's Moderation.
        if self.may(server, Permission::ManageServer) {
            sections.push(SettingsSection::Safety);
        }
        if self.may(server, Permission::ViewAuditLog) {
            sections.push(SettingsSection::AuditLog);
        }
        if self.may(server, Permission::Ban) || self.may(server, Permission::ViewAuditLog) {
            sections.push(SettingsSection::Bans);
        }
        // Discord's Server Template.
        if self.may(server, Permission::ManageServer) {
            sections.push(SettingsSection::Template);
        }
        sections
    }

    fn mfa_rule(&self, server: &str) -> MfaRule {
        #[cfg(feature = "discord")]
        if let Some((known, _, me)) = self.discord_place(server)
            && known.owner_id.as_deref() == Some(me)
        {
            let on = self
                .discord
                .as_ref()
                .and_then(|snapshot| snapshot.account.as_ref())
                .is_some_and(|account| account.mfa_enabled);
            return if on {
                MfaRule::May
            } else {
                MfaRule::OwnerWithoutMfa
            };
        }
        let _ = server;
        MfaRule::NotOwner
    }

    fn settings_channels(&self, server: &str, voice: bool) -> Vec<(String, String)> {
        #[cfg(feature = "discord")]
        if let Some((known, _, _)) = self.discord_place(server) {
            let channels = if voice {
                &known.voice_channels
            } else {
                &known.text_channels
            };
            let mut found: Vec<_> = channels
                .iter()
                .filter(|channel| voice || (channel.forum.is_none() && !channel.announcement))
                .collect();
            found.sort_by_key(|channel| (channel.position, channel.id.clone()));
            return found
                .into_iter()
                .map(|channel| (channel.id.clone(), channel.name.clone()))
                .collect();
        }
        let _ = (server, voice);
        vec![]
    }
}
