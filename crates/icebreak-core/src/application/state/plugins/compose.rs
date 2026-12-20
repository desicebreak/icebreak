//! A plugin's hold on a send.
//! (the behaviour is in the plugins area; this file holds the types)

use super::*;
use crate::application::Compose;

/// Only the request that started a hold can finish it. A message carries the
/// files and reply selected then, even if a different composer is now open.
pub struct PendingSend {
    pub id: u64,
    pub room: String,
    pub kind: PendingKind,
}

pub enum PendingKind {
    Edit {
        item: String,
    },
    Message {
        original: String,
        compose: Option<Compose>,
        files: Vec<crate::chat::OutgoingFile>,
    },
    /// A picked sticker's own draft ([`Application::plugins_send_sticker`]):
    /// the composer's text and files were never taken, so nothing goes back.
    Sticker {
        compose: Option<Compose>,
    },
}
