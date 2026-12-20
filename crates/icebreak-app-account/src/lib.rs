//! The account area: profiles, sign-in prompts and the dialogs that join, gift and connect.

use icebreak_app_state::prelude::*;

pub mod connected_apps;
pub mod gift;
pub mod join;
pub mod mfa;
pub mod oauth;
pub mod profile_editor;
pub mod profiles;
pub mod scheduled_event;

pub use connected_apps::account_key;
pub use profiles::{dm_profile, keep_board, names_games, same_board};

/// The area's traits.
pub mod traits {
    pub use super::connected_apps::ConnectedAppsActions;
    pub use super::gift::GiftActions;
    pub use super::join::JoinActions;
    pub use super::mfa::{MfaActions, MfaQueries};
    pub use super::oauth::OauthActions;
    pub use super::profile_editor::ProfileEditorActions;
    pub use super::profiles::ProfilesActions;
    pub use super::scheduled_event::ScheduledEventActions;
}

/// What this area's behaviour may call: the traits of the areas below it and its own.
pub mod prelude {
    pub use super::traits::*;
    pub use icebreak_app_conversation::prelude::*;
}
