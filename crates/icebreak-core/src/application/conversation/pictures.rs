//! Which pictures the window has asked for and which it may let go of: the ones on screen,
//! the ones around them and the emoji in use.

use crate::application::*;
use crate::application::{prelude::*, state::prelude::*};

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
    /// Lets go of the custom emoji pictures in memory, but those the messages
    /// on screen and a short scroll away show, the thread beside and the
    /// topic: the picker that asked for the rest closed, the disk cache keeps
    /// them all, and its next look reads them from there. So an account's
    /// emoji cost memory only while they are looked at. The pictures asked for
    /// are forgotten with them, so a look asks again rather than showing
    /// nothing. One is 16 KB decoded.
    fn unload_emoji_pictures(&mut self) -> Vec<Effect>;
    /// The custom emoji pictures the open picker holds that aren't among
    /// `keep`, the ones near what it shows, nor shown elsewhere, let go of
    /// as it scrolls: an account's emoji cost memory only as far as the picker
    /// asks for ahead, however far it scrolled. Nothing on screen changes, so
    /// nothing is laid out again.
    fn keep_emoji_pictures(&mut self, keep: Vec<String>) -> Vec<Effect>;
    /// Fetches custom emoji pictures to disk once per URL this session, at
    /// startup and when the picker opens. Existing cache entries are read by
    /// the fetcher without a network request; a partially populated cache must
    /// not prevent the rest of the account's emoji from being fetched.
    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn cache_emoji_pictures(&mut self) -> Vec<Effect>;
    fn release_pictures(&mut self, urls: Vec<String>) -> Vec<Effect>;
    /// Keeps a picture that arrived, and once more than [`KEPT_PICTURES`]
    /// have, forgets those off screen, which are asked for again when they
    /// show. So that pictures on screen don't make it go through them each
    /// time one arrives, it waits for twice as many as it kept last. Custom
    /// emoji stay: the emoji picker asks for hundreds at once, and they're
    /// small. They don't count towards when the others go, or the emoji of a
    /// few servers would let thousands of avatars pile up.
    fn keep_picture(&mut self, url: String, picture: Arc<Picture>);
}

