//! Shared client behavior. UI adapters dispatch actions and render the resulting state.

use icebreak_app_account as account;
use icebreak_app_admin as admin;
use icebreak_app_conversation as conversation;
mod discord_account;
mod dispatch;
pub use dispatch::{install, new_application};
use icebreak_app_expressions as expressions;
#[cfg(feature = "plugins")]
pub use icebreak_app_plugins as plugins;
/// The state and the actions live in `icebreak-app-state`, and keep their paths here.
pub use icebreak_app_state::{action, state};

pub(crate) use account::dm_profile;
pub use account::{
    account_key, connected_apps, gift, join, mfa, oauth, profile_editor, profiles, scheduled_event,
};
pub use admin::{
    arrange, channel_groups, channel_permission, channel_settings, emoji_name, places,
    server_settings,
};
pub(crate) use conversation::call_sounds;
pub use conversation::{
    activity_panel, aside, browse, calls, commands, compose, cosmetics, custom_link,
    default_thread_name, emoji, emoji_card, emoji_for, ephemeral, forum, header, interactions,
    members, messages, new_post, onboarding, pack_sticker, peek, pictures, place_search, preview,
    remembered, rooms, server, session, slash, sticker, threads, unicode_link, unreads,
};
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
mod member_fixture;
pub use expressions::{gifs, polls, reactions, stickers};
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
pub use member_fixture::{member_server, with_clubs};
pub use state::*;

/// The traits of every area: what a caller needs in scope to call the application's methods.
pub mod prelude {
    pub use super::account::traits::*;
    pub use super::admin::traits::*;
    pub use super::conversation::traits::*;
    pub use super::discord_account::DiscordAccountActions;
    pub use super::dispatch::*;
    pub use super::expressions::traits::*;
    #[cfg(feature = "plugins")]
    pub use super::plugins::traits::*;
}
#[cfg(test)]
use prelude::*;
use state::prelude::*;

#[cfg(test)]
mod tests;
