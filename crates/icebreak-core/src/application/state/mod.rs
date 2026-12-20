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
pub mod connected_apps;
pub mod gifs;
pub mod gift;
pub mod join;
pub mod link_prompts;
pub mod mfa;
mod misc;
pub mod oauth;
pub mod polls;
pub mod profile_editor;
pub mod reactions;
pub mod scheduled_event;
pub mod stickers;

pub use super::action::*;
pub use app_state::*;
pub use application::*;
pub use connected_apps::ConnectedAppsPage;
pub use gifs::{AskedPicture, GifPicker, GifPicture, GifView};
pub use gift::GiftDialog;
pub use join::{CreateServerDialog, InlineInvite, JoinDialog, SERVER_NAME_LIMIT};
pub use link_prompts::{EventPrompt, GiftPrompt, OAuthPrompt, permission_names};
pub use mfa::MfaPrompt;
pub use misc::*;
pub use oauth::OAuthDialog;
pub use polls::{
    ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT,
};
pub use profile_editor::{
    BIO_LIMIT, NAME_LIMIT, NotAColour, PRONOUNS_LIMIT, PictureEdit, ProfileEditor, ProfileText,
    parse_colour,
};
pub use reactions::{ReactionTip, ReactionsWindow, TIP_PEOPLE};
pub use scheduled_event::EventDialog;
pub use stickers::{
    FREQUENT_STICKERS, SEARCH_RESULTS, ServerStickers, StickerPicker, StickerPicture, StickerUse,
};

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use super::imports::*;
    pub use super::*;
}
