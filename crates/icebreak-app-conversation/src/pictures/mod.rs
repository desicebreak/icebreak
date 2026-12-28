//! Which pictures the window has asked for and which it may let go of: the ones on screen,
//! the ones around them and the emoji in use.

use crate::prelude::*;
use icebreak_app_state::state::prelude::*;
use icebreak_model::chat::{
    EFFECT_PICTURE, HOLDS_EXPRESSIONS, VIEW_AVATAR, is_frame_layer, moving_banner,
};

mod on_screen;

use on_screen::*;

pub(crate) use on_screen::{tag_badge, visible_range};
/// How many of the latest statuses' emoji stay in memory: more than fit on
/// screen, 16 KB each.
const STATUS_EMOJI: usize = 128;
/// The most custom emoji the picker holds decoded, 6 KB each once packed, and
/// the most stickers, 12 KB each: more than all but a few accounts have. The rest are
/// read from the disk as they come near.
const WARM_EMOJI: usize = 6000;
const WARM_STICKERS: usize = 2500;

/// What the window asks of this area.
pub trait PicturesQueries {
    /// Whether the picture at `url` was asked for and hasn't been let go
    /// of: a UI asks only for what this says no to, and what came and went
    /// since is asked for again as it shows.
    fn picture_requested(&self, url: &str) -> bool;
}

#[doc(hidden)]
pub trait PicturesActions {
    /// Asks for the server icons and avatars on screen that weren't asked
    /// for before; see [`pictures_on_screen`]. The timeline, which can hold
    /// thousands of messages, and the rooms in scope, which can be thousands
    /// of channels, are gone through only when they changed: this runs on
    /// every event.
    fn request_pictures(&mut self) -> Option<Effect>;
    /// Lets go of the custom emoji and stickers in memory, but those held warm,
    /// and those the messages on screen and a short scroll away show, the
    /// thread beside and the topic: the picker that asked for the rest closed,
    /// the disk cache keeps them all, and its next look reads them from there.
    /// The pictures asked for are forgotten with them, so a look asks again
    /// rather than showing nothing.
    fn unload_emoji_pictures(&mut self) -> Vec<Effect>;
    /// The emoji and stickers the open picker holds that aren't warm, among
    /// `keep`, the ones near what it shows, nor shown elsewhere, let go of
    /// as it scrolls. Nothing on screen changes, so nothing is laid out again.
    fn keep_emoji_pictures(&mut self, keep: Vec<String>) -> Vec<Effect>;
    /// Warms the custom emoji once per URL this session, at startup and when
    /// the picker opens. A partially populated cache must not prevent the rest
    /// of the account's emoji from being fetched.
    fn cache_emoji_pictures(&mut self) -> Vec<Effect>;
    /// A picker opens: what memory running short let go of is warmed again.
    fn warm_again(&mut self);
    /// Has the pickers' pictures at `urls`, emoji or stickers, ready before
    /// anyone looks: on disk, and on a desktop decoded and held as well, up to
    /// [`WARM_EMOJI`] and [`WARM_STICKERS`]. They load behind every picture
    /// something shows.
    fn warm_pictures(&mut self, urls: Vec<String>) -> Vec<Effect>;
    /// Keeps the picture of an emoji a status on screen starts with: rows
    /// ask for it as they show, not again when it goes.
    fn status_emoji_shown(&mut self, url: &str);
    fn release_pictures(&mut self, urls: Vec<String>) -> Vec<Effect>;
    /// Lets go of every decoded picture but those on screen, a short scroll
    /// from it, or in `held`, which the window's view still has: for a
    /// machine short of memory. Each is asked for again as it shows, and
    /// read from the disk cache. Nothing on its way is called off.
    fn release_unshown_pictures(&mut self, held: Vec<String>);
    /// Keeps a picture that arrived, and once more than [`KEPT_PICTURES`]
    /// have, forgets those off screen, which are asked for again when they
    /// show. So that pictures on screen don't make it go through them each
    /// time one arrives, it waits for twice as many as it kept last. Custom
    /// emoji and stickers stay: the pickers ask for hundreds at once, and
    /// they're small. They don't count towards when the others go, or the emoji of a
    /// few servers would let thousands of avatars pile up.
    fn keep_picture(&mut self, url: String, picture: Arc<Picture>);
}

