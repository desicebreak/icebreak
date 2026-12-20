//! Shared client behavior. UI adapters dispatch actions and render the resulting state.

mod account;
pub mod action;
mod admin;
mod conversation;
mod discord_account;
mod dispatch;
mod expressions;
#[cfg(feature = "plugins")]
pub mod plugins;
pub mod state;
pub use dispatch::install;

pub(crate) use account::{ActivityLinks, dm_profile, keep_board, names_games, same_board};
pub use account::{
    account_key, connected_apps, gift, join, mfa, oauth, profile_editor, profiles, scheduled_event,
};
pub use admin::{
    arrange, channel_groups, channel_permission, channel_settings, emoji_name, places,
    server_settings,
};
pub use conversation::{
    activity_panel, aside, browse, calls, commands, compose, cosmetics, custom_link,
    default_thread_name, emoji, emoji_card, emoji_for, ephemeral, forum, header, interactions,
    member_server, members, messages, network_id, network_link, new_post, onboarding, pack_sticker,
    peek, pictures, place_search, preview, remembered, rooms, server, session, slash, sticker,
    threads, unicode_link, unreads, with_clubs,
};
pub(crate) use conversation::{
    call_sounds, has_markdown, preview_members, preview_room, sample_actions, stage_files,
    too_many_files,
};
pub(crate) use expressions::room_server;
pub use expressions::{gifs, polls, reactions, stickers};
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
