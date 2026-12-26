//! Cached derived collections for the Stickers tab so hovering across tiles
//! does not re-list collections, re-scan favorites, or rebuild footer origins.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
};

use icebreak_model::chat::Sticker;
use icebreak_rune_kit::window::Window;

pub(super) struct StickerItem {
    pub sticker: Sticker,
    pub usable: bool,
    pub is_fav: bool,
}

pub(super) struct StickerSection {
    pub id: String,
    pub name: String,
    pub cover_picture: Option<String>,
    pub items: Vec<StickerItem>,
}

pub(super) struct StickerMeta {
    pub sticker: Sticker,
    pub origin: Option<String>,
    pub server_id: Option<String>,
}

pub(super) struct StickerPlan {
    pub stamp: u64,
    pub sections: Vec<StickerSection>,
    pub by_id: HashMap<String, StickerMeta>,
    pub first: Option<String>,
}

#[derive(PartialEq, Eq)]
struct CacheKey {
    window_ptr: usize,
    nitro: bool,
    server_for: Option<String>,
    external: bool,
    unlocked: bool,
    query: String,
    state_hash: u64,
}

struct CachedStickers {
    key: CacheKey,
    plan: Arc<StickerPlan>,
}

thread_local! {
    static STICKER_CACHE: RefCell<Option<CachedStickers>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    STICKER_CACHE.with(|cache| *cache.borrow_mut() = None);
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

fn hash_sticker(mut h: u64, s: &Sticker) -> u64 {
    h = hash_str(h, &s.id);
    h = hash_str(h, &s.name);
    h = hash_str(h, &s.picture);
    h = hash_bytes(h, &[u8::from(s.usable)]);
    h
}

fn build_key(w: &Window, nitro: bool) -> CacheKey {
    let stickers = &w.client.state().stickers;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    h = hash_bytes(h, &(stickers.servers.len() as u64).to_le_bytes());
    for server in &stickers.servers {
        h = hash_str(h, &server.id);
        h = hash_str(h, &server.name);
        h = hash_bytes(h, &(server.stickers.len() as u64).to_le_bytes());
        for s in &server.stickers {
            h = hash_sticker(h, s);
        }
    }
    h = hash_bytes(h, &(stickers.packs.len() as u64).to_le_bytes());
    for pack in &stickers.packs {
        h = hash_str(h, &pack.id);
        h = hash_str(h, &pack.name);
        h = hash_str(h, &pack.cover);
        h = hash_bytes(h, &(pack.stickers.len() as u64).to_le_bytes());
        for s in &pack.stickers {
            h = hash_sticker(h, s);
        }
    }
    h = hash_bytes(h, &(stickers.favorites.len() as u64).to_le_bytes());
    for s in &stickers.favorites {
        h = hash_sticker(h, s);
    }
    h = hash_bytes(h, &(stickers.discord_favorites.len() as u64).to_le_bytes());
    for id in &stickers.discord_favorites {
        h = hash_str(h, id);
    }
    h = hash_bytes(h, &(stickers.uses.len() as u64).to_le_bytes());
    for entry in &stickers.uses {
        h = hash_str(h, &entry.sticker.id);
        h = hash_bytes(h, &entry.uses.to_le_bytes());
    }
    h = hash_bytes(h, &(stickers.discord_used.len() as u64).to_le_bytes());
    for (id, place) in &stickers.discord_used {
        h = hash_str(h, id);
        h = hash_bytes(h, &place.total.to_le_bytes());
        h = hash_bytes(h, &(place.recent.len() as u64).to_le_bytes());
        if let Some(&last) = place.recent.last() {
            h = hash_bytes(h, &last.to_le_bytes());
        }
    }
    h = hash_bytes(h, &(stickers.unavailable.len() as u64).to_le_bytes());
    let mut unavail_xor = 0u64;
    for id in &stickers.unavailable {
        unavail_xor ^= hash_str(0xcbf2_9ce4_8422_2325u64, id);
    }
    h = hash_bytes(h, &unavail_xor.to_le_bytes());
    CacheKey {
        window_ptr: w as *const Window as usize,
        nitro,
        server_for: stickers.server_for.clone(),
        external: stickers.external,
        unlocked: stickers.unlocked,
        query: stickers.query.clone(),
        state_hash: h,
    }
}

pub(super) fn get_or_build(w: &Window, nitro: bool) -> Arc<StickerPlan> {
    let key = build_key(w, nitro);
    if let Some(plan) = STICKER_CACHE.with(|cache| {
        cache
            .borrow()
            .as_ref()
            .filter(|entry| entry.key == key)
            .map(|entry| Arc::clone(&entry.plan))
    }) {
        return plan;
    }
    let plan = Arc::new(build_plan(w, nitro));
    STICKER_CACHE.with(|cache| {
        *cache.borrow_mut() = Some(CachedStickers {
            key,
            plan: Arc::clone(&plan),
        });
    });
    plan
}

fn build_plan(w: &Window, nitro: bool) -> StickerPlan {
    let stickers = &w.client.state().stickers;
    let favorites: HashSet<&str> = stickers
        .discord_favorites
        .iter()
        .map(String::as_str)
        .chain(stickers.favorites.iter().map(|s| s.id.as_str()))
        .collect();
    let mut server_origin: HashMap<&str, (&str, &str)> = HashMap::new();
    for server in &stickers.servers {
        for own in &server.stickers {
            server_origin
                .entry(own.id.as_str())
                .or_insert((server.name.as_str(), server.id.as_str()));
        }
    }
    let collections = stickers.listed(nitro);
    let mut sections = Vec::with_capacity(collections.len());
    let mut by_id = HashMap::new();
    let mut first = None::<String>;
    for collection in collections {
        let cover_picture = collection
            .stickers
            .iter()
            .find(|(sticker, _)| sticker.id == collection.cover)
            .or_else(|| collection.stickers.first())
            .map(|(sticker, _)| sticker.picture.clone());
        let mut items = Vec::with_capacity(collection.stickers.len());
        for (sticker, usable) in collection.stickers {
            first.get_or_insert_with(|| sticker.id.clone());
            let (origin, server_id) = match server_origin.get(sticker.id.as_str()) {
                Some(&(name, sid)) => (Some(name.to_owned()), Some(sid.to_owned())),
                None => (
                    (!matches!(collection.id, "favorites" | "frequent"))
                        .then(|| collection.name.to_owned()),
                    None,
                ),
            };
            by_id.insert(
                sticker.id.clone(),
                StickerMeta {
                    sticker: sticker.clone(),
                    origin,
                    server_id,
                },
            );
            items.push(StickerItem {
                is_fav: favorites.contains(sticker.id.as_str()),
                sticker: sticker.clone(),
                usable,
            });
        }
        sections.push(StickerSection {
            id: collection.id.to_owned(),
            name: collection.name.to_owned(),
            cover_picture,
            items,
        });
    }
    StickerPlan {
        stamp: super::rows::stamp(),
        sections,
        by_id,
        first,
    }
}