trait PicturesHelpers {
    /// The pictures on screen: the rail, lists and panels, and of a
    /// timeline the rows on screen and those a short scroll away, since one
    /// that follows a busy channel can hold thousands, each with someone
    /// else's avatar.
    fn shown_pictures(&self) -> HashSet<String>;
    /// Track the card's still banner from the request onwards, so a late
    /// download can't put it back after the card closes. Server banners use
    /// the same CDN path, but have their own lifetime.
    fn let_go_of_effect_pictures(&mut self);
    /// Lets go of the custom emoji pictures but `keep` and those shown
    /// elsewhere; see [`Application::unload_emoji_pictures`]. Says whether
    /// any went, and gives the ones asked for that hadn't come.
    fn unload_emoji_pictures_but(&mut self, keep: &HashSet<String>) -> (bool, Vec<String>);
    /// Calls off the downloads of `urls`, which nothing will show.
    fn call_off_pictures(urls: Vec<String>) -> Vec<Effect>;
}

impl PicturesQueries for Application {
    fn picture_requested(&self, url: &str) -> bool {
        self.requested_pictures.contains(url)
    }
}

impl PicturesActions for Application {
    fn request_pictures(&mut self) -> Option<Effect> {
        self.let_go_of_effect_pictures();
        let state = &self.state;
        let rooms_changed =
            !self
                .pictured_rooms
                .as_ref()
                .is_some_and(|(changes, navigation, selected)| {
                    *changes == state.list_changes
                        && *navigation == state.navigation
                        && *selected == state.selected
                });
        let timeline = if Arc::ptr_eq(&self.pictured_timeline, &state.messages) {
            &[][..]
        } else {
            visible_range(&state.messages, &self.visible_messages)
                .map_or(&[][..], |range| &state.messages[range])
        };
        let mut wanted = Vec::new();
        // Virtualized UI rows request their own avatars; this covers profiles,
        // calls and the custom emoji in nearby messages.
        for url in pictures_on_screen(state, timeline, false, rooms_changed) {
            if !self.requested_pictures.contains(url) {
                self.requested_pictures.insert(url.to_owned());
                wanted.push(url.to_owned());
            }
        }
        self.pictured_timeline = self.state.messages.clone();
        if rooms_changed {
            self.pictured_rooms = Some((
                self.state.list_changes,
                self.state.navigation.clone(),
                self.state.selected.clone(),
            ));
        }
        // The thread beside is short, and shows its custom emoji whole.
        if let Some(aside) = &self.state.aside
            && self.pictured_aside.as_ptr() != Arc::as_ptr(&aside.messages)
        {
            for url in pictures_on_screen(state, &aside.messages, false, false) {
                if !self.requested_pictures.contains(url) {
                    self.requested_pictures.insert(url.to_owned());
                    wanted.push(url.to_owned());
                }
            }
            self.pictured_aside = Arc::downgrade(&aside.messages);
        }
        (!wanted.is_empty()).then_some(Effect::Backend(Command::Media(MediaCommand::Pictures(
            wanted,
        ))))
    }

    fn unload_emoji_pictures(&mut self) -> Vec<Effect> {
        let (went, called_off) = self.unload_emoji_pictures_but(&HashSet::new());
        if went {
            self.state.picture_changes += 1;
        }
        Self::call_off_pictures(called_off)
    }

    fn keep_emoji_pictures(&mut self, keep: Vec<String>) -> Vec<Effect> {
        let keep: HashSet<String> = keep.into_iter().collect();
        let (_, called_off) = self.unload_emoji_pictures_but(&keep);
        Self::call_off_pictures(called_off)
    }

