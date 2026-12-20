//! The conversation area: what the person does in a conversation, the rooms around it and
//! what the application keeps of them.

pub mod activity_panel;
pub mod aside;
pub mod browse;
pub mod calls;
pub mod commands;
pub mod compose;
pub mod cosmetics;
pub mod emoji;
pub mod emoji_card;
pub mod ephemeral;
pub mod forum;
pub mod header;
pub mod interactions;
pub mod members;
pub mod messages;
pub mod new_post;
pub mod onboarding;
pub mod peek;
pub mod pictures;
pub mod place_search;
pub mod preview;
pub mod remembered;
pub mod rooms;
pub mod server;
pub mod session;
pub mod slash;
pub mod threads;
pub mod unreads;

pub(crate) use calls::call_sounds;
pub(crate) use compose::{has_markdown, stage_files, too_many_files};
pub use emoji_card::{custom_link, emoji_for, pack_sticker, sticker, unicode_link};
pub use members::{member_server, with_clubs};

pub(crate) use preview::{preview_members, preview_room, sample_actions};
#[cfg(test)]
pub(crate) use remembered::shelved;
pub use rooms::{network_id, network_link};
pub use threads::default_thread_name;

/// The area's traits.
pub mod traits {
    pub use super::activity_panel::ActivityPanelActions;
    pub use super::aside::AsideActions;
    pub use super::browse::BrowseActions;
    pub use super::calls::CallsActions;
    pub use super::commands::{CommandsActions, CommandsQueries};
    pub use super::compose::{ComposeActions, ComposeQueries};
    pub use super::emoji::{EmojiActions, EmojiQueries};
    pub use super::ephemeral::EphemeralActions;
    pub use super::forum::{ForumActions, ForumQueries};
    pub use super::header::HeaderActions;
    pub use super::interactions::InteractionsActions;
    pub use super::members::{MembersActions, MembersQueries};
    pub use super::messages::{MessagesActions, MessagesQueries};
    pub use super::new_post::{NewPostActions, NewPostQueries};
    pub use super::onboarding::OnboardingActions;
    pub use super::peek::PeekActions;
    pub use super::pictures::{PicturesActions, PicturesQueries};
    pub use super::place_search::PlaceSearchActions;
    pub use super::preview::PreviewActions;
    pub use super::remembered::{RememberedActions, RememberedQueries};
    pub use super::rooms::RoomsActions;
    pub use super::server::{ServerActions, ServerQueries};
    pub use super::session::SessionActions;
    pub use super::slash::{SlashActions, SlashQueries};
    pub use super::threads::{ThreadsActions, ThreadsQueries};
    pub use super::unreads::UnreadsActions;
}

/// What this area's behaviour may call: its own traits, the lowest layer above the state.
pub(crate) mod prelude {
    pub use super::traits::*;
}
