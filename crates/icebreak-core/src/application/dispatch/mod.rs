//! The assembler of the application: the `match`es that send every action and every event to
//! the area that handles it.

mod actions;
mod driver;
mod events;

pub use actions::*;
pub use driver::*;
pub use events::*;
