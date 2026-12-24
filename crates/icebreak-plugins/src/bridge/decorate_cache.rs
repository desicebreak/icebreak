//! What each plugin answered about each message on screen, so a row that
//! scrolls back into view costs a lookup and not a call into a guest.
//!
//! An answer is filed under the plugin, the version of it that answered, the
//! message and a hash of what the message said when it was asked. A new
//! version of the plugin — an update, a folder plugin's rebuild — and an edit
//! of the message each make a key nothing was filed under, so the plugin is
//! asked again; a settings change forgets the plugin's answers, since a
//! translator's target language is a setting. Anything else is answered from
//! here, and handed to the interface the way a fresh answer is, because the
//! interface keeps fewer decorations than this does and may have let one go.

use std::borrow::Borrow;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::DecorateRequest;

use icebreak_plugins_ui::slots;

/// How many (plugin, message) answers are kept, the least recently asked
/// going first: four screenfuls each for a handful of plugins.
pub(crate) const DECORATE_CACHE: usize = 2048;

/// How long a question stays out before a pass asks it again: an answer that
/// never came — a deadline, a refused tree, a helper that went away — must not
/// leave the row plain for good.
pub(crate) const ASK_AGAIN: Duration = Duration::from_secs(2);

/// Where one answer is filed.
#[derive(Clone, Debug)]
struct Key {
    plugin: Arc<str>,
    message: Arc<str>,
}

trait KeyView {
    fn plugin(&self) -> &str;
    fn message(&self) -> &str;
}

impl KeyView for Key {
    fn plugin(&self) -> &str {
        &self.plugin
    }

    fn message(&self) -> &str {
        &self.message
    }
}

impl KeyView for (&str, &str) {
    fn plugin(&self) -> &str {
        self.0
    }

    fn message(&self) -> &str {
        self.1
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        self.plugin() == other.plugin() && self.message() == other.message()
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.plugin().hash(state);
        self.message().hash(state);
    }
}

impl<'a> PartialEq for dyn KeyView + 'a {
    fn eq(&self, other: &Self) -> bool {
        self.plugin() == other.plugin() && self.message() == other.message()
    }
}

impl<'a> Eq for dyn KeyView + 'a {}

impl<'a> Hash for dyn KeyView + 'a {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.plugin().hash(state);
        self.message().hash(state);
    }
}

impl<'a> Borrow<dyn KeyView + 'a> for Key {
    fn borrow(&self) -> &(dyn KeyView + 'a) {
        self
    }
}

/// One answer, or the question still out.
#[derive(Clone, Debug)]
struct Kept {
    /// The plugin's version and module, hashed: an update is a new key.
    version: u64,
    /// What the message said when it was asked, hashed: an edit is a new key.
    body: u64,
    /// `None` while the plugin hasn't answered yet; `Some(None)` for an answer
    /// that drew nothing, which is kept so it isn't asked again.
    answer: Option<Option<slots::Output>>,
    /// When it was asked.
    asked: Instant,
    /// Monotonic generation matching the newest entry in `order`.
    generation: u64,
}

/// What a pass over the rows on screen should do about one (plugin, row).
#[derive(Debug, PartialEq)]
pub(crate) enum Look {
    /// Nothing is kept for it: ask the plugin.
    Ask,
    /// The plugin was asked and hasn't answered: nothing to do.
    Waiting,
    /// The answer is kept: hand it to the interface again.
    Answered(Option<Box<slots::Output>>),
}

#[derive(Debug, Default)]
pub(crate) struct DecorateCache {
    kept: HashMap<Key, Kept>,
    /// Oldest first; an entry is current only when its generation matches `Kept::generation`.
    order: VecDeque<(Key, u64)>,
    /// Next generation number assigned on lookup.
    next_gen: u64,
    /// How many plugin calls the cache saved, for the measurements.
    pub(crate) hits: u64,
    /// The rows each plugin's last answer drew something on, which an empty
    /// answer has to take back. Kept apart from the answers: a setting change
    /// forgets those, and the interface still shows what they drew.
    drawn: std::collections::HashSet<Key>,
}

/// How many drawn rows are remembered; past it, the oldest are not told
/// apart (they keep what they drew until they are asked about again).
const DRAWN: usize = 4096;

/// A plugin's version key: its manifest version and the module that runs.
pub(crate) fn version_key(version: &str, module: Option<&str>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    version.hash(&mut hasher);
    module.hash(&mut hasher);
    hasher.finish()
}

/// What a row said, as far as a decoration depends on it.
pub(crate) fn body_key(row: &DecorateRequest) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    row.author.hash(&mut hasher);
    row.body.hash(&mut hasher);
    hasher.finish()
}

