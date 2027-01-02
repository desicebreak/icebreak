//! Access, AutoMod and Community in a Discord server's settings: what each
//! choice does to the draft, and what goes to Discord at once.

use super::*;
use icebreak_app_state::state::server_settings::access::AccessInput;
use icebreak_app_state::state::server_settings::automod::{
    AutoModInput, EXEMPT_CHANNELS_LIMIT, EXEMPT_ROLES_LIMIT, RuleDraft, RuleText, times_out,
};
use icebreak_app_state::state::server_settings::community::CommunityInput;
use icebreak_protocol::chat::{
    CommunityChange, ServerSettingsChange, ServerSettingsExtraAction, ServerSettingsExtraOutcome,
};

#[doc(hidden)]
pub trait ServerSettingsManagingActions {
    /// Something done on Access.
    fn access_input(&mut self, input: AccessInput) -> Vec<Effect>;
    /// Something done on AutoMod.
    fn automod_input(&mut self, input: AutoModInput) -> Vec<Effect>;
    /// Something done on Community.
    fn community_input(&mut self, input: CommunityInput) -> Vec<Effect>;
}

/// Puts `item` in a list with room for it, or takes it out.
fn flip(list: &mut Vec<String>, item: String, most: usize) {
    match list.iter().position(|known| *known == item) {
        Some(at) => {
            list.remove(at);
        }
        None if list.len() < most => list.push(item),
        None => {}
    }
}

/// Sends a change outside the bar's draft, which waits as a save does.
fn send(settings: &mut ServerSettings, change: ServerSettingsChange) -> Vec<Effect> {
    settings.saving = true;
    settings.error = None;
    vec![Effect::Backend(Command::Server(
        ServerCommand::SaveServerSettings {
            server: settings.server.clone(),
            change: Box::new(change),
        },
    ))]
}

impl ServerSettingsManagingActions for Application {
    fn access_input(&mut self, input: AccessInput) -> Vec<Effect> {
        let administrator = self
            .state
            .server_settings
            .as_ref()
            .is_some_and(|settings| self.may(&settings.server, Permission::Administrator));
        if let Some(Page::Access(page)) = self.editable_page() {
            match input {
                AccessInput::Join(way) => {
                    if page.lock(way, administrator).is_none() {
                        page.join = way;
                    }
                }
                AccessInput::AgeRestricted(on) => page.age_restricted = on,
                AccessInput::Rules(on) => page.rules_on = on,
                input => page.edit_rules(input),
            }
        }
        vec![]
    }

    fn automod_input(&mut self, input: AutoModInput) -> Vec<Effect> {
        let Some(settings) = self.state.server_settings.as_ref() else {
            return vec![];
        };
        let server = settings.server.clone();
        let moderates = self.may(&server, Permission::Moderate);
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let Some(Page::AutoMod(page)) = settings.page.as_mut().filter(|_| !settings.saving) else {
            return vec![];
        };
        let action = match input {
            AutoModInput::Open(_) | AutoModInput::New(_) | AutoModInput::Close
                if page.changed() =>
            {
                settings.nudge = settings.nudge.wrapping_add(1);
                return vec![];
            }
            AutoModInput::Open(id) => {
                page.open = page.rule(&id).map(RuleDraft::of);
                settings.error = None;
                return vec![];
            }
            AutoModInput::New(trigger) => {
                if page.room_for(trigger) {
                    page.open = Some(RuleDraft::new(trigger));
                    settings.error = None;
                }
                return vec![];
            }
            AutoModInput::Close => {
                page.open = None;
                settings.error = None;
                return vec![];
            }
            AutoModInput::Delete(id) => {
                if !page.busy && page.rule(&id).is_some() {
                    page.confirm = Some(id);
                }
                return vec![];
            }
            AutoModInput::Cancel => {
                page.confirm = None;
                return vec![];
            }
            AutoModInput::Enable(id, on) => {
                if page.busy || page.rule(&id).is_none_or(|rule| rule.enabled == on) {
                    return vec![];
                }
                ServerSettingsExtraAction::EnableAutoMod { id, on }
            }
            AutoModInput::ConfirmDelete => {
                let Some(id) = page.confirm.take().filter(|_| !page.busy) else {
                    return vec![];
                };
                ServerSettingsExtraAction::DeleteAutoMod { id }
            }
            input => {
                if let Some(draft) = &mut page.open {
                    edit_rule(draft, input, moderates);
                }
                return vec![];
            }
        };
        page.busy = true;
        settings.error = None;
        vec![Effect::Backend(Command::Server(
            ServerCommand::ServerSettingsExtra {
                server,
                action: Box::new(action),
            },
        ))]
    }

