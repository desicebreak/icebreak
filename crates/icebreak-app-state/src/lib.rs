//! The application's state: `Application`, `AppState`, the actions and effects, the state
//! of every area and what reads it, and the hook tables the assembler fills. The behaviour
//! of the areas is above it (`icebreak-app-conversation` and the crates beside it), and
//! `dispatch` and `apply` in `icebreak-core`. See `docs/architecture.md`.

pub mod action;
pub mod discord;
#[cfg(feature = "plugins")]
pub mod plugins;
pub mod startup;
pub mod state;
pub mod timestamps;
pub mod view_builder;
pub use state::*;

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use crate::state::prelude::*;
}

use icebreak_model::network::{Network, NetworkInfo};

/// The networks this build signs in to, Discord's first: what the window
/// asks, rather than the features it was built with.
pub fn networks() -> &'static [&'static NetworkInfo] {
    BUILT
}

static BUILT: &[&NetworkInfo] = &[
    #[cfg(feature = "discord")]
    &icebreak_model::network::DISCORD,
    #[cfg(feature = "matrix")]
    &icebreak_model::network::MATRIX,
];

/// Whether this build signs in to `network`.
pub fn signs_in(network: Network) -> bool {
    networks().contains(&network.info())
}
