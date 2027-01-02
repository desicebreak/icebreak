//! Decoded straight RGBA lives with the core's picture, packed when it's held
//! for a picker. Rune gets a stable handle on first display, shared by every
//! row showing that picture ([`shared`]).

use icebreak_app_account::prelude::*;
use std::{collections::HashMap, ops::Range, sync::Arc};

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::Picture;
use rune::{El, SurfaceFit, Tx, el};

use crate::{lists::Row, window::Window};

mod player;
mod playing;
mod reel;
mod shared;

pub use player::{frame_shown, has_active, moving, play, ready, tick, wake};
pub use playing::{Kind, plays, set_playing};
pub(crate) use playing::{Moving, set_moving};
pub(crate) use shared::Shared;
pub use shared::{install, let_go_of_unpacked};

/// Whether the clock has anything to do: a picture moves, or which ones do
/// changed.
pub fn ticks() -> bool {
    has_active() || playing::changed()
}

pub fn image(picture: &Picture) -> Option<El> {
    image_fit(picture, SurfaceFit::Fit)
}

/// A picture of `kind`, fitted inside its box.
pub fn image_as(picture: &Picture, kind: Kind) -> Option<El> {
    image_kind(picture, SurfaceFit::Fit, kind)
}

/// A picture that isn't a GIF, sticker or emoji: an avatar, a banner, a
/// server's icon.
pub fn image_fit(picture: &Picture, fit: SurfaceFit) -> Option<El> {
    image_kind(picture, fit, Kind::Other)
}

/// A picture of `kind`, which holds its first frame while Settings has that
/// kind's animation off, or "Play animations" has it still.
pub fn image_kind(picture: &Picture, fit: SurfaceFit, kind: Kind) -> Option<El> {
    moving_or_still(picture, fit, kind, false)
}

/// A picture of `kind` in a list that says with [`play`] which of its
/// pictures are in view: it moves only while it's one of them.
pub fn image_in_list(picture: &Picture, fit: SurfaceFit, kind: Kind) -> Option<El> {
    moving_or_still(picture, fit, kind, true)
}

fn moving_or_still(picture: &Picture, fit: SurfaceFit, kind: Kind, listed: bool) -> Option<El> {
    let animated = picture
        .animation
        .as_ref()
        .is_some_and(|anim| anim.delays.len() > 1);
    if !animated || !plays(kind) {
        return still(picture, fit);
    }
    let id = picture.rgba.buffer::<Shared>()?.id;
    let drawn = player::drawn(picture, fit, listed).or_else(|| still(picture, fit))?;
    Some(playing::follow_pointer(drawn, id))
}

/// A picture that doesn't move, an animation's first frame: what a list draws
/// off screen, where decoding frames would be for nobody.
pub fn still(picture: &Picture, fit: SurfaceFit) -> Option<El> {
    let source = picture.rgba.buffer::<Shared>()?;
    Some(el().pixels_fit(&source.handle(picture), fit))
}

/// Whether the window's view holds `picture`: an element draws it, on screen
/// or in the rows kept around the screen's, or it's animating. Rune clones a
/// picture's handle into the element that draws it.
fn held(picture: &Picture) -> bool {
    let Some(shared) = picture.rgba.buffer::<Shared>() else {
        return false;
    };
    player::tracks(shared.id) || shared.drawn()
}

/// A stamp identifying the pixel source `picture` is drawn from as one of
/// `kind`, and whether it moves. Its frames change without it: they're put
/// into the handle that an element holds already. Zero when `picture` has no
/// Rune [`Shared`] pixel buffer yet.
pub(crate) fn picture_stamp(picture: &Picture, kind: Kind) -> u64 {
    let Some(shared) = picture.rgba.buffer::<Shared>() else {
        return 0;
    };
    if plays(kind) {
        player::stamp(picture, shared.id).rotate_left(3) ^ playing::stamp(shared.id)
    } else {
        shared.id << 1
    }
}

impl Window {
    /// The addresses of the pictures the view holds, which stay whatever
    /// else is let go.
    pub fn held_pictures(&self) -> Vec<String> {
        self.client
            .state()
            .pictures
            .iter()
            .filter(|(_, picture)| held(picture))
            .map(|(url, _)| url.clone())
            .collect()
    }

    pub fn icon(&self, address: Option<&str>, side: f32, radius: f32) -> Option<El> {
        let picture = self.client.state().pictures.get(address?)?;
        Some(
            image_fit(picture, SurfaceFit::Fill)?
                .size(side, side)
                .radius(radius),
        )
    }

