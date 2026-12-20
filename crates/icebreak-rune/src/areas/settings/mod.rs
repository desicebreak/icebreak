//! Settings, signing in, accounts and the desktop settings it changes.

pub(crate) mod accounts;
pub(crate) mod area;
#[cfg_attr(desktop, path = "autostart.rs")]
#[cfg_attr(not(desktop), path = "autostart_unsupported.rs")]
pub(crate) mod autostart;
pub(crate) mod desktop_scheme;
pub(crate) mod keybinds;
pub(crate) mod legacy;
pub(crate) mod mfa;
pub(crate) mod settings;
pub(crate) mod signin;
pub(crate) mod signin_compact;
pub(crate) mod signin_matrix;
pub(crate) mod updates;