    fn cache_emoji_pictures(&mut self) -> Vec<Effect> {
        {
            if self.emoji_cache_current {
                return Vec::new();
            }
            self.emoji_cache_current = true;
            let urls: Vec<String> = self
                .emoji_sets()
                .into_iter()
                .flat_map(|set| set.emoji)
                .map(|emoji| emoji.picture)
                .filter(|url| !url.is_empty() && self.emoji_prefetched.insert(url.clone()))
                .collect();
            if !urls.is_empty() {
                tracing::debug!(pictures = urls.len(), "prefetching custom emoji pictures");
            }
            self.warm_pictures(urls)
        }
    }

    fn warm_again(&mut self) {
        if std::mem::take(&mut self.warm_let_go) {
            self.emoji_prefetched.clear();
            self.emoji_cache_current = false;
            self.state.stickers.prefetched.clear();
            self.state.stickers.prefetched_servers.clear();
        }
    }

    fn warm_pictures(&mut self, urls: Vec<String>) -> Vec<Effect> {
        let mut stickers = self
            .warm_pictures
            .iter()
            .filter(|url| is_sticker(url))
            .count();
        let mut emoji = self.warm_pictures.len() - stickers;
        let (mut decode, mut disk) = (Vec::new(), Vec::new());
        for url in urls {
            if url.is_empty() || self.warm_pictures.contains(&url) {
                continue;
            }
            let (held, most) = if is_sticker(&url) {
                (&mut stickers, WARM_STICKERS)
            } else {
                (&mut emoji, WARM_EMOJI)
            };
            if !HOLDS_EXPRESSIONS || *held >= most {
                disk.push(url);
                continue;
            }
            *held += 1;
            if !self.state.pictures.contains_key(&url) {
                decode.push(url.clone());
            }
            self.warm_pictures.insert(url);
        }
        [
            (!decode.is_empty()).then_some(MediaCommand::WarmPictures(decode)),
            (!disk.is_empty()).then_some(MediaCommand::PrefetchPictures(disk)),
        ]
        .into_iter()
        .flatten()
        .map(|command| Effect::Backend(Command::Media(command)))
        .collect()
    }

    fn status_emoji_shown(&mut self, url: &str) {
        let shown = &mut self.status_emoji;
        if let Some(at) = shown.iter().position(|known| known == url) {
            shown.remove(at);
        } else if shown.len() == STATUS_EMOJI {
            shown.pop_front();
        }
        shown.push_back(url.to_owned());
    }

    fn release_pictures(&mut self, mut urls: Vec<String>) -> Vec<Effect> {
        let before = self.state.pictures.len();
        urls.retain(|url| {
            let requested = self.requested_pictures.remove(url);
            self.state.pictures.remove(url).is_none() && requested
        });
        self.state.picture_changes += u64::from(self.state.pictures.len() != before);
        Self::call_off_pictures(urls)
    }

    fn release_unshown_pictures(&mut self, held: Vec<String>) {
        // The next picker opened warms them again, not the next event.
        self.warm_let_go |= !std::mem::take(&mut self.warm_pictures).is_empty();
        self.images_ahead.let_go();
        if !self.state.gifs.open {
            self.state.gifs.pictures = HashMap::new();
            self.state.gifs.held = false;
        }
        let mut shown = self.shown_pictures();
        shown.extend(held);
        // The topic's emoji, and the reactions a message's menu offers,
        // which draw their pictures without asking for them.
        let frequent = self.frequent_reactions(4);
        let ids = frequent
            .iter()
            .filter_map(|key| key.rsplit_once(':').map(|(_, id)| id))
            .collect();
        shown.extend(
            self.emoji_by_id(&ids)
                .into_iter()
                .map(|emoji| emoji.picture),
        );
        let topic = self.state.topic.iter().flat_map(|topic| &topic.emoji);
        shown.extend(topic.map(|emoji| emoji.picture.clone()));
        let mut gone = HashSet::new();
        self.state.pictures.retain(|url, _| {
            let kept = shown.contains(url) || url.ends_with(VIEW_AVATAR);
            if !kept {
                gone.insert(url.clone());
            }
            kept
        });
        if gone.is_empty() {
            return;
        }
        self.requested_pictures.retain(|url| !gone.contains(url));
        self.emoji_pictures = self
            .state
            .pictures
            .keys()
            .filter(|url| is_expression(url))
            .count();
        self.pictures_kept = self.state.pictures.len() - self.emoji_pictures;
        self.state.picture_changes += 1;
    }

