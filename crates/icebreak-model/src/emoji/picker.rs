//! The Unicode picker shares a single index of the bundled emoji data.
use std::sync::{Arc, OnceLock};

use super::{category, names, offered};

#[derive(Clone, Copy)]
pub struct Entry {
    pub glyph: &'static str,
    pub name: &'static str,
    emoji: Option<&'static emojis::Emoji>,
}

pub struct Group {
    pub icon: &'static str,
    pub title: &'static str,
    pub entries: Arc<[Entry]>,
}

pub fn groups() -> &'static [Group] {
    static GROUPS: OnceLock<Vec<Group>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        emojis::Group::iter()
            .map(|group| {
                let (icon, title) = category(group);
                let mut entries: Vec<_> = group
                    .emojis()
                    .filter(|emoji| offered(emoji, |_| true))
                    .map(|emoji| Entry {
                        glyph: emoji.as_str(),
                        name: name(emoji),
                        emoji: Some(emoji),
                    })
                    .collect();
                if group == emojis::Group::Symbols {
                    entries.extend(super::regional_indicators().iter().rev().map(
                        |&(name, glyph)| Entry {
                            name,
                            glyph,
                            emoji: None,
                        },
                    ));
                }
                Group {
                    icon,
                    title,
                    entries: entries.into(),
                }
            })
            .collect()
    })
}

/// Prefer the name the account uses for a favorite over a GitHub alias.
fn name(emoji: &'static emojis::Emoji) -> &'static str {
    let glyph = emoji.as_str();
    names::FIRST
        .binary_search_by_key(&glyph, |(key, _)| *key)
        .ok()
        .map(|at| names::FIRST[at].1)
        .or_else(|| emoji.shortcode())
        .unwrap_or_else(|| emoji.name())
}

impl Group {
    pub fn matching(&self, query: &str) -> Arc<[Entry]> {
        if query.is_empty() {
            return self.entries.clone();
        }
        self.entries
            .iter()
            .copied()
            .filter(|emoji| {
                emoji.glyph.contains(query)
                    || emoji.name.contains(query)
                    || emoji.emoji.is_some_and(|e| super::matches(e, query))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_every_category_and_searches_glyphs_and_aliases() {
        let groups = groups();
        assert_eq!(groups.len(), 9);
        assert!(groups.iter().map(|g| g.entries.len()).sum::<usize>() > 1500);
        assert_eq!(
            groups
                .iter()
                .map(|g| g.matching("regional_indicator_").len())
                .sum::<usize>(),
            26
        );
        for query in ["👍", "thumbsup", "+1"] {
            assert!(
                groups
                    .iter()
                    .any(|g| g.matching(query).iter().any(|emoji| emoji.glyph == "👍"))
            );
        }
        assert!(
            groups
                .iter()
                .all(|g| Arc::ptr_eq(&g.entries, &g.matching("")))
        );
    }
}
