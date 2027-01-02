//! Safety Setup: what members must have done before they may talk, whose
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{GuildSettings, ServerSettingsChange};
use icebreak_text::i18n::tr;

/// The highest verification level, a verified phone.
pub const HIGHEST_VERIFICATION: u8 = 4;
/// The explicit content filter's widest, everyone's images.
pub const FILTER_ALL: u8 = 2;

/// Discord's features for Safety Setup's switches. Activity Alerts are off
/// until asked for on a server that isn't a Community one, and on until
/// turned off on one that is.
const SHOW_MEMBERS: &str = "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY";
const PRUNE_ADMINS: &str = "PRUNE_REQUIRES_ADMIN";
const ALERTS: &str = "NON_COMMUNITY_RAID_ALERTS";
const NO_ALERTS: &str = "RAID_ALERTS_DISABLED";

/// A choice on Safety Setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SafetyChoice {
    /// 0 none to 4 a verified phone.
    Verification(u8),
    /// 0 no one's images, 1 those without roles, 2 everyone's.
    ContentFilter(u8),
    /// Moderators need two-factor authentication.
    RequireMfa(bool),
    /// The members page shows in the channel list.
    ShowMembers(bool),
    /// Only administrators and the owner prune members.
    PruneAdmins(bool),
    /// Discord tells of unusual joins and DMs.
    Alerts(bool),
    /// Where it does, a text channel by its Discord id.
    AlertsChannel(u64),
}

/// Who may change whether moderators need two-factor authentication, as
/// Discord's client decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MfaRule {
    /// The owner, with two-factor authentication on.
    May,
    /// The owner, without it.
    OwnerWithoutMfa,
    /// Anyone else.
    NotOwner,
}

/// Safety Setup, and a choice Discord is taking.
#[derive(Clone, Debug)]
pub struct SafetyPage {
    /// What Discord has.
    pub settings: GuildSettings,
    pub choosing: Option<SafetyChoice>,
}

impl SafetyPage {
    pub fn new(settings: GuildSettings) -> Self {
        Self {
            settings,
            choosing: None,
        }
    }

    /// A Community server, where Discord takes away the lowest choices.
    pub fn community(&self) -> bool {
        self.settings.has("COMMUNITY")
    }

    /// The verification level shown: the one Discord is taking, or its own.
    pub fn verification(&self) -> u8 {
        match self.choosing {
            Some(SafetyChoice::Verification(level)) => level,
            _ => self.settings.verification_level,
        }
    }

    pub fn content_filter(&self) -> u8 {
        match self.choosing {
            Some(SafetyChoice::ContentFilter(level)) => level,
            _ => self.settings.explicit_content_filter,
        }
    }

    pub fn requires_mfa(&self) -> bool {
        match self.choosing {
            Some(SafetyChoice::RequireMfa(on)) => on,
            _ => self.settings.mfa_level == 1,
        }
    }

    /// Whether the members page shows in the channel list: always on a
    /// Community server.
    pub fn shows_members(&self) -> bool {
        match self.choosing {
            Some(SafetyChoice::ShowMembers(on)) => on,
            _ => self.community() || self.settings.has(SHOW_MEMBERS),
        }
    }

    pub fn prune_admins(&self) -> bool {
        match self.choosing {
            Some(SafetyChoice::PruneAdmins(on)) => on,
            _ => self.settings.has(PRUNE_ADMINS),
        }
    }

    pub fn alerts(&self) -> bool {
        match self.choosing {
            Some(SafetyChoice::Alerts(on)) => on,
            _ if self.community() => !self.settings.has(NO_ALERTS),
            _ => self.settings.has(ALERTS),
        }
    }

    /// Where Discord sends its alerts, by the channel's Discord id.
    pub fn alerts_channel(&self) -> Option<u64> {
        match self.choosing {
            Some(SafetyChoice::AlertsChannel(channel)) => Some(channel),
            _ => self.settings.alerts_channel.as_ref()?.parse().ok(),
        }
    }

