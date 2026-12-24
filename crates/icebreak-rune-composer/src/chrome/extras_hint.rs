//! A small note under the composer when the message about to go to Discord
//! uses what only Icebreak draws, such as a table: Discord's own app shows it
//! as typed.

use icebreak_model::chat::ChatRoom;
use icebreak_text::{discord_markdown, i18n::tr};
use rune::{El, text};

use icebreak_rune_kit::{look::type_, window::Window};

use std::{
    cell::Cell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

thread_local! {
    static EXTRAS_CACHE: Cell<Option<((usize, u64), bool)>> = const { Cell::new(None) };
}

fn uses_extras_cached(draft: &str) -> bool {
    if draft.is_empty() {
        return false;
    }
    let mut hasher = DefaultHasher::new();
    draft.hash(&mut hasher);
    let key = (draft.len(), hasher.finish());
    if let Some((cached_key, value)) = EXTRAS_CACHE.get()
        && cached_key == key
    {
        return value;
    }
    let value = discord_markdown::uses_extras(draft);
    EXTRAS_CACHE.set(Some((key, value)));
    value
}

pub(super) fn hint(w: &Window, room: &ChatRoom) -> Option<El> {
    if room.network.info().markup != icebreak_model::network::Markup::ChatMarkdown
        || !icebreak_rune_kit::markdown::extras(w)
        || !uses_extras_cached(&w.composer.text)
    {
        return None;
    }
    Some(
        text(tr("Shows as plain text in Discord's app"))
            .key("composer/extras-hint")
            .font(type_::SMALL)
            .color(w.look.muted)
            .px(16.0)
            .pb(2.0),
    )
}
