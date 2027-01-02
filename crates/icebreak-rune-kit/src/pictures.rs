//! Decoded straight RGBA lives with the core's picture, packed when it's held
//! for a picker. Rune gets a stable handle on first display, shared by every
//! row showing that picture ([`shared`]).

use icebreak_app_account::prelude::*;
use std::{cell::RefCell, collections::HashMap, ops::Range, sync::Arc};

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::Picture;
use rune::{El, Pixels, SurfaceFit, Tx, WakeKey, el};

use crate::{lists::Row, window::Window};

mod playing;
mod shared;

pub use playing::{Kind, plays, set_playing};
pub(crate) use playing::{Moving, set_moving};
pub(crate) use shared::Shared;
pub use shared::{install, let_go_of_unpacked};

const ANIM_WAKE: WakeKey = WakeKey::new(0x616e_696d_6672);
/// Drop decoders for animated pictures not drawn within this many seconds.
const ANIM_IDLE_SECS: f64 = 1.0;
const MIN_DELAY_SECS: f64 = 0.02;

struct AnimEntry {
    width: u32,
    height: u32,
    delays: Vec<u32>,
    plays: u32,
    frames: Box<dyn Iterator<Item = Vec<u8>>>,
    current: Option<Pixels>,
    index: usize,
    loops: u32,
    next_at: f64,
    last_seen: Option<f64>,
    needs_restart: bool,
    finished: bool,
}

impl AnimEntry {
    fn delay_secs(&self, index: usize) -> f64 {
        let ms = self.delays.get(index).copied().unwrap_or(100);
        (f64::from(ms) / 1000.0).max(MIN_DELAY_SECS)
    }
}

thread_local! {
    static ANIM_NOW: RefCell<Option<f64>> = const { RefCell::new(None) };
    static ANIMS: RefCell<HashMap<u64, AnimEntry>> = RefCell::new(HashMap::new());
}

/// Whether the clock has anything to do: a picture moves, or which ones do
/// changed.
pub fn ticks() -> bool {
    has_active() || playing::changed()
}

/// True when at least one animated picture is currently being tracked.
pub fn has_active() -> bool {
    moving() > 0
}

/// How many animated pictures were drawn moving within the last second.
pub fn moving() -> usize {
    ANIMS.with(|map| map.borrow().len())
}

/// Advances any visible animated pictures whose next frame is due and schedules
/// the next wake on Rune's clock. One that may no longer move goes back to its
/// first frame.
pub fn tick(now: f64, tx: &mut Tx) -> bool {
    let mut changed = playing::take_change();
    let started = changed;
    let mut earliest: Option<f64> = None;
    ANIM_NOW.with(|cell| *cell.borrow_mut() = Some(now));
    ANIMS.with(|map| {
        let mut map = map.borrow_mut();
        map.retain(|id, entry| {
            if !playing::moves(*id) {
                return false;
            }
            // Nothing draws again before a frame is over, however long it is.
            let frame = entry.delay_secs(entry.index.saturating_sub(1));
            let seen = *entry.last_seen.get_or_insert(now);
            now - seen <= ANIM_IDLE_SECS + frame
        });
        for entry in map.values_mut() {
            if entry.finished || entry.needs_restart {
                continue;
            }
            if entry.next_at == 0.0 {
                entry.next_at = now + entry.delay_secs(0);
            }
            if now >= entry.next_at {
                match entry.frames.next() {
                    Some(rgba) => {
                        entry.current = Some(Pixels::from_rgba(entry.width, entry.height, rgba));
                        let delay = entry.delay_secs(entry.index);
                        entry.index = entry.index.saturating_add(1);
                        entry.next_at = now + delay;
                        changed = true;
                    }
                    None => {
                        entry.loops = entry.loops.saturating_add(1);
                        if entry.plays == 0 || entry.loops < entry.plays {
                            entry.needs_restart = true;
                            entry.index = 0;
                            entry.next_at = now + entry.delay_secs(0);
                            changed = true;
                        } else {
                            entry.finished = true;
                            continue;
                        }
                    }
                }
            }
            earliest = Some(match earliest {
                Some(best) => best.min(entry.next_at),
                None => entry.next_at,
            });
        }
    });
    match earliest {
        Some(due) => tx.wake_at_key(ANIM_WAKE, due),
        // The view that's drawn now is what has the pictures start.
        None if started => wake(tx),
        None => tx.cancel_wake(ANIM_WAKE),
    }
    changed
}

