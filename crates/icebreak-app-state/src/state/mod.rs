//! The application's state: its types and what reads them, below every area's behaviour.

mod imports;
use imports::*;

mod accessors_a;
mod accessors_b;
mod accessors_c;
mod account_view;
mod accounts;
pub mod activity_panel;
mod app_state;
mod application;
pub mod arrange;
pub mod aside;
pub mod browse;
pub mod channel_settings;
pub mod commands;
pub mod connected_apps;
pub mod cosmetics;
pub mod emoji_card;
pub mod ephemeral;
pub mod first_look;
pub mod forum;
pub mod gifs;
pub mod gift;
pub mod header;
pub mod images_ahead;
pub mod interactions;
pub mod join;
pub mod link_prompts;
pub mod members;
pub mod mfa;
mod misc;
pub mod new_post;
mod notice;
pub mod oauth;
pub mod onboarding;
pub mod opening;
mod person_menu;
pub mod place_search;
pub mod places;
#[cfg(feature = "plugins")]
pub mod plugins;
pub mod polls;
pub mod profile_editor;
pub mod profiles;
pub mod reactions;
pub mod report;
pub mod rooms;
pub mod saved;
pub mod scheduled_event;
pub mod server;
pub mod server_settings;
mod share_places;
pub mod slash;
pub mod speech;
pub mod stickers;
pub mod threads;

pub use super::action::*;
mod hooks;
mod network_taps;
pub use accounts::{AccountState, Accounts};
pub use app_state::*;
pub use application::*;
pub use arrange::{Landing, MoveSync};
pub use browse::{BrowseChannels, BrowsedChannel, BrowsedKind};
pub use channel_settings::{
    ChannelInput, ChannelSection, ChannelSettingsScreen, OverwriteConfirm, OverwriteRules,
    OverwriteState, Overwrites,
};
pub use commands::{AppCommands, CommandTarget, SlashCommand};
pub use connected_apps::ConnectedAppsPage;
pub use cosmetics::Cosmetics;
pub use forum::{ForumInfo, ForumPost, ForumPosts, ForumView};
pub use gifs::{AskedPicture, GifPicker, GifPicture, GifView};
pub use gift::GiftDialog;
pub use hooks::*;
pub use interactions::{InteractionModal, Interactions, ModalField, SelectChoice, SelectMenu};
pub use join::{CreateServerDialog, InlineInvite, JoinDialog, SERVER_NAME_LIMIT};
pub use link_prompts::{EventPrompt, GiftPrompt, OAuthPrompt, permission_names};
pub use members::{BAN_HISTORY, RoleChoice, TIMEOUT_TIMES};
pub use mfa::MfaPrompt;
pub use misc::*;
pub use network_taps::*;
pub use new_post::{NewPost, POST_TAGS, POST_TITLE_LIMIT};
pub use notice::StatusNotice;
pub use oauth::OAuthDialog;
pub use onboarding::OnboardingScreen;
pub use place_search::Place;
pub use places::{
    ChannelAsk, ChannelDialog, FOLDER_NAME_LIMIT, FolderDialog, INVITE_AGES, INVITE_USES,
    InviteDialog, LeaveDialog, ListedCategory, SLOWMODES, ServerPrivacyDialog,
};
pub use polls::{
    ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT,
};
pub use profile_editor::{
    BIO_LIMIT, NAME_LIMIT, NotAColour, PRONOUNS_LIMIT, PictureEdit, ProfileEditor, ProfileText,
    parse_colour,
};
pub use reactions::{ReactionTip, ReactionsWindow, TIP_PEOPLE};
pub use report::{ReportDialog, ReportFlow, ReportSending, ReportStage};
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
    TemplatePage, TransferAsk, WELCOME, WELCOME_STICKER,
};
pub use slash::{CommandDraft, CommandRow, OptionDraft};
pub use speech::Speaking;
pub use stickers::{FREQUENT_STICKERS, SEARCH_RESULTS, ServerStickers, StickerPicker, StickerUse};
pub use threads::{
    NewThread, THREAD_NAME_LIMIT, ThreadFrom, ThreadList, ThreadSearch, ThreadSections,
};

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use super::imports::*;
    pub use super::*;
}
