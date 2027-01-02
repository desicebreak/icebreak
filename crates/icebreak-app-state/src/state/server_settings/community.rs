//! Community: turning a Discord server into a Community server, and its
//! settings once it is one
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{CommunityChange, ServerCommunity, ServerSettingsChange};
use icebreak_text::i18n::tr;

use super::DESCRIPTION_LIMIT;

/// The languages a Community server may be in, as Discord names them: its
/// codes, each with the language's own name for itself.
pub const LOCALES: [(&str, &str); 33] = [
    ("en-US", "English, US"),
    ("en-GB", "English, UK"),
    ("ar", "العربية"),
    ("bg", "български"),
    ("zh-CN", "中文"),
    ("zh-TW", "繁體中文"),
    ("hr", "Hrvatski"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("nl", "Nederlands"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("hi", "हिन्दी"),
    ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("lt", "Lietuviškai"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt-BR", "Português do Brasil"),
    ("ro", "Română"),
    ("ru", "Pусский"),
    ("es-ES", "Español"),
    ("es-419", "Español, LATAM"),
    ("sv-SE", "Svenska"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
];

/// Community, and the draft: what to enable it with, or its settings.
#[derive(Clone, Debug, Default)]
pub struct CommunityPage {
    /// What Discord has.
    pub original: ServerCommunity,
    /// None, while enabling it, for a new one Discord makes.
    pub rules_channel: Option<String>,
    pub updates_channel: Option<String>,
    pub safety_channel: Option<String>,
    pub locale: String,
    pub description: String,
    /// Enabling it also notifies members of mentions only.
    pub mentions_only: bool,
    /// The box that agrees to Discord's Community rules.
    pub agreed: bool,
    /// Disable Community's question is open.
    pub confirm: bool,
}

/// Something done on Community.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommunityInput {
    RulesChannel(Option<String>),
    UpdatesChannel(Option<String>),
    SafetyChannel(Option<String>),
    Locale(String),
    Description(String),
    MentionsOnly(bool),
    Agree(bool),
    Enable,
    /// Disable Community: asks first.
    Disable,
    ConfirmDisable,
    Cancel,
}

impl CommunityPage {
    pub fn new(community: ServerCommunity) -> Self {
        Self {
            rules_channel: community.rules_channel.clone(),
            updates_channel: community.updates_channel.clone(),
            safety_channel: community.safety_channel.clone(),
            locale: community.locale.clone(),
            description: community.description.clone(),
            mentions_only: true,
            agreed: false,
            confirm: false,
            original: community,
        }
    }

    /// What Enable Community sends, once it has what it needs.
    pub fn enable(&self) -> Option<ServerSettingsChange> {
        if !self.agreed || self.original.on {
            return None;
        }
        Some(ServerSettingsChange::Community(CommunityChange::Enable {
            rules_channel: self.rules_channel.clone(),
            updates_channel: self.updates_channel.clone(),
            mentions_only: self.mentions_only && self.original.default_notifications != 1,
        }))
    }

    /// What the bar's Save Changes sends, for a Community server.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let original = &self.original;
        if !original.on {
            return None;
        }
        let channel =
            |now: &Option<String>, was: &Option<String>| now.clone().filter(|_| now != was);
        let rules_channel = channel(&self.rules_channel, &original.rules_channel);
        let updates_channel = channel(&self.updates_channel, &original.updates_channel);
        let safety_channel =
            (self.safety_channel != original.safety_channel).then(|| self.safety_channel.clone());
        let locale = (self.locale != original.locale).then(|| self.locale.clone());
        let description = self.description.trim();
        let description = (description != original.description).then(|| description.to_owned());
        let any = rules_channel.is_some()
            || updates_channel.is_some()
            || safety_channel.is_some()
            || locale.is_some()
            || description.is_some();
        any.then_some(ServerSettingsChange::Community(CommunityChange::Save {
            rules_channel,
            updates_channel,
            safety_channel,
            locale,
            description,
        }))
    }

    pub fn problem(&self) -> Option<String> {
        (self.original.on && self.description.trim().chars().count() > DESCRIPTION_LIMIT)
            .then(|| tr("The description may be up to 300 characters.").to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabling_waits_for_agreeing() {
        let mut page = CommunityPage::new(ServerCommunity::default());
        assert!(page.enable().is_none() && page.change().is_none());
        page.updates_channel = Some("12".into());
        page.agreed = true;
        assert!(matches!(
            page.enable(),
            Some(ServerSettingsChange::Community(CommunityChange::Enable {
                rules_channel: None,
                updates_channel: Some(_),
                mentions_only: true,
            }))
        ));
        assert!(page.change().is_none(), "its choices aren't the bar's");
    }

    #[test]
    fn a_community_saves_only_what_changed() {
        let mut page = CommunityPage::new(ServerCommunity {
            on: true,
            rules_channel: Some("11".into()),
            safety_channel: Some("12".into()),
            locale: "en-US".into(),
            ..ServerCommunity::default()
        });
        assert!(page.change().is_none());
        page.safety_channel = None;
        page.locale = "da".into();
        assert!(matches!(
            page.change(),
            Some(ServerSettingsChange::Community(CommunityChange::Save {
                rules_channel: None,
                updates_channel: None,
                safety_channel: Some(None),
                locale: Some(_),
                description: None,
            }))
        ));
    }
}
