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
pub use state::*;

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use crate::state::prelude::*;
}
