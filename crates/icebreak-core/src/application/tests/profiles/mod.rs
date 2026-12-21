//! Profiles and cards: what they show, and what they ask Discord for and when.

use super::*;
use icebreak_model::chat::Profile;
#[cfg(feature = "discord")]
use icebreak_model::chat::{ProfileGame, ProfileWidget, WishlistPlace};
#[cfg(feature = "discord")]
use icebreak_protocol::chat::OwnProfile;

/// A profile whose wishlist is at `id`.
#[cfg(feature = "discord")]
fn profile_with_wishlist(id: Option<&str>) -> OwnProfile {
    OwnProfile {
        fallback: Profile {
            wishlist_place: id.map(|id| WishlistPlace {
                id: id.to_owned(),
                private: false,
            }),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[cfg(feature = "discord")]
fn wishlist_asked(effects: &[Effect]) -> Option<&str> {
    match effects {
        [Effect::Backend(Command::Discord(DiscordCommand::Wishlist { id }))] => Some(id),
        _ => None,
    }
}

#[cfg(feature = "discord")]
/// A full profile on screen with a public wishlist at 90, and a game on its board.
fn full_profile_with_tabs(large: bool) -> Application {
    let mut app = new_application();
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "2".into(),
            wishlist_place: Some(WishlistPlace {
                id: "90".into(),
                private: false,
            }),
            widgets: vec![ProfileWidget {
                title: "Want to Play".into(),
                lists_games: true,
                games: vec![ProfileGame {
                    id: "7".into(),
                    name: "Unknown game".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
        large,
        ..Default::default()
    }));
    app
}

#[cfg(feature = "discord")]
mod cards;
mod loading;
mod wishlist_tabs;
