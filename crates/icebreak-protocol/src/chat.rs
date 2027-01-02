//! What the UI and the networks say to each other: `Command` and `Event`, and
//! the payloads they carry.
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use icebreak_model::{network::Network, voice};

use icebreak_model::chat::*;

mod account;
mod actions;
mod apps;
mod command;
mod event;
mod integrations;
mod managing;
mod members_page;
mod profile;
mod saved;
mod server_tag;
mod services;
mod settings;
mod settings_extras;
mod view;

pub use account::{Alert, AlertFrom, DiscordAccount, ForwardFailure, Notification, PluginAlert};
pub use actions::{
    BansAction, EmojiAction, InvitesAction, MEMBERS_CHUNK, MembersQuery, PickedSound, RoleAction,
    SoundAction, SoundForm, StickerAction, StickerForm,
};
#[cfg(feature = "plugins")]
pub use apps::{ArrangedEntry, PluginAsk};
pub use apps::{
    AuthorizedApp, CommandRun, ConnectedApps, EventPreview, GiftPreview, Interaction,
    LinkedAccount, OAuthGuild, OAuthPreview, OnboardingData, OnboardingOption, OnboardingPrompt,
    OnboardingSubmission, VerificationAnswer, VerificationField, VerificationForm,
    VerificationKind,
};
#[cfg(feature = "plugins")]
pub use command::PluginCommand;
pub use command::{
    AccountCommand, AppsCommand, Command, Direction, ExpressionCommand, History, MediaCommand,
    PeopleCommand, RoomCommand, Route, SendOptions, ServerCommand,
};
#[cfg(feature = "plugins")]
pub use event::PluginEvent;
pub use event::{
    AccountEvent, AppsEvent, Event, ExpressionEvent, MediaEvent, PeopleEvent, RoomEvent,
    ServerEvent,
};
pub use integrations::{
    AppCommand, CommandOverwrite, CommandRules, CommandScope, GRACE_DAYS, ServiceRules,
};
pub use managing::{
    AccessChange, AutoModRule, AutoModTrigger, CommunityChange, DiscoveryNeed, JoinWay,
    ServerAccess, ServerCommunity,
};
pub use members_page::{MemberSignal, MembersAction, MembersFilter, MembersOutcome, PruneQuery};
pub use profile::{
    MemberChange, OwnProfile, PickedPicture, ProfileChange, ProfilePicture, RelationshipChange,
};
pub use saved::{SavedCommand, SavedEvent};
pub use server_tag::{TagChange, TagProfile};
pub use services::{ADDABLE as ADDABLE_SERVICES, service_colour, service_name};
pub use settings::{
    AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser, Ban, BanRecord, ChannelOverwrite,
    GuildSettings, JoinMethod, ListedMember, MfaMethod, OverwriteChange, RoleChange, RoleDetail,
    RoleManager, RoleMember, ServerEmoji, ServerGame, ServerInvite, ServerPicture, ServerProfile,
    ServerRoles, ServerSettingsChange, ServerSettingsPage, ServerSound, ServerSticker, ServerTrait,
    ServerWidget, SettingsSection, VISIBILITY_PRIVATE, VISIBILITY_PUBLIC,
};
pub use settings_extras::{
    ServerIntegration, ServerSettingsExtraAction, ServerSettingsExtraOutcome, ServerTemplate,
    ServerWebhook,
};
pub use view::{AccountView, Connection, OwnAccount, SignedIn, ViewChanges};
