//! Shared client behavior. UI adapters dispatch actions and render the resulting state.

mod account;
pub mod action;
mod admin;
mod conversation;
mod dispatch;
mod expressions;
pub mod state;

mod activity_panel;
mod aside;
mod browse;
mod calls;
mod commands;
mod compose;
mod cosmetics;
mod discord_account;
pub mod emoji_card;
mod ephemeral;
mod forum;
mod header;
mod interactions;
mod members;
mod messages;
mod new_post;
mod onboarding;
mod peek;
mod place_search;
#[cfg(feature = "plugins")]
pub mod plugins;
mod preview;
mod rooms;
mod server;
mod session;
mod slash;
mod threads;
mod unreads;

pub(crate) use account::{ActivityLinks, dm_profile, keep_board, names_games, same_board};
pub use account::{
    account_key, connected_apps, gift, join, mfa, oauth, profile_editor, profiles, scheduled_event,
};
pub use admin::{
    arrange, channel_groups, channel_permission, channel_settings, emoji_name, places,
    server_settings,
};
pub use browse::{BrowseChannels, BrowsedChannel, BrowsedKind};
use calls::call_sounds;
pub use commands::{AppCommands, CommandTarget, SlashCommand};
use compose::has_markdown;
pub use conversation::{emoji, pictures, remembered};
pub use cosmetics::Cosmetics;
pub(crate) use expressions::room_server;
pub use expressions::{gifs, polls, reactions, stickers};
pub use forum::{ForumInfo, ForumPost, ForumPosts, ForumView};
pub use interactions::{InteractionModal, Interactions, ModalField, SelectChoice, SelectMenu};
pub use members::{BAN_HISTORY, RoleChoice, TIMEOUT_TIMES};
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
pub use members::{member_server, with_clubs};
pub use new_post::{NewPost, POST_TAGS, POST_TITLE_LIMIT};
pub use onboarding::OnboardingScreen;
pub use place_search::Place;
use preview::{preview_members, sample_actions};
pub use rooms::{MUTE_TIMES, MenuChoice, network_id, network_link};
pub use slash::{CommandDraft, CommandRow, OptionDraft};
pub use state::*;
pub use threads::{
    NewThread, THREAD_NAME_LIMIT, ThreadFrom, ThreadList, ThreadSearch, ThreadSections,
    default_thread_name,
};

/// The traits of every area: what a caller needs in scope to call the application's methods.
pub mod prelude {
    pub use super::account::traits::*;
    pub use super::admin::traits::*;
    pub use super::conversation::traits::*;
    pub use super::dispatch::*;
    pub use super::expressions::traits::*;
    #[cfg(feature = "plugins")]
    pub use super::plugins::{PluginsGlueActions, PluginsGlueQueries};
}
use prelude::*;
use state::prelude::*;

#[cfg(test)]
mod tests;
