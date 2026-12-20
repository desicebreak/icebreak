//! The window's chrome pieces around the timeline: the composer's
//! strip and bars, and the dialogs and panels around the timeline
//! (`area/chrome.rs` is their hook).

pub(crate) mod active_now;
pub(crate) mod bell;
pub(crate) mod composer;
pub(crate) mod emoji_suggest;
mod extras_hint;
pub(crate) mod search;
pub(crate) mod thread_list;
pub(crate) mod unreads;

pub(crate) use icebreak_rune_kit::chrome::{ago, dialogs, modal, notice, tag_card};