    pub fn rail_pictures(&mut self) {
        let state = self.client.state();
        let wanted = state
            .servers
            .iter()
            .filter_map(|s| s.icon.as_deref())
            .chain(state.discord().avatar.as_deref())
            .chain(
                state
                    .discord()
                    .decoration
                    .as_deref()
                    .filter(|_| self.prefs.decorations()),
            )
            .chain(
                state
                    .discord()
                    .nameplate
                    .as_ref()
                    .filter(|_| self.prefs.nameplates())
                    .map(|plate| plate.picture.as_ref()),
            )
            .chain(self.areas.rail.model.items.iter().flat_map(|item| {
                let faces = item
                    .group
                    .iter()
                    .flat_map(|pair| pair.iter().map(|face| face.avatar.as_str()));
                item.icon.as_deref().into_iter().chain(faces)
            }));
        let urls = self.missing(wanted);
        self.load(urls);
    }

    /// What the account's popover shows of its own profile.
    fn own_pictures(&mut self) {
        let Some(profile) = &self.client.state().discord().profile else {
            return;
        };
        if std::ptr::eq(self.own_pictures.as_ptr(), Arc::as_ptr(profile)) {
            return;
        }
        let tag = profile.tag.as_ref().and_then(|tag| tag.badge.as_deref());
        let wanted = [profile.banner.as_deref(), tag]
            .into_iter()
            .flatten()
            .chain(profile.badges.iter().map(|badge| badge.icon.as_str()));
        let (urls, seen) = (self.missing(wanted), Arc::downgrade(profile));
        self.own_pictures = seen;
        self.load(urls);
    }

    pub fn profile_pictures(&mut self) {
        self.own_pictures();
        for at in 0..self.profile_pictures.len() {
            self.pictures_of_profile(at);
        }
    }

    /// Those of the profile opened (0) or the one beside a DM (1), once each
    /// time it changes.
    fn pictures_of_profile(&mut self, at: usize) {
        let state = self.client.state();
        let view = [&state.profile, &state.panel_profile][at];
        let Some(view) = view else {
            self.profile_pictures[at] = std::sync::Weak::new();
            return;
        };
        if std::ptr::eq(self.profile_pictures[at].as_ptr(), Arc::as_ptr(view)) {
            return;
        }
        let seen = Arc::downgrade(view);
        if state.preview {
            self.profile_pictures[at] = seen;
            return;
        }
        let profile = &view.profile;
        let worn = profile.decoration.as_deref();
        let tag = profile.tag.as_ref().and_then(|tag| tag.badge.as_deref());
        let wanted = profile
            .avatar
            .as_deref()
            .into_iter()
            .chain(profile.banner.as_deref())
            .chain(worn.filter(|_| self.prefs.decorations()))
            .chain(tag.filter(|_| self.prefs.server_tags()))
            .chain(profile.server_icon.as_deref())
            .chain(profile.badges.iter().map(|b| b.icon.as_str()))
            .chain(profile.servers.iter().filter_map(|s| s.icon.as_deref()))
            .chain(profile.friends.iter().filter_map(|f| f.avatar.as_deref()))
            .chain(crate::profile_look::pictures(profile));
        let urls = self.missing(wanted);
        self.profile_pictures[at] = seen;
        self.load(urls);
    }

