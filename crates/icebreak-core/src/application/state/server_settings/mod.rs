//! A Discord server's settings, as Discord's client shows them: a page for
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::{
    application::PictureEdit,
    chat::{
        AuditLog, AuditQuery, Ban, BansAction, GuildSettings, Permission, PickedPicture,
        ServerPicture, ServerSettingsChange, ServerSettingsPage, SettingsSection,
    },
};
use audit_log::Known;
pub use audit_log::{
    AUDIT_ACTIONS, AUDIT_PAGE, AuditInput, AuditKind, AuditLine, AuditLogPage, AuditRow,
    Span as AuditSpan, Words as AuditWords,
};
pub use bans::{BANS_BATCH, BANS_PER_PAGE, BanInput, BansPage};
pub use boost::BoostPage;
pub use engagement::{AFK_TIMEOUTS, BOOSTED, EngagementPage, SETUP_TIPS, WELCOME, WELCOME_STICKER};
pub use expressions::{
    EMOJI_NAME_LIMIT, EmojiInput, EmojiPage, EmojiUpload, ExpressionRules, LEVEL_BOOSTS,
    STICKER_DESCRIPTION_LIMIT, STICKER_NAME_LIMIT, StickerCard, StickerDraft, StickerInput,
    StickersPage,
};
pub use extras::{IntegrationsPage, ServerExtraInput, TemplatePage};
pub use invites::{InviteInput, InvitesPage, PAUSE_HOURS, SecurityDraft};
pub use members::{MEMBER_PAGE_SIZES, MEMBER_SORTS, MEMBERS_CHUNK, MemberInput, MembersPage};
pub use ownership::{DeleteAsk, Ownership, OwnershipInput, TransferAsk};
pub use permissions::{PermissionGroup, PermissionInfo, ROLE_PERMISSIONS};
pub use profile::{DESCRIPTION_LIMIT, ProfilePage, SettingsText};
pub use role_input::RoleInput;
pub use roles::{
    ADD_MEMBERS_LIMIT, AddMembers, DEFAULT_ROLE_COLOR, PermissionLock, ROLE_COLORS,
    ROLE_ICON_LIMIT, ROLE_NAME_LIMIT, RoleConfirm, RoleDraft, RoleLock, RoleRules, RoleTab,
    RolesPage,
};
pub use safety::{FILTER_ALL, HIGHEST_VERIFICATION, MfaRule, SafetyChoice, SafetyPage};
pub use soundboard::{SOUND_NAME_LIMIT, SOUNDBOARD_SLOTS, SoundDraft, SoundInput, SoundboardPage};

pub mod audit_log;
pub mod bans;
pub mod boost;
pub mod engagement;
pub mod expressions;
pub mod extras;
pub mod invites;
pub mod members;
pub mod ownership;
pub mod people_input;
pub mod permissions;
pub mod profile;
pub mod role_input;
pub mod roles;
pub mod safety;
pub mod soundboard;

/// The settings of a Discord server, while they're open.
#[derive(Clone, Debug)]
pub struct ServerSettings {
    /// The server's id.
    pub server: String,
    pub section: SettingsSection,
    /// What the page shows; none while Discord sends it.
    pub page: Option<Page>,
    /// A picture being read for the page.
    pub reading: Option<(ServerPicture, PathBuf)>,
    /// Discord is taking the changes.
    pub saving: bool,
    pub error: Option<String>,
    /// How many times leaving was refused for unsaved changes: the bar
    /// shakes each time, as Discord's does.
    pub nudge: u32,
    /// Delete Server's or Transfer Ownership's dialog, while open.
    pub ownership: Option<Ownership>,
}

/// A page of the settings, holding what Discord has and the draft.
#[derive(Clone, Debug)]
pub enum Page {
    Profile(ProfilePage),
    Engagement(EngagementPage),
    BoostPerks(BoostPage),
    Emoji(Box<EmojiPage>),
    Stickers(Box<StickersPage>),
    Soundboard(Box<SoundboardPage>),
    Members(Box<MembersPage>),
    Roles(Box<RolesPage>),
    Invites(Box<InvitesPage>),
    Safety(SafetyPage),
    AuditLog(Box<AuditLogPage>),
    Bans(Box<BansPage>),
    Integrations(Box<IntegrationsPage>),
    Template(Box<TemplatePage>),
}

/// A switch of a settings page: one of Engagement's system messages, by
/// its bit, or Boost Perks' progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsToggle {
    SystemMessage(u64),
    ProgressBar,
}

/// A choice from a settings page's lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsChoice {
    /// A text channel by its Discord id, or none.
    SystemChannel(Option<String>),
    /// 0 for all messages, 1 for only mentions.
    Notifications(u8),
    /// A voice channel by its Discord id, or none.
    AfkChannel(Option<String>),
    /// Seconds, one of [`AFK_TIMEOUTS`].
    AfkTimeout(u32),
    /// Safety Setup's, saved as it's made.
    Safety(SafetyChoice),
}

