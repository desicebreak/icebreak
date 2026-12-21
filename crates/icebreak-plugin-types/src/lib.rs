//! The plugin system's types that the chat protocol and the Discord text
//! service name: [`MoreCall`], [`Output`], [`Note`] and [`News`], with the
//! small helpers that build what the plugins are told ([`envelope`],
//! [`content_type`], [`web_avatar`]).
//!
//! The first three are defined in the plugin crates, where their parts are:
//! `Output` is a widget tree and the slots it fills, and moving that closure
//! down is a change to `icebreak-plugins-ui`. They are re-exported here so
//! that the protocol names this crate and not the plugin crates' modules.
//! The contents come with the `plugins` feature; without it the crate is
//! empty.
#![cfg(feature = "plugins")]

mod news;

pub use icebreak_plugins::bridge::messages::Notice;
pub use icebreak_plugins::bridge::more_calls::MoreCall;
pub use icebreak_plugins_store::media::MAX_BYTES as MEDIA_MAX_BYTES;
pub use icebreak_plugins_store::rates::Note;
pub use icebreak_plugins_store::registry::Subscriptions;
pub use icebreak_plugins_ui::slots::Output;
pub use news::{News, content_type, envelope, web_avatar};