    pub fn sidebar_visible(&mut self, range: Range<usize>) -> bool {
        self.rows_in_view(range.clone());
        let rows = self.lists.rows.get(range).unwrap_or_default();
        let decorations = self.prefs.decorations();
        let tags = self.prefs.server_tags();
        let callers = &self.client.state().voice.participants;
        let mut callers_map: Option<HashMap<&str, usize>> = None;
        let mut people_room: *const icebreak_model::chat::ChatRoom = std::ptr::null();
        let mut people_map: HashMap<&str, usize> = HashMap::new();
        let mut wanted = Vec::new();
        for row in rows {
            if let Row::Person(room, id) = row {
                let listed = if room.people.len() > 8 {
                    let ptr = Arc::as_ptr(room);
                    if ptr != people_room {
                        people_room = ptr;
                        people_map.clear();
                        people_map.reserve(room.people.len());
                        for (i, person) in room.people.iter().enumerate() {
                            people_map.entry(person.id.as_str()).or_insert(i);
                        }
                    }
                    people_map.get(id.as_str()).map(|&i| &room.people[i])
                } else {
                    room.people.iter().find(|person| person.id == *id)
                };
                let caller = if callers.len() > 8 {
                    let map = callers_map.get_or_insert_with(|| {
                        let mut map = HashMap::with_capacity(callers.len() * 2);
                        for (i, caller) in callers.iter().enumerate() {
                            map.entry(caller.person.as_str()).or_insert(i);
                            map.entry(caller.id.as_str()).or_insert(i);
                        }
                        map
                    });
                    map.get(id.as_str()).map(|&i| &callers[i])
                } else {
                    callers.iter().find(|caller| caller.is(id))
                };
                wanted.extend(
                    listed
                        .and_then(|person| person.avatar.as_deref())
                        .or(caller.and_then(|caller| caller.avatar.as_deref())),
                );
                let badge = listed.and_then(|person| person.tag.as_ref()?.badge.as_deref());
                wanted.extend(badge.filter(|_| tags));
            }
            if let Row::Room(room) = row
                && room.direct
            {
                if let Some(url) = room.avatar.as_deref() {
                    wanted.push(url);
                } else if let Some(group) = &room.group_avatars {
                    wanted.push(group[0].avatar.as_str());
                    wanted.push(group[1].avatar.as_str());
                }
                wanted.extend(room.decoration.as_deref().filter(|_| decorations));
                let badge = room.tag.as_ref().and_then(|tag| tag.badge.as_deref());
                wanted.extend(badge.filter(|_| tags));
            }
        }
        let urls = self.missing(wanted.into_iter());
        self.load(urls);
        false
    }

    pub fn missing<'a>(&self, addresses: impl Iterator<Item = &'a str>) -> Vec<String> {
        let app = &self.client.app;
        let mut urls = Vec::new();
        for url in addresses {
            if !url.is_empty()
                && !app.picture_requested(url)
                && !app.state.pictures.contains_key(url)
            {
                urls.push(url.to_owned());
            }
        }
        urls
    }

    pub fn load(&mut self, urls: Vec<String>) {
        if !urls.is_empty() {
            self.dispatch(Action::LoadPictures(urls));
        }
    }

    /// `el`, which asks for the pictures at `addresses` that aren't here yet
    /// once it shows.
    pub fn loading<'a>(&self, el: El, addresses: impl Iterator<Item = &'a str>) -> El {
        if self.client.state().preview {
            return el;
        }
        let urls = self.missing(addresses);
        if urls.is_empty() {
            return el;
        }
        el.on_visible(move |w: &mut Window, visible: bool, _: &mut Tx| {
            if visible {
                let missing = w.missing(urls.iter().map(String::as_str));
                w.load(missing);
            }
        })
    }

    /// Keep a six-row margin for previews, as the Iced window does.
    /// What's read is `timeline_place`'s to say, as this doesn't tell whether
    /// the window is in front.
    pub fn timeline_visible(&mut self, range: Range<usize>) -> bool {
        self.note_page(range.len());
        let state = self.client.state();
        let Some(room) = state.selected.as_ref() else {
            return false;
        };
        let len = state.messages.len();
        if state.preview || range.is_empty() || range.end > len {
            return false;
        }
        let near =
            &state.messages[range.start.saturating_sub(6)..range.end.saturating_add(6).min(len)];
        let urls = self.missing(near.iter().flat_map(|m| {
            m.avatar
                .as_deref()
                .into_iter()
                .chain(m.reply.as_ref().and_then(|reply| reply.avatar.as_deref()))
                .chain(m.emoji.iter().map(|e| e.picture.as_str()))
        }));
        let report = Action::Overlay(OverlayAction::VisibleMessages {
            room: room.clone(),
            items: near.iter().map(|m| m.item.clone()).collect(),
            at_end: range.end == len,
        });
        self.dispatch(report);
        self.load(urls);
        self.resolve_invites(range.start.saturating_sub(6)..range.end.saturating_add(6));
        let state = self.client.state();
        if range.start < 5
            && !state.loading_history
            && !state.history_start
            && !state.history_failed
        {
            self.dispatch(Action::Earlier);
            return self.client.state().loading_history;
        }
        if range.end + 5 >= len
            && state.detached
            && state.room_ready
            && !state.loading_later
            && !state.later_failed
        {
            self.dispatch(Action::Later);
            return self.client.state().loading_later;
        }
        false
    }
}