    fn keep_picture(&mut self, url: String, picture: Arc<Picture>) {
        let emoji = is_expression(&url);
        // A card's own large pictures go with it.
        if url.ends_with(EFFECT_PICTURE)
            || is_frame_layer(&url)
            || (url.contains("/banners/") && url.contains(".gif?"))
        {
            self.effect_pictures.push(url.clone());
        }
        if self.state.pictures.insert(url, picture).is_none() && emoji {
            self.emoji_pictures += 1;
        }
        self.state.picture_changes += 1;
        let others = self.state.pictures.len() - self.emoji_pictures;
        if others <= KEPT_PICTURES.max(2 * self.pictures_kept) {
            return;
        }
        let shown = self.shown_pictures();
        // The viewer releases its enlarged avatar as soon as it closes.
        let kept =
            |url: &String| shown.contains(url) || is_expression(url) || url.ends_with(VIEW_AVATAR);
        self.state.pictures.retain(|url, _| kept(url));
        let pictures = &self.state.pictures;
        self.requested_pictures
            .retain(|url| kept(url) || pictures.contains_key(url));
        self.pictures_kept = self.state.pictures.len() - self.emoji_pictures;
    }
}

impl PicturesHelpers for Application {
    fn shown_pictures(&self) -> HashSet<String> {
        let aside = self
            .state
            .aside
            .as_ref()
            .map(|aside| aside.messages.as_slice());
        let messages = &self.state.messages;
        let timeline =
            visible_range(messages, &self.visible_messages).map_or(&messages[..], |range| {
                let start = range.start().saturating_sub(PICTURED_AROUND);
                &messages[start..(range.end() + 1 + PICTURED_AROUND).min(messages.len())]
            });
        let shown: HashSet<String> = pictures_on_screen(&self.state, timeline, true, true)
            .chain(
                aside
                    .into_iter()
                    .flat_map(|aside| pictures_on_screen(&self.state, aside, true, false)),
            )
            .map(str::to_owned)
            // The conversation on its way waits for its pictures.
            .chain(
                self.state
                    .opening
                    .iter()
                    .flat_map(|opening| opening.pictures().iter().cloned()),
            )
            .chain(self.status_emoji.iter().cloned())
            .collect();
        // What plugins draw (an avatar in a row over the account, an icon on a
        // chip) is on screen too: let go, its picture went back to its letter
        // until something else made the window ask again.
        #[cfg(feature = "plugins")]
        let shown = {
            let mut shown = shown;
            if let Some(slots) = self.state.plugin_slots.as_deref() {
                shown.extend(slots.discord_pictures());
            }
            shown
        };
        shown
    }

