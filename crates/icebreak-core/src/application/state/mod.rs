//! The application's state: its types and what reads them, below every area's behaviour.
//! See `plans/crate-split.md`, section 3.

mod imports;
use imports::*;
// Until the areas' types move into `state`: the root's names.
#[allow(unused_imports)]
use crate::application::*;

mod accessors_a;
mod accessors_b;
mod accessors_c;
mod app_state;
mod application;
mod misc;

pub use super::action::*;
pub use app_state::*;
pub use application::*;
pub use misc::*;

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use super::imports::*;
    pub use super::*;
}
