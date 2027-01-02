//! State the window keeps between frames for `view/server_settings/state`.

use icebreak_protocol::chat::SettingsSection;
use rune::TextEdit;
use std::collections::HashMap;

/// Which dropdown is open, at most one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    SystemChannel,
    AfkChannel,
    AfkTimeout,
    MembersSort,
    AuditUser,
    AuditAction,
    AlertsChannel,
    PauseHours,
    WebhookChannel,
    // AutoMod's.
    RuleAlert,
    RuleTimeout,
    RuleRoles,
    RuleChannels,
    // Community's.
    RulesChannel,
    UpdatesChannel,
    SafetyChannel,
    Locale,
    WidgetChannel,
    /// The channel a webhook moves to.
    WebhookMove,
    /// An app's command, and the role or channel given a rule on it.
    Command,
    CommandRole,
    CommandChannel,
    /// A subscriber's days of grace.
    Grace,
    /// Channel Settings'.
    Slowmode,
}

impl Drop {
    pub fn key(self) -> &'static str {
        match self {
            Self::SystemChannel => "system-channel",
            Self::AfkChannel => "afk-channel",
            Self::AfkTimeout => "afk-timeout",
            Self::MembersSort => "members-sort",
            Self::AuditUser => "audit-user",
            Self::AuditAction => "audit-action",
            Self::AlertsChannel => "alerts-channel",
            Self::PauseHours => "pause-hours",
            Self::WebhookChannel => "webhook-channel",
            Self::RuleAlert => "rule-alert",
            Self::RuleTimeout => "rule-timeout",
            Self::RuleRoles => "rule-roles",
            Self::RuleChannels => "rule-channels",
            Self::RulesChannel => "rules-channel",
            Self::UpdatesChannel => "updates-channel",
            Self::SafetyChannel => "safety-channel",
            Self::Locale => "locale",
            Self::WidgetChannel => "widget-channel",
            Self::WebhookMove => "webhook-move",
            Self::Command => "command",
            Self::CommandRole => "command-role",
            Self::CommandChannel => "command-channel",
            Self::Grace => "grace",
            Self::Slowmode => "slowmode",
        }
    }
}

/// A column of Members that filters it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberColumn {
    Joined,
    Created,
    Method,
    Roles,
    Signals,
}

/// A role being dragged to another place of Roles' list.
pub struct RoleDrag {
    pub role: String,
    /// The role the pointer is over.
    pub over: Option<String>,
}

/// A field the window types in, and what it last told the core, so a
/// frame with no typing sends nothing and a change the core made (Reset)
/// shows.
pub struct Typed {
    pub edit: TextEdit,
    pub told: String,
}

impl Typed {
    pub fn new(text: &str) -> Self {
        Self {
            edit: TextEdit::new(text),
            told: text.to_owned(),
        }
    }

    /// What was typed since the last look, to tell the core; otherwise
    /// the core's text, when it changed it, replaces the field's.
    pub fn follow(&mut self, core: &str) -> Option<String> {
        if self.edit.text != self.told {
            self.told.clone_from(&self.edit.text);
            return Some(self.told.clone());
        }
        if core != self.told {
            self.edit.replace_text(core.to_owned());
            core.clone_into(&mut self.told);
        }
        None
    }
}

impl Default for Typed {
    fn default() -> Self {
        Self::new("")
    }
}

/// The fields of Access, AutoMod and Community.
#[derive(Default)]
pub struct ManagingUi {
    /// Access' rules, in their order.
    pub rules: Vec<Typed>,
    /// AutoMod's open rule.
    pub rule_name: Typed,
    pub words: Typed,
    pub patterns: Typed,
    pub allowed: Typed,
    pub mentions: Typed,
    pub block_message: Typed,
    /// Community's description.
    pub description: Typed,
}

/// The window's own while the settings are open.
#[derive(Default)]
pub struct ServerSettingsUi {
    /// The server whose settings these are, while they're open.
    pub server: Option<String>,
    pub open: Option<Drop>,
    /// The page shown, and whether its list waits for a new search: each
    /// starts at its top.
    pub shown: Option<(SettingsSection, bool)>,
    /// The column of Members whose filter is open.
    pub filter: Option<MemberColumn>,
    /// What's typed in Members' search, and since when, until it settles.
    pub searching: Option<(String, f64)>,
    /// An invite's code typed in Join Method's filter.
    pub invite_code: TextEdit,
    /// Why Members bans those ticked.
    pub reason: TextEdit,
    /// The second Invites last counted down to, in Unix seconds.
    pub second: u64,
    /// The role on Roles whose More menu is open, by id.
    pub role_more: Option<String>,
    /// The open role whose members were asked for, by id, and the role
    /// being dragged.
    pub role_asked: Option<String>,
    pub role_drag: Option<RoleDrag>,
    pub name: Typed,
    pub description: Typed,
    /// Server Profile's traits' words, its search for a game, the trait whose
    /// emoji are open to choose from, and the search for one.
    pub traits: [Typed; icebreak_app_state::TRAITS],
    pub game_search: Typed,
    pub trait_emoji: Option<usize>,
    pub emoji_search: Typed,
    /// What was copied last on Engagement.
    pub copied: Option<String>,
    /// Server Tag's letters and custom colours, and the custom invite link.
    pub tag: Typed,
    pub tag_primary: Typed,
    pub tag_secondary: Typed,
    pub vanity: Typed,
    /// Files are being dragged over the settings.
    pub dropping: bool,
    pub member_search: Typed,
    pub ban_query: Typed,
    /// The ban whose details show but the audit log wasn't asked about yet,
    /// by the user's id, and when it will be, on the frame clock.
    pub ban_settling: Option<(String, f64)>,
    /// The server's name to delete it, or the emailed code to give it away.
    pub ownership: Typed,
    /// Integrations webhook creation name.
    pub webhook_name: Typed,
    /// The name of the webhook being changed.
    pub webhook_rename: Typed,
    /// Server Template creation fields.
    pub template_name: Typed,
    pub template_desc: Typed,
    pub managing: ManagingUi,
    /// Emoji upload name and inline rename drafts by emoji id.
    pub emoji_upload_name: Typed,
    pub emoji_renames: HashMap<String, Typed>,
    /// Sticker upload/edit dialog fields.
    pub sticker_name: Typed,
    pub sticker_tags: Typed,
    pub sticker_desc: Typed,
    /// Soundboard upload/edit dialog fields.
    pub sound_name: Typed,
    pub sound_emoji: Typed,
    /// Roles list, editor, permissions, and member/candidate searches.
    pub role_search: Typed,
    pub role_name: Typed,
    pub role_emoji: Typed,
    pub role_perm_search: Typed,
    pub role_member_search: Typed,
    pub role_add_search: Typed,
}
