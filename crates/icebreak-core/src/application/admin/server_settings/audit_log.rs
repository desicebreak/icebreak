//! Audit Log, as Discord's server settings show it: who did what, newest
//! first, with the lines each row's arrow opens. Each page Discord sends is
//! put into Discord's sentences once, as it arrives, and only those are
//! kept. The templates are Discord's own, from its web client; see "Audit
//! Log" in docs/discord/server-settings.md.

use super::*;
use crate::application::state::server_settings::audit_log::{Piece, Span, Words, b, t};
use crate::chat::{AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser};
use crate::i18n::later;
use serde_json::Value;
use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_their_pieces_in_one_string() {
        let words = Words::new(vec![
            b("alice"),
            t(" set it until "),
            Piece::Time(1_792_599_600),
            b(""),
            // A mark in a name doesn't break the sentence.
            t(" for \u{1}bob"),
        ]);
        let spans: Vec<Span<'_>> = words.spans().collect();
        assert_eq!(
            spans,
            [
                Span::Bold("alice"),
                Span::Text(" set it until "),
                Span::Time(1_792_599_600),
                Span::Bold(""),
                Span::Text(" for bob"),
            ]
        );
        assert_eq!(Words::default().spans().count(), 0);
    }
}
