//! The xdg-activation token a tray or notification click brings, which lets
//! a Wayland window come to the front.

use std::sync::{Mutex, PoisonError};

/// The xdg-activation token of the tray or notification click that's
/// opening the window, which lets a Wayland window come to the front.
#[derive(Default)]
pub struct Token(Mutex<Option<String>>);

impl Token {
    pub fn set(&self, token: &str) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(token.to_owned());
    }

    /// The token of the click that asked for the window, once.
    pub fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}
