//! Discord's account session: linking and the saved login, the gateway, the
//! REST API, the cache kept on disk, Rich Presence and game detection, and the
//! [`service::Discord`] that ties them together.
//! See docs/discord/README.md.

pub mod api;
pub mod cache;
pub mod captcha;
pub mod commands;
pub mod cookies;
pub(crate) mod db;
pub mod game_detection;
pub mod gateway;
pub mod interactions;
pub mod media_policy;
pub mod mfa;
pub mod own_activity;
pub mod password_login;
pub mod plugin_activity;
pub mod presence_filter;
pub mod remote_auth;
#[cfg(any(target_os = "linux", windows))]
mod rpc;
pub mod service;
pub mod spotify;
pub mod token;
pub mod token_store;
