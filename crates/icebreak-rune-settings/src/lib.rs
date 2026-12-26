//! Settings, signing in, accounts and the desktop settings it changes.

pub mod accounts;
pub mod area;
#[cfg_attr(desktop, path = "autostart.rs")]
#[cfg_attr(not(desktop), path = "autostart_unsupported.rs")]
pub mod autostart;
pub mod desktop_scheme;
pub mod keybinds;
pub mod legacy;
pub mod mfa;
pub mod problems;
pub mod settings;
pub mod signin;
pub mod signin_compact;
pub mod updates;
pub mod verify;
