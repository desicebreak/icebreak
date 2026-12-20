//! What the UI and the networks say to each other: `Command` and `Event`, and
//! the payloads they carry.
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use icebreak_model::{network::Network, voice};

use icebreak_model::chat::*;

/// The services Discord's client offers to link, and their names and
/// colours; see `icebreak_discord_proto::connected_apps`.
#[cfg(feature = "discord")]
pub use icebreak_discord_proto::connected_apps::{
    ADDABLE as ADDABLE_SERVICES, service_colour, service_name,
};

mod account;
mod actions;
mod apps;
mod command;
mod event;
mod profile;
mod settings;
mod view;

pub use account::{Alert, DiscordAccount, ForwardFailure, Notification, PluginAlert};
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
    PeopleCommand, RoomCommand, Route, SendOptions, ServerCommand, Start,
};
#[cfg(feature = "plugins")]
pub use event::PluginEvent;
pub use event::{
    AccountEvent, AppsEvent, Event, ExpressionEvent, MediaEvent, PeopleEvent, RoomEvent,
    ServerEvent,
};
pub use profile::{
    MemberChange, OwnProfile, PickedPicture, ProfileChange, ProfilePicture, RelationshipChange,
};
pub use settings::{
    AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser, Ban, ChannelOverwrite, GuildSettings,
    JoinMethod, ListedMember, MfaMethod, OverwriteChange, RoleChange, RoleDetail, RoleManager,
    RoleMember, ServerEmoji, ServerIntegration, ServerInvite, ServerPicture, ServerProfile,
    ServerRoles, ServerSettingsChange, ServerSettingsExtraAction, ServerSettingsExtraOutcome,
    ServerSettingsPage, ServerSound, ServerSticker, ServerTemplate, ServerWebhook, SettingsSection,
};
pub use view::{AccountView, Connection, OwnAccount, SignedIn, ViewChanges};