impl DecorateCache {
    /// What to do about `plugin` and `row`, and the question filed as asked
    /// when the answer is to ask.
    pub(crate) fn look(&mut self, plugin: &PluginId, version: u64, row: &DecorateRequest) -> Look {
        let view = (plugin.as_str(), row.message.as_str());
        let lookup: &dyn KeyView = &view;
        let body = body_key(row);
        let generation = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1);
        let (key, look) = match self.kept.get_mut(lookup) {
            Some(kept)
                if kept.version == version
                    && kept.body == body
                    && (kept.answer.is_some() || kept.asked.elapsed() < ASK_AGAIN) =>
            {
                kept.generation = generation;
                let look = match &kept.answer {
                    None => Look::Waiting,
                    Some(answer) => {
                        self.hits += 1;
                        Look::Answered(answer.clone().map(Box::new))
                    }
                };
                let key = self.kept.get_key_value(lookup).map(|(key, _)| key.clone());
                (key, look)
            }
            Some(kept) => {
                kept.version = version;
                kept.body = body;
                kept.answer = None;
                kept.asked = Instant::now();
                kept.generation = generation;
                let key = self.kept.get_key_value(lookup).map(|(key, _)| key.clone());
                (key, Look::Ask)
            }
            None => {
                let key = Key {
                    plugin: Arc::from(plugin.as_str()),
                    message: Arc::from(row.message.as_str()),
                };
                self.kept.insert(
                    key.clone(),
                    Kept {
                        version,
                        body,
                        answer: None,
                        asked: Instant::now(),
                        generation,
                    },
                );
                (Some(key), Look::Ask)
            }
        };
        if let Some(key) = key {
            self.order.push_back((key, generation));
        }
        self.trim();
        look
    }

    /// Files a plugin's answer about a message it was asked about. An answer
    /// for a question nobody filed — the cache let it go, or a settings change
    /// forgot it — is not kept, and is still drawn.
    pub(crate) fn answered(
        &mut self,
        plugin: &PluginId,
        message: &str,
        answer: Option<slots::Output>,
    ) {
        let view = (plugin.as_str(), message);
        let lookup: &dyn KeyView = &view;
        if let Some(kept) = self.kept.get_mut(lookup) {
            kept.answer = Some(answer);
        }
    }

    /// Notes whether `plugin`'s answer for `message` drew anything, and says
    /// whether it drew there before: an empty answer then takes that back.
    pub(crate) fn drew(&mut self, plugin: &PluginId, message: &str, drawn: bool) -> bool {
        let view = (plugin.as_str(), message);
        let lookup: &dyn KeyView = &view;
        if drawn {
            if self.drawn.contains(lookup) {
                return true;
            }
            if self.drawn.len() >= DRAWN {
                self.drawn.clear();
            }
            self.drawn.insert(Key {
                plugin: Arc::from(plugin.as_str()),
                message: Arc::from(message),
            });
            false
        } else {
            self.drawn.remove(lookup)
        }
    }

    /// Forgets every answer of one plugin: its settings changed, or it went.
    pub(crate) fn forget(&mut self, plugin: &PluginId) {
        let plugin = plugin.as_str();
        self.kept.retain(|key, _| key.plugin() != plugin);
        self.order.retain(|(key, _)| key.plugin() != plugin);
    }

    /// How many answers are kept.
    pub(crate) fn len(&self) -> usize {
        self.kept.len()
    }

    fn trim(&mut self) {
        // Stale queue entries carry an older generation than the map entry;
        // compact in place when the queue grows well past the cache size.
        if self.order.len() > DECORATE_CACHE * 4 {
            let kept = &self.kept;
            self.order.retain(|(key, generation)| {
                kept.get(key)
                    .is_some_and(|entry| entry.generation == *generation)
            });
        }
        while self.kept.len() > DECORATE_CACHE {
            let Some((oldest, generation)) = self.order.pop_front() else {
                break;
            };
            if self
                .kept
                .get(&oldest)
                .is_some_and(|entry| entry.generation == generation)
            {
                self.kept.remove(&oldest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(message: &str, body: &str) -> DecorateRequest {
        DecorateRequest {
            room: "room-1".into(),
            message: message.into(),
            author: "person-1".into(),
            body: body.into(),
            own: false,
            pinned: false,
            stickers: Vec::new(),
            ..Default::default()
        }
    }

    fn plugin() -> PluginId {
        PluginId::parse("dev.local.translate").expect("an id")
    }

    #[test]
    fn a_row_is_asked_once_per_plugin_version_and_text() {
        let mut cache = DecorateCache::default();
        let v1 = version_key("1.0.0", Some("aa"));
        assert_eq!(cache.look(&plugin(), v1, &row("m1", "hola")), Look::Ask);
        assert_eq!(
            cache.look(&plugin(), v1, &row("m1", "hola")),
            Look::Waiting,
            "asked and not answered yet"
        );
        cache.answered(&plugin(), "m1", None);
        assert_eq!(
            cache.look(&plugin(), v1, &row("m1", "hola")),
            Look::Answered(None),
            "an answer of nothing is kept too"
        );
        assert_eq!(cache.hits, 1);
        assert_eq!(
            cache.look(&plugin(), v1, &row("m1", "hola, editado")),
            Look::Ask,
            "an edit asks again"
        );
        cache.answered(&plugin(), "m1", None);
        let v2 = version_key("1.0.1", Some("bb"));
        assert_eq!(
            cache.look(&plugin(), v2, &row("m1", "hola, editado")),
            Look::Ask,
            "a new version asks again"
        );
    }

    #[test]
    fn a_settings_change_forgets_a_plugin_s_answers_and_no_one_else_s() {
        let mut cache = DecorateCache::default();
        let other = PluginId::parse("dev.local.other").expect("an id");
        let v = version_key("1.0.0", None);
        cache.look(&plugin(), v, &row("m1", "a"));
        cache.answered(&plugin(), "m1", None);
        cache.look(&other, v, &row("m1", "a"));
        cache.answered(&other, "m1", None);
        cache.forget(&plugin());
        assert_eq!(cache.look(&plugin(), v, &row("m1", "a")), Look::Ask);
        assert_eq!(cache.look(&other, v, &row("m1", "a")), Look::Answered(None));
    }

    #[test]
    fn the_cache_keeps_at_most_its_size() {
        let mut cache = DecorateCache::default();
        let v = version_key("1.0.0", None);
        for at in 0..DECORATE_CACHE + 100 {
            let message = format!("m{at}");
            cache.look(&plugin(), v, &row(&message, "x"));
            cache.answered(&plugin(), &message, None);
        }
        assert!(cache.len() <= DECORATE_CACHE, "{}", cache.len());
        assert_eq!(
            cache.look(&plugin(), v, &row("m0", "x")),
            Look::Ask,
            "the oldest went first"
        );
    }
}
