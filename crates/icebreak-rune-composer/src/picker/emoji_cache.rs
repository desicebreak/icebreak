//! Cached derived data for the Emoji tab of the Expression Picker so hover
//! redraws reuse resolved sets, favorites, filtered sections, and footer
//! lookup maps without recomputing on every pointer move.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use icebreak_app_account::prelude::*;
use icebreak_model::{chat::CustomEmoji, emoji as names, ids, network::Network};
use icebreak_rune_kit::{
    emoji_fonts::{self, draws},
    icons,
    window::Window,
};
use icebreak_text::i18n::{self, tr};

use super::PickerTarget;

pub(super) type Favorites = HashMap<Arc<str>, Arc<str>>;

pub(super) enum SectionIcon {
    Glyph(&'static rune::Icon),
    Server { name: String, icon: Option<String> },
    Category(usize),
}

pub(super) enum MixedItem {
    Unicode(&'static str),
    Custom(CustomEmoji),
}

pub(super) enum SectionItems {
    Custom {
        prefix: &'static str,
        items: Vec<CustomEmoji>,
    },
    Mixed {
        prefix: &'static str,
        items: Vec<MixedItem>,
    },
    Unicode {
        entries: Arc<[names::Emoji]>,
    },
}

impl SectionItems {
    /// The addresses of the pictures of `count` tiles from the `first`.
    pub(super) fn pictures(&self, first: usize, count: usize) -> impl Iterator<Item = &str> {
        let (custom, mixed) = match self {
            Self::Custom { items, .. } => (items.as_slice(), [].as_slice()),
            Self::Mixed { items, .. } => ([].as_slice(), items.as_slice()),
            Self::Unicode { .. } => ([].as_slice(), [].as_slice()),
        };
        let custom = custom.iter().skip(first).take(count);
        let mixed = mixed.iter().skip(first).take(count);
        custom
            .chain(mixed.filter_map(|item| match item {
                MixedItem::Custom(emoji) => Some(emoji),
                MixedItem::Unicode(_) => None,
            }))
            .map(|emoji| emoji.picture.as_str())
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Self::Custom { items, .. } => items.len(),
            Self::Mixed { items, .. } => items.len(),
            Self::Unicode { entries } => entries.len(),
        }
    }
}

pub(super) struct EmojiSection {
    pub title: String,
    pub icon: SectionIcon,
    pub items: SectionItems,
}

pub(super) struct EmojiPlan {
    pub stamp: u64,
    pub favorites: Arc<Favorites>,
    pub sections: Vec<EmojiSection>,
    pub by_id: HashMap<String, (CustomEmoji, String)>,
    pub first: Option<String>,
    pub matched: bool,
}

#[derive(PartialEq, Eq)]
struct CacheKey {
    window_ptr: usize,
    query: String,
    tone: u8,
    target_kind: u8,
    selected: Option<String>,
    selection_version: u64,
    nitro: bool,
    lang: usize,
    view_ptr: usize,
    state_hash: u64,
}

struct CachedEmoji {
    key: CacheKey,
    plan: Arc<EmojiPlan>,
}

thread_local! {
    static EMOJI_CACHE: RefCell<Option<CachedEmoji>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    EMOJI_CACHE.with(|cache| *cache.borrow_mut() = None);
}

fn hash_bytes(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn hash_str(h: u64, s: &str) -> u64 {
    hash_bytes(hash_bytes(h, s.as_bytes()), &[0xff])
}

fn hash_slice(mut h: u64, items: &[String]) -> u64 {
    h = hash_bytes(h, &(items.len() as u64).to_le_bytes());
    for item in items {
        h = hash_str(h, item);
    }
    h
}

fn contains_ignore_ascii_case(haystack: &str, needle_lower: &str) -> bool {
    let hay = haystack.as_bytes();
    let needle = needle_lower.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// What the footer says of a Unicode emoji: its glyph, then its name.
pub(super) fn describe(glyph: &str) -> String {
    format!("{glyph}  {}", names::shortcode(glyph))
}

fn build_key(w: &Window, query: &str, tone: u8) -> CacheKey {
    let state = w.client.state();
    let account_state = state.discord();
    let account = &account_state.emojis;
    let target_kind = match w.picker.target {
        PickerTarget::Composer | PickerTarget::Aside => 0,
        PickerTarget::React(_) => 1,
        PickerTarget::Status => 2,
    };
    let used = match w.picker.target {
        PickerTarget::React(_) => &account.reactions,
        _ => &account.frequent,
    };
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = hash_slice(h, &account.favorites);
    h = hash_slice(h, used);
    h = hash_slice(h, &account.reactions);
    let uses = w.client.app.reaction_uses();
    h = hash_bytes(h, &(uses.len() as u64).to_le_bytes());
    let mut uses_xor = 0u64;
    for (k, &count) in uses {
        let entry = hash_str(0xcbf2_9ce4_8422_2325u64, k) ^ u64::from(count).rotate_left(17);
        uses_xor ^= entry;
    }
    h = hash_bytes(h, &uses_xor.to_le_bytes());
    if w.picker.target != PickerTarget::Status
        && let Some(id) = state.selected.as_deref().and_then(ids::server_of)
    {
        if let Some(top) = account_state.top_emojis.get(id) {
            h = hash_slice(h, top);
        }
        if let Some(server) = state.servers.iter().find(|server| server.id == id) {
            h = hash_str(h, &server.name);
        }
    }
    h = hash_bytes(h, &(state.servers.len() as u64).to_le_bytes());
    for server in &state.servers {
        h = hash_str(h, &server.id);
        h = hash_str(h, &server.name);
        if let Some(icon) = server.icon.as_deref() {
            h = hash_str(h, icon);
        }
    }
    let view_ptr = state
        .view(Network::Discord)
        .map_or(0usize, |v| Arc::as_ptr(v) as usize);
    CacheKey {
        window_ptr: w as *const Window as usize,
        query: query.to_owned(),
        tone,
        target_kind,
        selected: state.selected.clone(),
        selection_version: state.selection_version,
        nitro: w.client.app.discord_nitro(),
        lang: i18n::language().index(),
        view_ptr,
        state_hash: h,
    }
}

pub(super) fn get_or_build(w: &Window, query: &str, tone: u8) -> Arc<EmojiPlan> {
    let key = build_key(w, query, tone);
    if let Some(plan) = EMOJI_CACHE.with(|cache| {
        cache
            .borrow()
            .as_ref()
            .filter(|entry| entry.key == key)
            .map(|entry| Arc::clone(&entry.plan))
    }) {
        return plan;
    }
    let plan = Arc::new(build_plan(w, query, tone));
    EMOJI_CACHE.with(|cache| {
        *cache.borrow_mut() = Some(CachedEmoji {
            key,
            plan: Arc::clone(&plan),
        });
    });
    plan
}

fn build_plan(w: &Window, query: &str, tone: u8) -> EmojiPlan {
    let state = w.client.state();
    let sets = w.client.app.emoji_sets();
    let by_id_ref: HashMap<&str, &CustomEmoji> = sets
        .iter()
        .flat_map(|s| &s.emoji)
        .map(|e| (e.id.as_str(), e))
        .collect();
    let mut by_id: HashMap<String, (CustomEmoji, String)> = HashMap::with_capacity(by_id_ref.len());
    for set in &sets {
        for emoji in &set.emoji {
            by_id
                .entry(emoji.id.clone())
                .or_insert_with(|| (emoji.clone(), set.server.clone()));
        }
    }
    let account_state = state.discord();
    let account = &account_state.emojis;
    let mut favorites = Favorites::new();
    let mut ordered = Vec::new();
    for stored in &account.favorites {
        if let Some(key) = names::discord_key(stored, &by_id_ref)
            .map(|v| v.0)
            .or_else(|| names::unicode_glyph(stored).map(str::to_owned))
            && !favorites.contains_key(key.as_str())
        {
            let fav_key: Arc<str> = Arc::from(key.as_str());
            let val = if stored == key.as_str() {
                Arc::clone(&fav_key)
            } else {
                Arc::from(stored.as_str())
            };
            favorites.insert(fav_key, val);
            ordered.push(key);
        }
    }
    let favorites = Arc::new(favorites);
    let mut sections = Vec::new();
    let mut first = None::<String>;
    if query.is_empty() {
        if w.picker.target != PickerTarget::Status
            && let Some(id) = state.selected.as_deref().and_then(ids::server_of)
            && let Some(top) = account_state.top_emojis.get(id)
            && let Some(server) = state.servers.iter().find(|server| server.id == id)
        {
            let items: Vec<CustomEmoji> = top
                .iter()
                .filter_map(|id| by_id_ref.get(id.as_str()).map(|e| (*e).clone()))
                .collect();
            if let Some(head) = items.first() {
                first.get_or_insert_with(|| format!("custom/{}", head.id));
                sections.push(EmojiSection {
                    title: i18n::fill(tr("Top Emojis in {}"), &[&server.name]),
                    icon: SectionIcon::Glyph(&icons::TROPHY),
                    items: SectionItems::Custom {
                        prefix: "top",
                        items,
                    },
                });
            }
        }
        let used = match w.picker.target {
            PickerTarget::React(_) => &account.reactions,
            _ => &account.frequent,
        };
        let mut frequent: Vec<_> = names::discord_keys(used, &by_id_ref)
            .into_iter()
            .map(|v| v.0)
            .collect();
        let base_seen: HashSet<&str> = frequent.iter().map(String::as_str).collect();
        let mut added = Vec::new();
        let mut added_seen = HashSet::new();
        for key in w
            .client
            .app
            .frequent_reactions_in(state.selected.as_deref(), 16)
        {
            if !base_seen.contains(key.as_str()) && added_seen.insert(key.clone()) {
                added.push(key);
            }
        }
        drop(base_seen);
        frequent.extend(added);
        for (prefix, title, keys, icon) in [
            ("fav", tr("Favorites"), ordered, &icons::STAR_FILLED),
            ("freq", tr("Frequently Used"), frequent, &icons::CLOCK),
        ] {
            let mut items = Vec::new();
            for key in &keys {
                if let Some(glyph) = names::unicode_glyph(key) {
                    if !draws(glyph) {
                        continue;
                    }
                    first.get_or_insert_with(|| describe(emoji_fonts::toned(glyph, tone)));
                    items.push(MixedItem::Unicode(glyph));
                } else if let Some(e) = key.rsplit_once(':').and_then(|(_, id)| by_id_ref.get(id)) {
                    first.get_or_insert_with(|| format!("custom/{}", e.id));
                    items.push(MixedItem::Custom((*e).clone()));
                }
            }
            if !items.is_empty() {
                sections.push(EmojiSection {
                    title: title.to_owned(),
                    icon: SectionIcon::Glyph(icon),
                    items: SectionItems::Mixed { prefix, items },
                });
            }
        }
    }
    let mut matched = false;
    for set in &sets {
        let mut items = Vec::new();
        for emoji in &set.emoji {
            if !query.is_empty() && !contains_ignore_ascii_case(&emoji.text, query) {
                continue;
            }
            first.get_or_insert_with(|| format!("custom/{}", emoji.id));
            items.push(emoji.clone());
        }
        if !items.is_empty() {
            matched = true;
            sections.push(EmojiSection {
                title: set.server.clone(),
                icon: SectionIcon::Server {
                    name: set.server.clone(),
                    icon: set.icon.clone(),
                },
                items: SectionItems::Custom {
                    prefix: "custom",
                    items,
                },
            });
        }
    }
    for (at, group) in names::picker::groups(draws).iter().enumerate() {
        let entries = group.matching(query);
        if entries.is_empty() {
            continue;
        }
        if let Some(entry) = entries.first() {
            first.get_or_insert_with(|| describe(emoji_fonts::toned(entry.glyph(), tone)));
        }
        matched = true;
        sections.push(EmojiSection {
            title: tr(group.title).to_owned(),
            icon: SectionIcon::Category(at),
            items: SectionItems::Unicode { entries },
        });
    }
    EmojiPlan {
        stamp: super::rows::stamp(),
        favorites,
        sections,
        by_id,
        first,
        matched,
    }
}
