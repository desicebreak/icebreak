//! The open conversation: its messages, header, reactions, search and side panels.

pub(crate) mod actions;
pub(crate) mod area;
pub(crate) mod aside;
pub(crate) mod attachment;
pub(crate) mod chrome;
pub(crate) mod conversation;
pub(crate) mod embed;
pub(crate) mod fold;
pub(crate) mod forum;
pub(crate) mod header;
pub(crate) mod interaction_modals;
pub(crate) mod interactions;
pub(crate) mod media_menu;
pub(crate) mod message_cards;
pub(crate) mod message_extras;
pub(crate) mod message_keys;
pub(crate) mod message_menu;
pub(crate) mod message_quick;
pub(crate) mod panels;
pub(crate) mod reaction_tip;
pub(crate) mod reactions;
pub(crate) mod search_filters;
#[allow(
    clippy::module_inception,
    reason = "the group's folder becomes a crate of its own, whose root this is"
)]
pub(crate) mod timeline;
pub(crate) mod timeline_edges;
pub(crate) mod viewer;
pub(crate) mod viewer_zoom;
