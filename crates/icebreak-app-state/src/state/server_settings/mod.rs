//! A Discord server's settings, as Discord's client shows them: a page for
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
pub use access::{AccessInput, AccessPage, JoinLock, RULE_LIMIT, RULES_LIMIT};
pub use audit_log::{
    AUDIT_ACTIONS, AUDIT_PAGE, AuditDay, AuditInput, AuditItem, AuditKind, AuditLine, AuditLogPage,
    AuditRow, AuditSides, AuditSummary, Span as AuditSpan, Words as AuditWords,
};
pub use automod::{
    AutoModInput, AutoModPage, EXEMPT_CHANNELS_LIMIT, EXEMPT_ROLES_LIMIT, RULE_TIMEOUTS, RuleDraft,
    RuleText, WORD_RULES, times_out,
};
pub use bans::{BANS_BATCH, BanInput, BansPage};
pub use boost::{BoostPage, VANITY_LEVEL};
pub use community::{CommunityInput, CommunityPage, LOCALES};
pub use engagement::{
    AFK_TIMEOUTS, BOOSTED, EngagementPage, SETUP_TIPS, WELCOME, WELCOME_STICKER, WIDGET_STYLES,
};
pub use expressions::{
    EMOJI_NAME_LIMIT, EmojiInput, EmojiPage, EmojiUpload, ExpressionRules,
    STICKER_DESCRIPTION_LIMIT, STICKER_NAME_LIMIT, StickerDraft, StickerInput, StickersPage,
};
pub use extras::{IntegrationsPage, ServerExtraInput, TemplatePage, WebhookDraft};
use icebreak_protocol::chat::{
    ListedMember, ServerPicture, ServerSettingsChange, ServerSettingsPage, SettingsSection,
};
pub use invites::{InviteInput, InvitesPage, PAUSE_HOURS, SecurityDraft};
pub use members::{
    MEMBER_SORTS, MEMBERS_CHUNK, MemberInput, MembersAsk, MembersDialog, MembersPage, PRUNE_DAYS,
};
pub use ownership::{DeleteAsk, Ownership, OwnershipInput, TransferAsk};
pub use permissions::{PermissionGroup, PermissionInfo, ROLE_PERMISSIONS};
pub use profile::{
    BANNER_COLORS, DESCRIPTION_LIMIT, GAMES_LIMIT, ProfileGames, ProfileInput, ProfilePage,
    SettingsText, TRAITS,
};
pub use role_input::RoleInput;
pub use roles::{
    ADD_MEMBERS_LIMIT, AddMembers, DEFAULT_ROLE_COLOR, PermissionLock, ROLE_COLORS,
    ROLE_ICON_LIMIT, ROLE_NAME_LIMIT, RoleConfirm, RoleDraft, RoleLock, RoleRules, RoleTab,
    RolesPage,
};
pub use safety::{FILTER_ALL, HIGHEST_VERIFICATION, MfaRule, SafetyChoice, SafetyPage};
pub use soundboard::{SOUND_NAME_LIMIT, SOUNDBOARD_SLOTS, SoundDraft, SoundInput, SoundboardPage};
pub use tag::{
    BADGES, Badge, PACKS as BADGE_PACKS, TAG_BOOSTS, TAG_COLORS, TAG_LIMIT, TagInput, TagPage,
    hex as color_hex,
};

pub mod access;
pub mod audit_log;
pub mod automod;
pub mod bans;
pub mod boost;
pub mod community;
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
pub mod tag;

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
    Profile(Box<ProfilePage>),
    Tag(Box<TagPage>),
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
    Access(Box<AccessPage>),
    AutoMod(Box<AutoModPage>),
    Community(Box<CommunityPage>),
}

/// A switch of a settings page: one of Engagement's system messages, by
/// its bit, its Activity Feed or its widget, or Boost Perks' progress bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsToggle {
    SystemMessage(u64),
    ActivityFeed,
    Widget,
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
    /// The channel the widget's invite leads to, by its Discord id, or none.
    WidgetChannel(Option<String>),
    /// The widget image's look, one of [`WIDGET_STYLES`] by its place.
    WidgetStyle(usize),
    /// Safety Setup's, saved as it's made.
    Safety(SafetyChoice),
}

impl ServerSettings {
    /// Someone Members lists, whom the open channel may not know.
    pub fn listed(&self, user: &str) -> Option<&ListedMember> {
        let Some(Page::Members(page)) = &self.page else {
            return None;
        };
        page.members.iter().find(|member| member.person.id == user)
    }

    /// Waiting for Discord to send the page.
    pub fn loading(&self) -> bool {
        self.page.is_none() && self.error.is_none()
    }

    /// Whether the draft differs from what Discord has.
    pub fn changed(&self) -> bool {
        match &self.page {
            // Without putting its words together, each time it's drawn.
            Some(Page::AutoMod(page)) => page.changed(),
            _ => self.change().is_some(),
        }
    }

    /// What saving would change.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        match self.page.as_ref()? {
            Page::Profile(page) => page.change(),
            Page::Tag(page) => page.change(),
            Page::Engagement(page) => page.change(),
            Page::BoostPerks(page) => page.change(),
            Page::Roles(page) => page.change(),
            Page::Access(page) => page.change(),
            Page::AutoMod(page) => page.change(),
            Page::Community(page) => page.change(),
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
            Page::Tag(page) => page.problem(),
            Page::BoostPerks(page) => page.problem(),
            Page::Roles(page) => page.problem(),
            Page::Access(page) => page.problem(),
            Page::AutoMod(page) => page
                .open
                .as_ref()
                .filter(|draft| draft.changed())?
                .problem(),
            Page::Community(page) => page.problem(),
            Page::Engagement(_)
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
                Self::Profile(Box::new(ProfilePage::new(profile)))
            }
            (SettingsSection::Tag, ServerSettingsPage::Tag { tag, settings }) => {
                Self::Tag(Box::new(TagPage::new(tag, settings)))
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
            (
                SettingsSection::Members,
                ServerSettingsPage::Members {
                    members,
                    total,
                    settings,
                },
            ) => {
                let mut page = MembersPage::new(members, total);
                page.settings = settings;
                Self::Members(Box::new(page))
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
                    accounts,
                },
            ) => {
                let mut page = IntegrationsPage::new(webhooks, integrations);
                page.accounts = accounts;
                Self::Integrations(Box::new(page))
            }
            (SettingsSection::Access, ServerSettingsPage::Access(access)) => {
                Self::Access(Box::new(AccessPage::new(access)))
            }
            (SettingsSection::AutoMod, ServerSettingsPage::AutoMod(rules)) => {
                Self::AutoMod(Box::new(AutoModPage::new(rules)))
            }
            (SettingsSection::Community, ServerSettingsPage::Community(community)) => {
                Self::Community(Box::new(CommunityPage::new(community)))
            }
            (SettingsSection::Template, ServerSettingsPage::Template(template)) => {
                Self::Template(Box::new(TemplatePage::new(template)))
            }
            _ => return None,
        })
    }
}
