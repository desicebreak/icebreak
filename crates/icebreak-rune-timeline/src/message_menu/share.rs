//! Share Text and Share Message Link, where the platform has a share sheet
//! (a phone's).

use icebreak_model::chat::ChatMessage;
use icebreak_text::i18n::tr;

use super::{Act, Row, row_of};
use icebreak_rune_kit::window::Window;

/// Puts each row under the one that copies the same.
pub(super) fn rows(w: &Window, message: &ChatMessage, rows: &mut Vec<Row>) {
    if !w.can_share() {
        return;
    }
    let mut put = |copy: Act, row: Row| {
        let at = rows.iter().position(|r| r.act == copy);
        rows.insert(at.map_or(rows.len(), |at| at + 1), row);
    };
    if !message.body.is_empty() {
        put(
            Act::CopyText,
            row_of(Act::ShareText, "share-text", tr("Share Text"), None),
        );
    }
    if w.client.state().message_link(&message.item).is_some() {
        put(
            Act::CopyLink,
            row_of(Act::ShareLink, "share-link", tr("Share Message Link"), None),
        );
    }
}