trait PicturesHelpers {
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
        (!wanted.is_empty()).then_some(Effect::Backend(Command::Discord(DiscordCommand::Pictures(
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

    #[cfg_attr(
        not(feature = "discord"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "builds with Discord change it"
        )
    )]
    fn cache_emoji_pictures(&mut self) -> Vec<Effect> {
        #[cfg(feature = "discord")]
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
                tracing::info!(pictures = urls.len(), "prefetching custom emoji pictures");
                return vec![Effect::Backend(Command::Discord(
                    DiscordCommand::PrefetchPictures(urls),
                ))];
            }
        }
        Vec::new()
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

    fn keep_picture(&mut self, url: String, picture: Arc<Picture>) {
        let emoji = is_custom_emoji(&url);
        // A card's own large pictures go with it.
        if url.ends_with(chat::EFFECT_PICTURE)
            || chat::is_frame_layer(&url)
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
        let aside = self
            .state
            .aside
            .as_ref()
            .map(|aside| aside.messages.as_slice());
        // Of a timeline, the rows on screen and those a short scroll away:
        // one that follows a busy channel can hold thousands, each with
        // someone else's avatar.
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
        // The viewer releases its enlarged avatar as soon as it closes.
        let kept = |url: &String| {
            shown.contains(url) || is_custom_emoji(url) || url.ends_with(chat::VIEW_AVATAR)
        };
        self.state.pictures.retain(|url, _| kept(url));
        let pictures = &self.state.pictures;
        self.requested_pictures
            .retain(|url| kept(url) || pictures.contains_key(url));
        self.pictures_kept = self.state.pictures.len() - self.emoji_pictures;
    }
}

impl PicturesHelpers for Application {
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
        self.effect_pictures.retain(|url| {
            let shown = views().any(|view| {
                let profile = &view.profile;
                let banner = state.cosmetics.background(profile.banner.as_deref());
                banner == Some(url.as_str())
                    || (url.contains(".gif?")
                        && banner.and_then(chat::moving_banner).as_ref() == Some(url))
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
            let shared = state
                .account_profile
                .as_ref()
                .and_then(|profile| profile.banner.as_ref())
                == Some(url)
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
            .collect();
        let kept = |url: &String| {
            !is_custom_emoji(url) || shown.contains(url.as_str()) || keep.contains(url)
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
            .filter(|url| is_custom_emoji(url))
            .count();
        (self.state.pictures.len() != before, called_off)
    }

    fn call_off_pictures(urls: Vec<String>) -> Vec<Effect> {
        if urls.is_empty() {
            return Vec::new();
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::CancelPictures(urls),
        ))]
    }
}

/// Where the messages on screen are in `timeline`: from the first to the
/// last of `visible`, the items the timeline said show; none before it said,
/// or once they've gone.
pub(super) fn visible_range(
    timeline: &[Arc<ChatMessage>],
    visible: &[String],
) -> Option<std::ops::RangeInclusive<usize>> {
    let (first, last) = visible.first().zip(visible.last())?;
    let first = timeline.iter().position(|message| &message.item == first)?;
    let last = timeline.iter().position(|message| &message.item == last)?;
    (first <= last).then_some(first..=last)
}

/// The server icons and avatars on screen: the rail, the first DMs listed,
/// the people in the listed voice channels, the call, `timeline` and the
/// member list, profiles and people to start a DM with, with the server tags
/// and role icons by their names. Without `list_avatars`, it leaves out
/// those the UI's virtualized rows ask for; without `rooms`, the people in
/// the rooms in scope, which take going through every room.
fn pictures_on_screen<'a>(
    state: &'a AppState,
    timeline: &'a [Arc<ChatMessage>],
    list_avatars: bool,
    rooms: bool,
) -> impl Iterator<Item = &'a str> {
    let cosmetics = state.cosmetics;
    state
        .servers
        .iter()
        .filter(move |_| list_avatars)
        .filter_map(|server| server.icon.as_deref())
        .chain(state.account_avatar.as_deref())
        // The accounts the switcher lists.
        .chain(
            state
                .discord_accounts
                .iter()
                .filter_map(|account| account.avatar.as_deref()),
        )
        .chain(cosmetics.decoration(state.account_decoration.as_deref()))
        .chain(
            state
                .account_profile
                .iter()
                .filter_map(move |profile| cosmetics.background(profile.banner.as_deref())),
        )
        .chain(
            state
                .account_nameplate
                .as_ref()
                .filter(|_| !state.hide_nameplates)
                .map(|plate| &*plate.picture),
        )
        .chain(
            list_avatars
                .then(|| state.scoped_rooms())
                .into_iter()
                .flatten()
                .flat_map(move |room| {
                    let group = room.group_avatars.as_ref();
                    [
                        room.avatar.as_deref(),
                        group.map(|pair| pair[0].avatar.as_str()),
                        group.map(|pair| pair[1].avatar.as_str()),
                        cosmetics.decoration(room.decoration.as_deref()),
                        tag_badge(cosmetics, &room.tag),
                    ]
                })
                .flatten()
                .take(LISTED_PICTURES),
        )
        .chain(state.selected_room().into_iter().flat_map(|room| {
            room.avatar.as_deref().into_iter().chain(
                room.group_avatars
                    .iter()
                    .flatten()
                    .map(|member| member.avatar.as_str()),
            )
        }))
        // A DM's row shows its nameplate only selected or under the pointer.
        .chain(
            state
                .selected_room()
                .filter(|_| !state.hide_nameplates)
                .and_then(|room| room.nameplate.as_ref())
                .map(|plate| &*plate.picture),
        )
        .chain(
            state
                .friend_requests
                .iter()
                .filter(move |_| list_avatars)
                .filter(|_| state.navigation == Navigation::DirectMessages)
                .filter_map(|request| request.avatar.as_deref()),
        )
        .chain(
            state
                .friends
                .iter()
                .filter(move |_| list_avatars)
                .filter(|_| state.dm_screen == Some(DmScreen::Friends))
                .flat_map(move |friend| {
                    [
                        friend.avatar.as_deref(),
                        cosmetics.decoration(friend.decoration.as_deref()),
                    ]
                })
                .flatten(),
        )
        .chain(state.server_settings.iter().flat_map(|settings| {
            let (first, second) = match &settings.page {
                Some(server_settings::Page::Profile(page)) => (page.original.icon.as_deref(), None),
                Some(server_settings::Page::BoostPerks(page)) => (
                    page.original.banner.as_deref(),
                    page.original.splash.as_deref(),
                ),
                Some(
                    server_settings::Page::Engagement(_)
                    | server_settings::Page::Emoji(_)
                    | server_settings::Page::Stickers(_)
                    | server_settings::Page::Soundboard(_)
                    | server_settings::Page::Members(_)
                    | server_settings::Page::Roles(_)
                    | server_settings::Page::Invites(_)
                    | server_settings::Page::Safety(_)
                    | server_settings::Page::AuditLog(_)
                    | server_settings::Page::Bans(_)
                    | server_settings::Page::Integrations(_)
                    | server_settings::Page::Template(_),
                )
                | None => (None, None),
            };
            // The page of Bans shown.
            let banned = match &settings.page {
                Some(server_settings::Page::Bans(page)) => page.on_page(),
                _ => vec![],
            }
            .into_iter()
            .map(|ban| ban.user.avatar.as_str());
            // The page of Members shown, and Invites' inviters.
            let listed = match &settings.page {
                Some(server_settings::Page::Members(page)) => page.on_page(),
                _ => &[],
            }
            .iter()
            .map(|member| member.person.avatar.as_str());
            let inviters = match &settings.page {
                Some(server_settings::Page::Invites(page)) => page.invites.as_slice(),
                _ => &[],
            }
            .iter()
            .filter_map(|invite| invite.inviter.as_ref())
            .map(|inviter| inviter.avatar.as_str());
            // Audit Log's moderators, beside its rows and in its user
            // filter.
            let logged = match &settings.page {
                Some(server_settings::Page::AuditLog(page)) => Some(page),
                _ => None,
            };
            let moderators = logged
                .into_iter()
                .flat_map(|page| page.actors.iter().map(|(_, user)| user.avatar.as_str()))
                .filter(|avatar| !avatar.is_empty());
            // Emoji and their uploaders; stickers and theirs.
            let emojis = match &settings.page {
                Some(server_settings::Page::Emoji(page)) => page.emojis.as_slice(),
                _ => &[],
            }
            .iter()
            .flat_map(|emoji| {
                let uploader = emoji.user.as_ref().map(|user| user.avatar.as_str());
                [Some(emoji.picture.as_str()), uploader]
            })
            .flatten()
            .filter(|url| !url.is_empty());
            let stickers = match &settings.page {
                Some(server_settings::Page::Stickers(page)) => page.stickers.as_slice(),
                _ => &[],
            }
            .iter()
            .flat_map(|sticker| {
                let uploader = sticker.user.as_ref().map(|user| user.avatar.as_str());
                [sticker.picture.as_deref(), uploader]
            })
            .flatten()
            .filter(|url| !url.is_empty());
            // Roles' icons, the open role's members and Add Members' finds.
            let roles = match &settings.page {
                Some(server_settings::Page::Roles(page)) => Some(page),
                _ => None,
            };
            let icons = roles
                .into_iter()
                .flat_map(|page| page.original.roles.iter())
                .filter_map(|role| role.icon.as_deref());
            let members = roles
                .into_iter()
                .flat_map(|page| page.shown_members())
                .map(|member| member.avatar.as_str());
            let found = roles
                .into_iter()
                .flat_map(|page| page.adding.iter())
                .flat_map(|adding| adding.found.iter().chain(&adding.chosen))
                .map(|member| member.avatar.as_str());
            first
                .into_iter()
                .chain(second)
                .chain(icons)
                .chain(emojis)
                .chain(stickers)
                .chain(members)
                .chain(found)
                .chain(banned)
                .chain(listed)
                .chain(inviters)
                .chain(moderators)
        }))
        .chain(state.profile_editor.iter().flat_map(move |editor| {
            // The profile's pictures and its fallback's, which show where
            // the profile's are reset.
            editor.profile.iter().flat_map(move |profile| {
                [&profile.avatar, &profile.fallback.avatar]
                    .into_iter()
                    .chain(cosmetics.background(Some(&profile.banner)))
                    .chain(cosmetics.background(Some(&profile.fallback.banner)))
                    .filter_map(Option::as_deref)
            })
        }))
        .chain(
            state
                .profile
                .iter()
                .chain(&state.panel_profile)
                .flat_map(move |view| {
                    let profile = &view.profile;
                    let effect = cosmetics.effect(profile.effect.as_deref()).and_then(|sku| {
                        state
                            .profile_effects
                            .iter()
                            .find(|effect| effect.sku == sku)
                    });
                    [&profile.avatar]
                        .into_iter()
                        .chain(cosmetics.background(Some(&profile.banner)))
                        .chain(
                            profile
                                .servers
                                .iter()
                                .flat_map(|server| [&server.icon, &server.banner]),
                        )
                        .chain(profile.friends.iter().map(|friend| &friend.avatar))
                        .filter_map(Option::as_deref)
                        .chain(cosmetics.decoration(profile.decoration.as_deref()))
                        .chain(tag_badge(cosmetics, &profile.tag))
                        .chain(
                            cosmetics
                                .frame(Some(&profile.frame))
                                .into_iter()
                                .flat_map(|frame| frame.iter().map(|layer| layer.src.as_str())),
                        )
                        .chain(profile.bio_emoji.iter().map(|emoji| emoji.picture.as_str()))
                        // Its layers are asked for when it first plays.
                        .chain(effect.into_iter().flat_map(move |effect| {
                            effect.still.as_deref().into_iter().chain(
                                effect
                                    .layers
                                    .iter()
                                    .filter(move |_| list_avatars)
                                    .map(|layer| layer.src.as_str()),
                            )
                        }))
                        .chain(
                            cosmetics
                                .badges(&profile.badges)
                                .into_iter()
                                .flatten()
                                .flat_map(|badge| {
                                    std::iter::once(badge.icon.as_str()).chain(
                                        badge.level.iter().map(|level| level.picture.as_str()),
                                    )
                                }),
                        )
                }),
        )
        .chain(
            rooms
                .then(|| state.scoped_rooms())
                .into_iter()
                .flatten()
                .flat_map(|room| &room.people)
                .filter_map(|person| person.avatar.as_deref()),
        )
        .chain(
            state
                .voice
                .participants
                .iter()
                .filter_map(|person| person.avatar.as_deref()),
        )
        .chain(
            timeline
                .iter()
                .filter(move |_| list_avatars)
                .flat_map(move |message| {
                    let reply = message
                        .reply
                        .as_ref()
                        .and_then(|reply| reply.avatar.as_deref());
                    let used = message
                        .used
                        .as_ref()
                        .and_then(|used| used.avatar.as_deref());
                    message
                        .avatar
                        .as_deref()
                        .into_iter()
                        .chain(cosmetics.decoration(message.decoration.as_deref()))
                        .chain(reply)
                        .chain(used)
                        .chain(tag_badge(cosmetics, &message.tag))
                })
                .chain(
                    timeline.iter().flat_map(|message| {
                        message.all_emoji().map(|emoji| emoji.picture.as_str())
                    }),
                ),
        )
        .chain(
            state
                .members
                .iter()
                .filter(move |_| list_avatars)
                .flatten()
                .flat_map(|members| members.iter())
                .chain(&state.found_members)
                .chain(
                    state
                        .role
                        .iter()
                        .filter(move |_| list_avatars)
                        .flat_map(|role| role.members.iter().flatten()),
                )
                .flat_map(move |member| {
                    [
                        member.avatar.as_deref(),
                        cosmetics.decoration(member.decoration.as_deref()),
                        member
                            .nameplate
                            .as_ref()
                            .filter(|_| !state.hide_nameplates)
                            .map(|plate| &*plate.picture),
                        member.group_icon.as_deref(),
                        member.role_icon.as_deref(),
                        tag_badge(cosmetics, &member.tag),
                    ]
                    .into_iter()
                    .flatten()
                }),
        )
        .chain(
            state
                .new_dm
                .iter()
                .flat_map(NewDm::people)
                .filter_map(|person| person.avatar.as_deref()),
        )
}

/// Discord's CDN keeps custom emoji under /emojis/.
fn is_custom_emoji(url: &str) -> bool {
    url.contains("/emojis/")
}

/// The address of the picture of a server tag's badge.
fn tag_badge(cosmetics: Cosmetics, tag: &Option<chat::ServerTag>) -> Option<&str> {
    cosmetics.tag(tag.as_ref())?.badge.as_deref()
}
