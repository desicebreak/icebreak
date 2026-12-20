//! Colours for the code of a block on screen. `rune_highlights` lexes it, in
//! linear time and without regular expressions; what comes back is kept as
//! compact colour spans under a hash of the text, the language and the theme's
//! palette, so a block drawn again, or in another row, costs nothing.
//!
//! The lexers' memory is made on the first block and let go after each one:
//! blocks are lexed once, and a window with no code holds none of it.

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
    sync::OnceLock,
};

use rune::ColorSpan;
use rune_highlights::{Highlighter, Lang, Token};

use super::palette::{Palette, Role};

/// A block of more than this is drawn plain.
pub const MAX_BYTES: usize = 64 * 1024;
/// Lines past this are drawn plain.
const MAX_LINES: usize = 1000;
/// What the colour spans kept may add up to.
const CACHE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct Cache {
    spans: HashMap<u64, (Rc<[ColorSpan]>, u64)>,
    bytes: usize,
    tick: u64,
}

thread_local! {
    static LEXERS: RefCell<Highlighter> = RefCell::new(Highlighter::new());
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// The lexer for a fence's language: its own, the lexical fallback for a
/// name it hasn't one for, or none for plain text.
pub fn lang(name: &str) -> Lang {
    Lang::from_name_or_auto(name)
}

/// The colour spans of `text` as `lang`, or none when it's plain, too big, or
/// has nothing to colour.
pub fn spans(text: &str, lang: Lang, palette: &Palette) -> Option<Rc<[ColorSpan]>> {
    if lang == Lang::PLAIN || text.is_empty() || text.len() > MAX_BYTES {
        return None;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (text, lang.name(), palette.key).hash(&mut hasher);
    let key = hasher.finish();
    if let Some(hit) = CACHE.with_borrow_mut(|cache| {
        cache.tick += 1;
        let tick = cache.tick;
        cache.spans.get_mut(&key).map(|(spans, seen)| {
            *seen = tick;
            spans.clone()
        })
    }) {
        return (!hit.is_empty()).then_some(hit);
    }
    let found = lex(text, lang, palette);
    CACHE.with_borrow_mut(|cache| cache.insert(key, found.clone()));
    (!found.is_empty()).then_some(found)
}

/// The text up to its `MAX_LINES`th line.
fn head(text: &str) -> &str {
    text.match_indices('\n')
        .nth(MAX_LINES - 1)
        .map_or(text, |(at, _)| &text[..at])
}

fn lex(text: &str, lang: Lang, palette: &Palette) -> Rc<[ColorSpan]> {
    let tokens = LEXERS.with_borrow_mut(|lexers| {
        let tokens = lexers.highlight(lang, head(text));
        lexers.shrink_idle();
        tokens
    });
    let roles = roles();
    let mut spans: Vec<ColorSpan> = Vec::with_capacity(tokens.len());
    for (range, token) in tokens {
        let Some(role) = roles[token.index()] else {
            continue;
        };
        let color = palette.colour(role);
        match spans.last_mut() {
            Some(last) if last.end as usize == range.start && last.color == color => {
                last.end = range.end as u32;
            }
            _ => spans.push(ColorSpan::new(range.start as u32, range.end as u32, color)),
        }
    }
    spans.into()
}

impl Cache {
    fn insert(&mut self, key: u64, spans: Rc<[ColorSpan]>) {
        let size = std::mem::size_of_val(&*spans) + 64;
        while self.bytes + size > CACHE_BYTES {
            let Some(oldest) = self
                .spans
                .iter()
                .min_by_key(|(_, (_, seen))| *seen)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some((gone, _)) = self.spans.remove(&oldest) {
                self.bytes -= std::mem::size_of_val(&*gone) + 64;
            }
        }
        self.bytes += size;
        self.tick += 1;
        self.spans.insert(key, (spans, self.tick));
    }
}

/// What the spans of the cache add up to, in bytes.
#[cfg(test)]
fn cached_bytes() -> usize {
    CACHE.with_borrow(|cache| cache.bytes)
}

/// The role each token is coloured as, by the token's index.
fn roles() -> &'static [Option<Role>] {
    static ROLES: OnceLock<Box<[Option<Role>]>> = OnceLock::new();
    ROLES.get_or_init(|| Token::all().map(|token| resolve(token.name())).collect())
}

/// A capture name's role, or its nearest parent's (`keyword.control` is a
/// `keyword`); none for text in the code's own colour.
fn resolve(mut name: &str) -> Option<Role> {
    loop {
        if let Some(role) = known(name) {
            return role;
        }
        name = &name[..name.rfind('.')?];
    }
}

fn known(name: &str) -> Option<Option<Role>> {
    Some(match name {
        "attribute" | "selector.class" => Some(Role::Attribute),
        "boolean" | "constant" | "number" | "namespace" | "label" | "variant" | "string.escape"
        | "string.special" | "variable.special" => Some(Role::Number),
        "comment" | "hint" | "predictive" => Some(Role::Comment),
        "constructor" | "type" | "enum" | "tag.component.jsx" => Some(Role::Type),
        "diff.minus" => Some(Role::Removed),
        "diff.plus" => Some(Role::Added),
        "function" | "selector.id" => Some(Role::Function),
        "keyword"
        | "link_uri"
        | "preproc"
        | "punctuation.special"
        | "selector"
        | "tag"
        | "title" => Some(Role::Keyword),
        "keyword.operator" | "operator" | "selector.pseudo" | "punctuation" => {
            Some(Role::Punctuation)
        }
        "link_text" | "primary" => Some(Role::Link),
        "property" => Some(Role::Property),
        "string" | "text.literal" => Some(Role::String),
        "string.regex" => Some(Role::Regex),
        "embedded" | "emphasis" | "text" | "variable" | "none" | "background" | "foreground" => {
            None
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    fn palette() -> Palette {
        Palette::of(&Look::default())
    }

    #[test]
    fn rust_gets_coloured_spans_inside_the_text() {
        let text = "fn main() { let x = \"hi\"; // note\n}";
        let spans = spans(text, lang("rust"), &palette()).unwrap();
        assert!(!spans.is_empty());
        assert!(
            spans
                .iter()
                .all(|s| s.start < s.end && s.end as usize <= text.len())
        );
        assert!(spans.windows(2).all(|pair| pair[0].end <= pair[1].start));
    }

    #[test]
    fn a_second_ask_is_the_cached_spans_and_a_theme_is_its_own_entry() {
        let text = "let a = 1;\n";
        let first = spans(text, lang("javascript"), &palette()).unwrap();
        let again = spans(text, lang("javascript"), &palette()).unwrap();
        assert!(Rc::ptr_eq(&first, &again));
        let mut other = palette();
        other.key ^= 1;
        let themed = spans(text, lang("javascript"), &other).unwrap();
        assert!(!Rc::ptr_eq(&first, &themed));
    }

    #[test]
    fn plain_big_and_empty_text_get_nothing() {
        assert!(spans("x", Lang::PLAIN, &palette()).is_none());
        assert!(spans("", lang("rust"), &palette()).is_none());
        let big = "a".repeat(MAX_BYTES + 1);
        assert!(spans(&big, lang("rust"), &palette()).is_none());
        assert!(spans("hi", lang("text"), &palette()).is_none());
    }

    #[test]
    fn only_the_first_thousand_lines_are_lexed() {
        let text = "let a = 1;\n".repeat(1500);
        let spans = spans(&text, lang("javascript"), &palette()).unwrap();
        let last = spans.last().unwrap().end as usize;
        assert!(last <= head(&text).len());
        assert!(head(&text).lines().count() == MAX_LINES);
    }

    #[test]
    fn the_cache_stays_within_its_bytes() {
        for n in 0..400 {
            let text = format!("let value{n} = {n};\n").repeat(200);
            spans(&text, lang("javascript"), &palette());
        }
        assert!(cached_bytes() <= CACHE_BYTES);
    }

    #[test]
    fn capture_names_fall_back_to_their_parent() {
        assert_eq!(resolve("keyword.control"), Some(Role::Keyword));
        assert_eq!(resolve("string.escape"), Some(Role::Number));
        assert_eq!(resolve("punctuation.bracket.html"), Some(Role::Punctuation));
        assert_eq!(resolve("variable.parameter"), None);
        assert_eq!(resolve("comment.doc"), Some(Role::Comment));
    }
}