    /// Why the members page's switch can't move, if it can't.
    pub fn members_lock(&self) -> Option<&'static str> {
        self.community()
            .then(|| tr("A Community Server always shows it."))
    }

    /// Why the prune switch can't move, if it can't: Discord takes it from
    /// the owner alone.
    pub fn prune_lock(&self, rule: MfaRule) -> Option<&'static str> {
        (rule == MfaRule::NotOwner).then(|| tr("Only the server owner can change this setting."))
    }

    /// Why Activity Alerts can't be turned on, if they can't.
    pub fn alerts_lock(&self) -> Option<&'static str> {
        (!self.alerts() && self.alerts_channel().is_none())
            .then(|| tr("Select a channel to turn on Activity Alerts."))
    }

    /// The server's features with one turned on or off, as Discord takes
    /// them: all of them.
    fn features(&self, feature: &str, on: bool) -> ServerSettingsChange {
        let mut features = self.settings.features.clone();
        features.retain(|known| known != feature);
        if on {
            features.push(feature.to_owned());
        }
        ServerSettingsChange::Safety {
            features: Some(features),
            alerts_channel: None,
        }
    }

    /// Whether Discord offers a verification level: a Community server
    /// can't have none.
    pub fn offers_verification(&self, level: u8) -> bool {
        level <= HIGHEST_VERIFICATION && (level > 0 || !self.community())
    }

    /// Whether Discord offers a filter: a Community server filters
    /// everyone's.
    pub fn offers_filter(&self, level: u8) -> bool {
        level <= FILTER_ALL && (level == FILTER_ALL || !self.community())
    }

    /// Why the two-factor switch can't move, as Discord's client says it,
    /// if it can't: a Discoverable server keeps it on.
    pub fn mfa_lock(&self, rule: MfaRule) -> Option<&'static str> {
        if self.settings.mfa_level == 1 && self.settings.has("DISCOVERABLE") {
            return Some("2FA is required while this server is in Server Discovery");
        }
        match rule {
            MfaRule::May => None,
            MfaRule::OwnerWithoutMfa => Some(tr(
                "To change this setting, first enable 2FA on your account.",
            )),
            MfaRule::NotOwner => Some(
                "This setting can only be changed by a server owner with 2FA enabled on their account.",
            ),
        }
    }

    /// What a choice sends, if Discord offers it and it changes anything.
    pub fn choose(&self, choice: SafetyChoice, rule: MfaRule) -> Option<ServerSettingsChange> {
        let settings = &self.settings;
        let guild = |verification_level, explicit_content_filter| ServerSettingsChange::Guild {
            system_channel: None,
            system_flags: None,
            default_notifications: None,
            afk_channel: None,
            afk_timeout: None,
            banner: None,
            splash: None,
            progress_bar: None,
            verification_level,
            explicit_content_filter,
            features: None,
            widget: None,
        };
        match choice {
            SafetyChoice::Verification(level)
                if self.offers_verification(level) && level != settings.verification_level =>
            {
                Some(guild(Some(level), None))
            }
            SafetyChoice::ContentFilter(level)
                if self.offers_filter(level) && level != settings.explicit_content_filter =>
            {
                Some(guild(None, Some(level)))
            }
            SafetyChoice::RequireMfa(on)
                if self.mfa_lock(rule).is_none() && on != (settings.mfa_level == 1) =>
            {
                Some(ServerSettingsChange::MfaLevel(u8::from(on)))
            }
            SafetyChoice::ShowMembers(on)
                if self.members_lock().is_none() && on != self.settings.has(SHOW_MEMBERS) =>
            {
                Some(self.features(SHOW_MEMBERS, on))
            }
            SafetyChoice::PruneAdmins(on)
                if self.prune_lock(rule).is_none() && on != self.settings.has(PRUNE_ADMINS) =>
            {
                Some(self.features(PRUNE_ADMINS, on))
            }
            SafetyChoice::Alerts(on) if self.alerts_lock().is_none() && on != self.alerts() => {
                Some(if self.community() {
                    self.features(NO_ALERTS, !on)
                } else {
                    self.features(ALERTS, on)
                })
            }
            SafetyChoice::AlertsChannel(channel) if self.alerts_channel() != Some(channel) => {
                Some(ServerSettingsChange::Safety {
                    features: None,
                    alerts_channel: Some(channel.to_string()),
                })
            }
            _ => None,
        }
    }
}
