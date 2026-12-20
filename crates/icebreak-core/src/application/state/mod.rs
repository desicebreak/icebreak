//! The application's state: its types and what reads them, below every area's behaviour.
//! See `plans/crate-split.md`, section 3.

mod imports;
use imports::*;
// Until every area's types are in `state`: the root's names.
#[allow(unused_imports)]
use crate::application::*;

mod accessors_a;
mod accessors_b;
mod accessors_c;
mod app_state;
mod application;
pub mod arrange;
pub mod channel_settings;
pub mod connected_apps;
pub mod gifs;
pub mod gift;
pub mod join;
pub mod link_prompts;
pub mod mfa;
mod misc;
pub mod oauth;
pub mod places;
pub mod polls;
pub mod profile_editor;
pub mod reactions;
pub mod scheduled_event;
pub mod server_settings;
pub mod stickers;

pub use super::action::*;
pub use app_state::*;
pub use application::*;
pub use arrange::{Landing, MoveSync};
pub use channel_settings::{
    ChannelInput, ChannelSection, ChannelSettingsScreen, OverwriteConfirm, OverwriteRules,
    OverwriteState, Overwrites,
};
pub use connected_apps::ConnectedAppsPage;
pub use gifs::{AskedPicture, GifPicker, GifPicture, GifView};
pub use gift::GiftDialog;
pub use join::{CreateServerDialog, InlineInvite, JoinDialog, SERVER_NAME_LIMIT};
pub use link_prompts::{EventPrompt, GiftPrompt, OAuthPrompt, permission_names};
pub use mfa::MfaPrompt;
pub use misc::*;
pub use oauth::OAuthDialog;
pub use places::{
    ChannelAsk, ChannelDialog, INVITE_AGES, INVITE_USES, InviteDialog, LeaveDialog, ListedCategory,
    SLOWMODES, ServerPrivacyDialog,
};
pub use polls::{
    ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT,
};
pub use profile_editor::{
    BIO_LIMIT, NAME_LIMIT, NotAColour, PRONOUNS_LIMIT, PictureEdit, ProfileEditor, ProfileText,
    parse_colour,
};
pub use reactions::{ReactionTip, ReactionsWindow, TIP_PEOPLE};
pub use scheduled_event::EventDialog;
pub use server_settings::{
    ADD_MEMBERS_LIMIT, AFK_TIMEOUTS, AUDIT_ACTIONS, AUDIT_PAGE, AddMembers, AuditInput, AuditKind,
    AuditLine, AuditLogPage, AuditRow, AuditSpan, AuditWords, BANS_BATCH, BANS_PER_PAGE, BOOSTED,
    BanInput, BansPage, BoostPage, DEFAULT_ROLE_COLOR, DESCRIPTION_LIMIT, DeleteAsk,
    EMOJI_NAME_LIMIT, EmojiInput, EmojiPage, EmojiUpload, EngagementPage, ExpressionRules,
    FILTER_ALL, HIGHEST_VERIFICATION, IntegrationsPage, InviteInput, InvitesPage, LEVEL_BOOSTS,
    MEMBER_PAGE_SIZES, MEMBER_SORTS, MEMBERS_CHUNK, MemberInput, MembersPage, MfaRule, Ownership,
    OwnershipInput, PAUSE_HOURS, Page as SettingsPage, PermissionGroup, PermissionInfo,
    PermissionLock, ProfilePage, ROLE_COLORS, ROLE_NAME_LIMIT, ROLE_PERMISSIONS, RoleConfirm,
    RoleDraft, RoleInput, RoleLock, RoleRules, RoleTab, RolesPage, SETUP_TIPS, SOUND_NAME_LIMIT,
    SOUNDBOARD_SLOTS, STICKER_DESCRIPTION_LIMIT, STICKER_NAME_LIMIT, SafetyChoice, SafetyPage,
    SecurityDraft, ServerExtraInput, ServerSettings, SettingsChoice, SettingsText, SettingsToggle,
    SoundDraft, SoundInput, SoundboardPage, StickerCard, StickerDraft, StickerInput, StickersPage,
    TemplatePage, TransferAsk, WELCOME, WELCOME_STICKER,
};
pub use stickers::{
    FREQUENT_STICKERS, SEARCH_RESULTS, ServerStickers, StickerPicker, StickerPicture, StickerUse,
};

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use super::imports::*;
    pub use super::*;
}