impl ServerSettings {
    /// Waiting for Discord to send the page.
    pub fn loading(&self) -> bool {
        self.page.is_none() && self.error.is_none()
    }

    /// Whether the draft differs from what Discord has.
    pub fn changed(&self) -> bool {
        self.change().is_some()
    }

    /// What saving would change.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        match self.page.as_ref()? {
            Page::Profile(page) => page.change(),
            Page::Engagement(page) => page.change(),
            Page::BoostPerks(page) => page.change(),
            Page::Roles(page) => page.change(),
            // Saved as they're made, as in Discord's client.
            Page::Emoji(_)
            | Page::Stickers(_)
            | Page::Soundboard(_)
            | Page::Members(_)
            | Page::Invites(_)
            | Page::Integrations(_)
            | Page::Safety(_)
            | Page::AuditLog(_)
            | Page::Bans(_)
            | Page::Template(_) => None,
        }
    }

    /// Whether the page saves each change as it's made, without the bar.
    pub fn immediate(&self) -> bool {
        matches!(
            self.section,
            SettingsSection::Emoji
                | SettingsSection::Stickers
                | SettingsSection::Soundboard
                | SettingsSection::Members
                | SettingsSection::Invites
                | SettingsSection::Integrations
                | SettingsSection::Safety
                | SettingsSection::AuditLog
                | SettingsSection::Bans
                | SettingsSection::Template
        )
    }

    /// Why the draft can't be saved as it is.
    pub fn problem(&self) -> Option<String> {
        match self.page.as_ref()? {
            Page::Profile(page) => page.problem(),
            Page::Roles(page) => page.problem(),
            Page::Engagement(_)
            | Page::BoostPerks(_)
            | Page::Emoji(_)
            | Page::Stickers(_)
            | Page::Soundboard(_)
            | Page::Members(_)
            | Page::Invites(_)
            | Page::Integrations(_)
            | Page::Safety(_)
            | Page::AuditLog(_)
            | Page::Bans(_)
            | Page::Template(_) => None,
        }
    }

    /// Whether the draft may be saved: it has no problem, and no picture is
    /// being read.
    pub fn ready(&self) -> bool {
        !self.saving && self.reading.is_none() && self.problem().is_none()
    }
}

impl Page {
    pub fn new(section: SettingsSection, page: ServerSettingsPage) -> Option<Self> {
        Some(match (section, page) {
            (SettingsSection::Profile, ServerSettingsPage::Profile(profile)) => {
                Self::Profile(ProfilePage::new(profile))
            }
            (SettingsSection::Engagement, ServerSettingsPage::Guild(settings)) => {
                Self::Engagement(EngagementPage::new(settings))
            }
            (SettingsSection::BoostPerks, ServerSettingsPage::Guild(settings)) => {
                Self::BoostPerks(BoostPage::new(settings))
            }
            (SettingsSection::Emoji, ServerSettingsPage::Emoji { emojis, settings }) => {
                Self::Emoji(Box::new(EmojiPage::new(emojis, settings)))
            }
            (SettingsSection::Stickers, ServerSettingsPage::Stickers { stickers, settings }) => {
                Self::Stickers(Box::new(StickersPage::new(stickers, settings)))
            }
            (SettingsSection::Soundboard, ServerSettingsPage::Soundboard { sounds, settings }) => {
                Self::Soundboard(Box::new(SoundboardPage::new(sounds, settings)))
            }
            (SettingsSection::Roles, ServerSettingsPage::Roles(roles)) => {
                Self::Roles(Box::new(RolesPage::new(roles)))
            }
            (SettingsSection::Safety, ServerSettingsPage::Guild(settings)) => {
                Self::Safety(SafetyPage::new(settings))
            }
            (SettingsSection::Members, ServerSettingsPage::Members { members, total }) => {
                Self::Members(Box::new(MembersPage::new(members, total)))
            }
            (SettingsSection::Invites, ServerSettingsPage::Invites { invites, settings }) => {
                Self::Invites(Box::new(InvitesPage::new(invites, settings)))
            }
            (SettingsSection::Bans, ServerSettingsPage::Bans(bans)) => {
                Self::Bans(Box::new(BansPage::new(bans)))
            }
            (
                SettingsSection::Integrations,
                ServerSettingsPage::Integrations {
                    webhooks,
                    integrations,
                },
            ) => Self::Integrations(Box::new(IntegrationsPage::new(webhooks, integrations))),
            (SettingsSection::Template, ServerSettingsPage::Template(template)) => {
                Self::Template(Box::new(TemplatePage::new(template)))
            }
            _ => return None,
        })
    }
}
