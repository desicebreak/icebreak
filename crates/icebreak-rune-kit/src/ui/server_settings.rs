//! State the window keeps between frames for `view/server_settings/state`.

use rune::TextEdit;
use std::collections::HashMap;

/// Which dropdown is open, at most one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    SystemChannel,
    AfkChannel,
    AfkTimeout,
    MembersSort,
    MembersPageSize,
    AuditUser,
    AuditAction,
    PauseHours,
    WebhookChannel,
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
            Self::MembersPageSize => "members-page-size",
            Self::AuditUser => "audit-user",
            Self::AuditAction => "audit-action",
            Self::PauseHours => "pause-hours",
            Self::WebhookChannel => "webhook-channel",
            Self::Slowmode => "slowmode",
        }
    }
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

/// The window's own while the settings are open.
#[derive(Default)]
pub struct ServerSettingsUi {
    /// The server whose settings these are, while they're open.
    pub server: Option<String>,
    pub open: Option<Drop>,
    /// The member on Members whose moderation shows, by id.
    pub menu: Option<String>,
    /// The role on Roles whose More menu is open, by id.
    pub role_more: Option<String>,
    pub name: Typed,
    pub description: Typed,
    pub member_search: Typed,
    pub ban_query: Typed,
    /// The server's name to delete it, or the emailed code to give it away.
    pub ownership: Typed,
    /// Integrations webhook creation name.
    pub webhook_name: Typed,
    /// Server Template creation fields.
    pub template_name: Typed,
    pub template_desc: Typed,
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
