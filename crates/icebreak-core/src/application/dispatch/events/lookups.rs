//! The `Event`s for profiles, members, pins, GIFs, stickers, threads and forum posts: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for profiles, members, pins, GIFs, stickers, threads and forum posts. It sends this only the [`Event`]s of this group.
pub(super) trait EventsLookups {
    fn events_lookups(&mut self, event: Event) -> Vec<Effect>;
}

impl EventsLookups for Application {
    fn events_lookups(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::People(PeopleEvent::Profile { user, result }) => {
                return self.show_fetched_profile(user, result.map(|profile| *profile));
            }
            Event::People(PeopleEvent::ActivityFeed(entries)) => {
                return self.show_activity_feed(entries);
            }
            Event::People(PeopleEvent::ActivityFeedDue) => return self.activity_feed_due(),
            Event::People(PeopleEvent::ActivityPeople { room, people }) => {
                self.show_activity_people(room, people);
            }
            Event::People(PeopleEvent::KeptProfile { user, profile }) => {
                return self.show_kept_profile(user, *profile);
            }
            Event::People(PeopleEvent::Wishlist { id, wishlist }) => {
                self.wishlist_loaded(&id, wishlist);
            }
            Event::People(PeopleEvent::ProfileBoard { user, widgets }) => {
                self.profile_board_named(&user, widgets);
            }
            Event::People(PeopleEvent::ProfileRecent { user, recent }) => {
                self.profile_recent_came(&user, recent);
            }
            Event::People(PeopleEvent::ActivityLinks {
                user,
                session,
                application,
                result,
            }) => return self.activity_links_came(&user, &session, &application, result),
            Event::People(PeopleEvent::BadgeLevels { user, badges }) => {
                self.show_badge_levels(&user, badges);
            }
            Event::People(PeopleEvent::ProfileFrame { user, frame }) => {
                self.show_profile_frame(&user, &frame);
            }
            Event::People(PeopleEvent::ProfilePresence {
                user,
                presence,
                activity,
                activities,
            }) => self.show_profile_presence(&user, presence, activity, activities),
            Event::People(PeopleEvent::ProfileEffect(effect)) => {
                // The few of the cards seen lately.
                let profile_effects = &mut self.state.profile_effects;
                profile_effects.retain(|kept| kept.sku != effect.sku);
                profile_effects.push(effect);
                if profile_effects.len() > 8 {
                    profile_effects.remove(0);
                }
            }
            Event::People(PeopleEvent::Members { room, members }) => {
                self.show_members(&room, members, None);
            }
            Event::People(PeopleEvent::MemberRows {
                room,
                members,
                rows,
            }) => self.show_members(&room, Ok(members), Some(rows)),
            Event::People(PeopleEvent::People {
                query,
                discord,
                people,
            }) => {
                if let Some(new_dm) = &mut self.state.new_dm
                    && new_dm.query.trim() == query.trim()
                {
                    if discord {
                        new_dm.discord = people;
                    } else {
                        new_dm.matrix = people;
                    }
                }
            }
            Event::People(PeopleEvent::DmStarted(Ok(room))) => {
                if self.state.new_dm.is_some() || std::mem::take(&mut self.starting_dm) {
                    self.state.new_dm = None;
                    self.pending_open = Some(room);
                }
            }
            Event::People(PeopleEvent::DmStarted(Err(error))) => {
                if let Some(new_dm) = &mut self.state.new_dm {
                    new_dm.starting = false;
                    new_dm.error = Some(error);
                } else if std::mem::take(&mut self.starting_dm) {
                    self.pending_call = false;
                    self.pending_message = None;
                    self.state.notice = Some(error);
                }
            }
            Event::Room(RoomEvent::ThreadOpened { room, result }) => {
                self.thread_opened(room, result);
            }
            Event::Room(RoomEvent::Pins { room, result }) => self.pins_came(room, result),
            Event::Room(RoomEvent::Peeked { room, result }) => self.peeked(room, result),
            Event::Room(RoomEvent::Unreads { room, result }) => self.unreads_came(room, result),
            Event::Room(RoomEvent::Saved(event)) => return self.saved_event(event),
            Event::Room(RoomEvent::RecentMentions { query, result }) => {
                self.recent_mentions_came(query, result);
            }
            Event::Expressions(ExpressionEvent::GifCategories(result)) => {
                self.gif_categories_came(result);
            }
            Event::Expressions(ExpressionEvent::Gifs { query, result }) => {
                self.gifs_came(query, result);
            }
            Event::Expressions(ExpressionEvent::GifSuggestions { query, terms }) => {
                self.gif_suggestions_came(query, terms);
            }
            Event::Expressions(ExpressionEvent::FavoriteGifs(result)) => {
                return self.favorite_gifs_came(result);
            }
            Event::Expressions(ExpressionEvent::KeptFavoriteGifs(favorites)) => {
                self.kept_favorite_gifs_came(favorites);
            }
            Event::Expressions(ExpressionEvent::PlacesUsed(result)) => {
                self.state.places_used.came(result);
            }
            Event::Expressions(ExpressionEvent::DiscordEmojis(emojis)) => {
                let (known, now) = (
                    &mut self.state.discord_mut().emojis,
                    icebreak_text::clock::now_ms(),
                );
                if let Some(favorites) = emojis.favorites {
                    known.favorites = favorites;
                }
                if let Some(used) = emojis.used {
                    known.frequent =
                        icebreak_app_state::state::place_search::rank_emojis(used, now);
                }
                if let Some(reactions) = emojis.reactions {
                    known.reactions =
                        icebreak_app_state::state::place_search::rank_emojis(reactions, now);
                }
                let stickers = &mut self.state.stickers;
                if let Some(favorites) = emojis.sticker_favorites {
                    stickers.discord_favorites = favorites;
                }
                if let Some(used) = emojis.stickers_used {
                    stickers.discord_used = used;
                }
            }
            Event::Expressions(ExpressionEvent::TopEmojis { server, result }) => {
                self.top_emojis_came(server, result);
            }
            Event::Expressions(ExpressionEvent::GifPicture { url, picture }) => {
                self.gif_picture_came(url, picture);
            }
            Event::Expressions(ExpressionEvent::StickerPacks(result)) => {
                return self.sticker_packs_came(result);
            }
            Event::Expressions(ExpressionEvent::KeptStickerPacks(packs)) => {
                return self.kept_sticker_packs_came(packs);
            }
            Event::Expressions(ExpressionEvent::StickerPicture { url, picture }) => {
                self.sticker_picture_came(url, picture);
            }
            Event::Expressions(ExpressionEvent::StickerSent { room, result }) => {
                self.sticker_sent(room, result);
            }
            Event::Room(RoomEvent::Reactors {
                item,
                key,
                after,
                limit,
                result,
                ..
            }) => self.reactors_came(item, key, after, limit, result),
            Event::Room(RoomEvent::Threads {
                room,
                query,
                tags,
                offset,
                result,
                starters,
            }) => return self.threads_came(room, query, tags, offset, result, starters),
            Event::Room(RoomEvent::Posts { room, result }) => return self.posts_came(room, result),
            Event::Room(RoomEvent::ThreadStarted { room, result }) => {
                return self.thread_started(room, result);
            }
            Event::Room(RoomEvent::ForumPosted { room, result }) => {
                return self.forum_posted(room, result);
            }
            Event::Room(RoomEvent::Found {
                place,
                query,
                sort,
                offset,
                result,
            }) => self.found(place, query, sort, offset, result),
            Event::Room(RoomEvent::Topic { room, topic }) => {
                if self.state.selected.as_ref() == Some(&room) {
                    self.state.topic = topic;
                }
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
