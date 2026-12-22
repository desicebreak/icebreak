//! The Unicode picker's sections: Discord's categories, in its order.
use std::sync::{Arc, OnceLock};

use icebreak_text::i18n::later;

use super::{Emoji, table};

/// Discord's titles for its categories, as its English client shows them; for
/// the window to translate where it shows them.
const TITLES: [&str; table::CATEGORIES] = [
    later("People"),
    later("Nature"),
    later("Food"),
    later("Activities"),
    later("Travel"),
    later("Objects"),
    later("Symbols"),
    later("Flags"),
];

pub struct Group {
    pub title: &'static str,
    pub entries: Arc<[Emoji]>,
}

/// The sections, of the emoji `drawn` says the client draws. The first call
/// decides which those are: the fonts don't change while Icebreak runs.
pub fn groups(drawn: impl Fn(&str) -> bool) -> &'static [Group] {
    static GROUPS: OnceLock<Vec<Group>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        TITLES
            .into_iter()
            .enumerate()
            .map(|(at, title)| Group {
                title,
                entries: table::category(at)
                    .filter(|emoji| drawn(emoji.glyph()))
                    .collect(),
            })
            .collect()
    })
}

impl Group {
    pub fn matching(&self, query: &str) -> Arc<[Emoji]> {
        if query.is_empty() {
            return self.entries.clone();
        }
        self.entries
            .iter()
            .copied()
            .filter(|emoji| emoji.matches(query))
            .collect()
    }
}
