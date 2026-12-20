//! `Action`: what the window asks of the application, and `Effect`, what it asks of the world.

mod effect;
mod variants;

pub use effect::*;
pub use variants::Action;