    fn community_input(&mut self, input: CommunityInput) -> Vec<Effect> {
        let administrator = self
            .state
            .server_settings
            .as_ref()
            .is_some_and(|settings| self.may(&settings.server, Permission::Administrator));
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| !settings.saving)
        else {
            return vec![];
        };
        let Some(Page::Community(page)) = &mut settings.page else {
            return vec![];
        };
        match input {
            // A Community server keeps both.
            CommunityInput::RulesChannel(channel) if channel.is_some() || !page.original.on => {
                page.rules_channel = channel;
            }
            CommunityInput::UpdatesChannel(channel) if channel.is_some() || !page.original.on => {
                page.updates_channel = channel;
            }
            CommunityInput::RulesChannel(_) | CommunityInput::UpdatesChannel(_) => {}
            CommunityInput::SafetyChannel(channel) => page.safety_channel = channel,
            CommunityInput::Locale(locale) => page.locale = locale,
            CommunityInput::Description(text) => page.description = text,
            CommunityInput::MentionsOnly(on) => page.mentions_only = on,
            CommunityInput::Agree(on) => page.agreed = on,
            CommunityInput::Cancel => page.confirm = false,
            CommunityInput::Enable => {
                if let Some(change) = page.enable().filter(|_| administrator) {
                    return send(settings, change);
                }
            }
            CommunityInput::Disable => page.confirm = administrator && page.original.on,
            CommunityInput::ConfirmDisable => {
                if std::mem::take(&mut page.confirm) && administrator {
                    return send(
                        settings,
                        ServerSettingsChange::Community(CommunityChange::Disable),
                    );
                }
            }
        }
        vec![]
    }
}

/// Changes the open rule.
fn edit_rule(draft: &mut RuleDraft, input: AutoModInput, moderates: bool) {
    let rule = &mut draft.rule;
    match input {
        AutoModInput::Write(field, text) => {
            *match field {
                RuleText::Name => &mut rule.name,
                RuleText::Words => &mut draft.words,
                RuleText::Patterns => &mut draft.patterns,
                RuleText::Allowed => &mut draft.allowed,
                RuleText::Mentions => &mut draft.mentions,
                RuleText::BlockMessage => &mut rule.block_message,
            } = text;
        }
        AutoModInput::Preset(preset) => {
            match rule.presets.iter().position(|known| *known == preset) {
                Some(at) => {
                    rule.presets.remove(at);
                }
                None => rule.presets.push(preset),
            }
            rule.presets.sort_unstable();
        }
        AutoModInput::MentionRaids(on) => rule.mention_raids = on,
        AutoModInput::Block(on) => rule.block = on,
        AutoModInput::Alert(channel) => rule.alert = channel,
        // Discord takes a timeout only from someone who may give one.
        AutoModInput::Timeout(seconds)
            if seconds.is_none() || (moderates && times_out(rule.trigger)) =>
        {
            rule.timeout = seconds;
        }
        AutoModInput::Role(role) => flip(&mut rule.exempt_roles, role, EXEMPT_ROLES_LIMIT),
        AutoModInput::Channel(channel) => {
            flip(&mut rule.exempt_channels, channel, EXEMPT_CHANNELS_LIMIT);
        }
        _ => {}
    }
}

/// How turning an AutoMod rule on or off, or deleting it, went.
pub(super) fn automod_done(
    settings: &mut ServerSettings,
    result: Result<ServerSettingsExtraOutcome, String>,
) {
    let Some(Page::AutoMod(page)) = &mut settings.page else {
        return;
    };
    page.busy = false;
    match result {
        Ok(ServerSettingsExtraOutcome::AutoModChanged(rule)) => page.switched(&rule),
        Ok(ServerSettingsExtraOutcome::AutoModDeleted(id)) => page.deleted(&id),
        Err(error) => settings.error = Some(error),
        Ok(_) => {}
    }
}
