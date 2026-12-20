//! Shared client behavior. UI adapters dispatch actions and render the resulting state.

pub mod action;
mod conversation;
mod dispatch;
pub mod state;

mod activity_panel;
mod arrange;
mod aside;
mod browse;
mod calls;
mod channel_settings;
mod commands;
mod compose;
mod connected_apps;
mod cosmetics;
mod discord_account;
pub mod emoji_card;
mod ephemeral;
mod forum;
mod gifs;
mod gift;
mod header;
mod interactions;
mod join;
mod link_prompts;
mod members;
mod messages;
mod mfa;
mod new_post;
mod oauth;
mod onboarding;
mod peek;
mod place_search;
mod places;
#[cfg(feature = "plugins")]
pub mod plugins;
mod polls;
mod preview;
mod profile_editor;
mod profiles;
mod reactions;
mod rooms;
mod scheduled_event;
mod server;
mod server_settings;
mod session;
mod slash;
mod stickers;
mod threads;
mod unreads;

pub use state::*;

pub use arrange::{Landing, MoveSync};
pub use browse::{BrowseChannels, BrowsedChannel, BrowsedKind};
use calls::call_sounds;
pub use channel_settings::{
    ChannelInput, ChannelSection, ChannelSettingsScreen, OverwriteConfirm, OverwriteRules,
    OverwriteState, Overwrites, channel_groups, channel_permission,
};
pub use commands::{AppCommands, CommandTarget, SlashCommand};
use compose::has_markdown;
pub use connected_apps::{ConnectedAppsPage, account_key};
pub use cosmetics::Cosmetics;
pub use forum::{ForumInfo, ForumPost, ForumPosts, ForumView};
pub use gifs::{AskedPicture, GifPicker, GifPicture, GifView};
pub use gift::GiftDialog;
pub use interactions::{InteractionModal, Interactions, ModalField, SelectChoice, SelectMenu};
pub use join::{CreateServerDialog, InlineInvite, JoinDialog, SERVER_NAME_LIMIT};
pub use link_prompts::{EventPrompt, GiftPrompt, OAuthPrompt, permission_names};
pub use members::{BAN_HISTORY, RoleChoice, TIMEOUT_TIMES};
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
pub use members::{member_server, with_clubs};
pub use mfa::MfaPrompt;
pub use new_post::{NewPost, POST_TAGS, POST_TITLE_LIMIT};
pub use oauth::OAuthDialog;
pub use onboarding::OnboardingScreen;
pub use place_search::Place;
pub use places::{
    ChannelAsk, ChannelDialog, INVITE_AGES, INVITE_USES, InviteDialog, LeaveDialog, ListedCategory,
    SLOWMODES, ServerPrivacyDialog,
};
pub use polls::{
    ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT,
};
use preview::{preview_members, sample_actions};
pub use profile_editor::{
    BIO_LIMIT, NAME_LIMIT, NotAColour, PRONOUNS_LIMIT, PictureEdit, ProfileEditor, ProfileText,
    parse_colour,
};
use profiles::{dm_profile, keep_board, names_games, same_board};
pub use reactions::{ReactionTip, ReactionsWindow, TIP_PEOPLE};
pub use rooms::{MUTE_TIMES, MenuChoice, network_id, network_link};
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
    TemplatePage, TransferAsk, WELCOME, WELCOME_STICKER, emoji_name,
};
pub use slash::{CommandDraft, CommandRow, OptionDraft};
pub use stickers::{
    FREQUENT_STICKERS, SEARCH_RESULTS, ServerStickers, StickerPicker, StickerPicture, StickerUse,
};
pub use threads::{
    NewThread, THREAD_NAME_LIMIT, ThreadFrom, ThreadList, ThreadSearch, ThreadSections,
    default_thread_name,
};

/// The traits of every area: what a caller needs in scope to call the application's methods.
pub mod prelude {
    pub use super::conversation::*;
    pub use super::dispatch::*;
    #[cfg(feature = "plugins")]
    pub use super::plugins::{PluginsGlueActions, PluginsGlueQueries};
}
use prelude::*;
use state::prelude::*;

#[cfg(test)]
mod tests;