    fn let_go_of_effect_pictures(&mut self) {
        let state = &mut self.state;
        let views = || state.profile.iter().chain(&state.panel_profile);
        let banners = || {
            views().filter_map(|view| state.cosmetics.background(view.profile.banner.as_deref()))
        };
        for banner in banners() {
            if !self.effect_pictures.iter().any(|url| url == banner) {
                self.effect_pictures.push(banner.to_owned());
            }
        }
        if self.effect_pictures.is_empty() {
            return;
        }
        let before = state.pictures.len();
        let own = state
            .accounts
            .iter()
            .find(|account| account.network == Network::Discord)
            .and_then(|account| account.profile.as_deref());
        self.effect_pictures.retain(|url| {
            let shown = views().any(|view| {
                let profile = &view.profile;
                let banner = state.cosmetics.background(profile.banner.as_deref());
                banner == Some(url.as_str())
                    || (url.contains(".gif?")
                        && banner.and_then(moving_banner).as_ref() == Some(url))
                    || profile.frame.iter().any(|layer| layer.src == *url)
                    || profile
                        .effect
                        .as_deref()
                        .and_then(|sku| {
                            state
                                .profile_effects
                                .iter()
                                .find(|effect| effect.sku == sku)
                        })
                        .is_some_and(|effect| effect.pictures().any(|src| src == url))
            });
            if shown {
                return true;
            }
            // The account and its editor may still show the same banner.
            let shared = own.as_ref().and_then(|profile| profile.banner.as_ref()) == Some(url)
                || state
                    .profile_editor
                    .as_ref()
                    .and_then(|editor| editor.profile.as_ref())
                    .is_some_and(|profile| {
                        profile.banner.as_ref() == Some(url)
                            || profile.fallback.banner.as_ref() == Some(url)
                    });
            if !shared {
                state.pictures.remove(url);
                self.requested_pictures.remove(url);
            }
            false
        });
        if self.state.pictures.len() != before {
            self.state.picture_changes += 1;
        }
    }

    fn unload_emoji_pictures_but(&mut self, keep: &HashSet<String>) -> (bool, Vec<String>) {
        let messages = &self.state.messages;
        let timeline =
            visible_range(messages, &self.visible_messages).map_or(&messages[..], |range| {
                let start = range.start().saturating_sub(PICTURED_AROUND);
                &messages[start..(range.end() + 1 + PICTURED_AROUND).min(messages.len())]
            });
        let aside = self
            .state
            .aside
            .as_ref()
            .map_or(&[][..], |aside| aside.messages.as_slice());
        // The reactions a message's hover bar and menu offer, which draw
        // their pictures too.
        let frequent = self.frequent_reactions(4);
        let frequent: Vec<String> = self
            .emoji_by_id(
                &frequent
                    .iter()
                    .filter_map(|key| key.rsplit_once(':').map(|(_, id)| id))
                    .collect(),
            )
            .into_iter()
            .map(|emoji| emoji.picture)
            .collect();
        let shown: HashSet<&str> = timeline
            .iter()
            .chain(aside)
            .flat_map(|message| message.all_emoji())
            .chain(self.state.topic.iter().flat_map(|topic| &topic.emoji))
            .map(|emoji| emoji.picture.as_str())
            .chain(frequent.iter().map(String::as_str))
            .chain(self.status_emoji.iter().map(String::as_str))
            .collect();
        let warm = &self.warm_pictures;
        let kept = |url: &String| {
            !is_expression(url)
                || shown.contains(url.as_str())
                || keep.contains(url)
                || warm.contains(url)
        };
        let before = self.state.pictures.len();
        self.state.pictures.retain(|url, _| kept(url));
        // Those asked for and not come are called off, and not kept if they
        // come all the same: nothing will show them.
        let pictures = &self.state.pictures;
        let called_off: Vec<String> = self
            .requested_pictures
            .iter()
            .filter(|url| !kept(url) && !pictures.contains_key(*url))
            .cloned()
            .collect();
        self.requested_pictures.retain(|url| kept(url));
        self.emoji_pictures = self
            .state
            .pictures
            .keys()
            .filter(|url| is_expression(url))
            .count();
        (self.state.pictures.len() != before, called_off)
    }

    fn call_off_pictures(urls: Vec<String>) -> Vec<Effect> {
        if urls.is_empty() {
            return Vec::new();
        }
        vec![Effect::Backend(Command::Media(
            MediaCommand::CancelPictures(urls),
        ))]
    }
}