/// Has the clock tick once the view is drawn: pictures held till now start
/// again though nothing else happens in the window.
pub(crate) fn wake(tx: &mut Tx) {
    tx.wake_at_key(ANIM_WAKE, tx.clock() + MIN_DELAY_SECS);
}

pub fn image(picture: &Picture) -> Option<El> {
    image_fit(picture, SurfaceFit::Fit)
}

/// A picture of `kind`, fitted inside its box.
pub fn image_as(picture: &Picture, kind: Kind) -> Option<El> {
    image_kind(picture, SurfaceFit::Fit, kind)
}

/// A picture of `kind` that `moves`, or its first frame.
pub fn image_or_still(picture: &Picture, kind: Kind, moves: bool) -> Option<El> {
    if moves {
        image_as(picture, kind)
    } else {
        still(picture, SurfaceFit::Fit)
    }
}

/// A picture that isn't a GIF, sticker or emoji: an avatar, a banner, a
/// server's icon.
pub fn image_fit(picture: &Picture, fit: SurfaceFit) -> Option<El> {
    image_kind(picture, fit, Kind::Other)
}

/// A picture of `kind`, which holds its first frame while Settings has that
/// kind's animation off, or "Play animations" has it still.
pub fn image_kind(picture: &Picture, fit: SurfaceFit, kind: Kind) -> Option<El> {
    let animated = picture
        .animation
        .as_ref()
        .is_some_and(|anim| anim.delays.len() > 1);
    if !animated || !plays(kind) {
        return still(picture, fit);
    }
    let id = picture.rgba.buffer::<Shared>()?.id;
    Some(playing::follow_pointer(frame(picture, fit)?, id))
}

/// The frame an animated picture is at, its first while it's still.
fn frame(picture: &Picture, fit: SurfaceFit) -> Option<El> {
    let source = picture.rgba.buffer::<Shared>()?;
    if let Some(anim) = &picture.animation
        && playing::moves(source.id)
    {
        let now = ANIM_NOW.with(|c| *c.borrow());
        let mut waiting = false;
        let active = ANIMS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.entry(source.id).or_insert_with(|| {
                let mut frames = picture.frames();
                // Frame 0 is already in `picture.rgba`; skip it so the first tick shows frame 1.
                let _ = frames.next();
                AnimEntry {
                    width: picture.width,
                    height: picture.height,
                    delays: anim.delays.clone(),
                    plays: anim.plays,
                    frames,
                    current: None,
                    index: 1,
                    loops: 0,
                    next_at: 0.0,
                    // The clock's last tick may be long past: the next says.
                    last_seen: None,
                    needs_restart: false,
                    finished: false,
                }
            });
            if entry.needs_restart {
                entry.frames = picture.frames();
                entry.needs_restart = false;
            }
            waiting = entry.next_at == 0.0;
            if now.is_some() && !waiting {
                entry.last_seen = now;
            }
            entry.current.clone()
        });
        if let Some(pixels) = active {
            return Some(el().pixels_fit(&pixels, fit));
        }
        if waiting {
            // Starts the clock, which nothing else may in a window at rest.
            let first = still(picture, fit)?;
            return Some(first.on_visible_any(|visible, tx| {
                if visible {
                    wake(tx);
                }
            }));
        }
    }
    still(picture, fit)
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
    ANIMS.with(|map| map.borrow().contains_key(&shared.id)) || shared.drawn()
}

/// A stamp identifying `picture`'s current pixel source (handle id and, for
/// animating pictures of `kind`, animation playback state). Zero when
/// `picture` has no Rune [`Shared`] pixel buffer yet.
pub(crate) fn picture_stamp(picture: &Picture, kind: Kind) -> u64 {
    let Some(shared) = picture.rgba.buffer::<Shared>() else {
        return 0;
    };
    let mut stamp = shared.id;
    if let Some(anim) = &picture.animation
        && anim.delays.len() > 1
    {
        let playing = plays(kind);
        stamp = stamp.rotate_left(1) ^ u64::from(playing);
        stamp = stamp.rotate_left(2) ^ playing::stamp(shared.id);
        if playing
            && let Some((index, has_frame)) = ANIMS.with(|map| {
                map.borrow()
                    .get(&shared.id)
                    .map(|entry| (entry.index, entry.current.is_some()))
            })
        {
            let bits = (index as u64) << 1 | u64::from(has_frame);
            stamp = stamp.rotate_left(17) ^ bits.wrapping_add(1);
        }
    }
    stamp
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
