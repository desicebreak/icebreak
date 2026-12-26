//! Decoded straight RGBA lives with the core's picture. Rune gets a stable
//! handle on first display, shared by every row showing that picture.

use icebreak_app_account::prelude::*;
use icebreak_model::chat::set_pixel_buffers;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::{Picture, PixelBuffer};
use rune::{El, Pixels, SurfaceFit, Tx, WakeKey, el};

use crate::{lists::Row, window::Window};

const ANIM_WAKE: WakeKey = WakeKey::new(0x616e_696d_6672);
/// Drop decoders for animated pictures not drawn within this many seconds.
const ANIM_IDLE_SECS: f64 = 1.0;
const MIN_DELAY_SECS: f64 = 0.02;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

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

/// What a picture is, to Settings' "Animate GIFs", "Animate stickers",
/// "Animate emoji" and "Animate other images".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gif,
    Sticker,
    Emoji,
    Other,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Gif, Kind::Sticker, Kind::Emoji, Kind::Other];

    /// The key `layout.toml` keeps whether this kind plays under.
    pub fn pref(self) -> &'static str {
        match self {
            Kind::Gif => "animate_gifs",
            Kind::Sticker => "animate_stickers",
            Kind::Emoji => "animate_emoji",
            Kind::Other => "animate_other_images",
        }
    }
}

thread_local! {
    /// Which kinds may play, in `Kind::ALL`'s order; set as the prefs change.
    static PLAYS: Cell<[bool; 4]> = const { Cell::new([true; 4]) };
    static ANIM_NOW: RefCell<Option<f64>> = const { RefCell::new(None) };
    static ANIMS: RefCell<HashMap<u64, AnimEntry>> = RefCell::new(HashMap::new());
}

/// Takes in which kinds of picture Settings lets play. Called once per
/// change to the prefs, never in the view.
pub fn set_playing(prefs: &crate::prefs::Prefs) {
    PLAYS.with(|plays| plays.set(Kind::ALL.map(|kind| prefs.flag(kind.pref(), true))));
}

/// Whether a picture of this kind may move.
pub fn plays(kind: Kind) -> bool {
    PLAYS.with(|plays| plays.get()[kind as usize])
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
/// the next wake on Rune's clock. Stays on frame 0 when `reduced_motion` is true.
pub fn tick(now: f64, reduced_motion: bool, tx: &mut Tx) -> bool {
    let mut changed = false;
    let mut earliest: Option<f64> = None;
    ANIM_NOW.with(|cell| *cell.borrow_mut() = Some(now));
    ANIMS.with(|map| {
        let mut map = map.borrow_mut();
        map.retain(|_, entry| {
            let seen = *entry.last_seen.get_or_insert(now);
            now - seen <= ANIM_IDLE_SECS
        });
        if reduced_motion {
            for entry in map.values_mut() {
                if entry.current.take().is_some() {
                    changed = true;
                }
                entry.next_at = now + entry.delay_secs(0);
            }
            tx.cancel_wake(ANIM_WAKE);
            return;
        }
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
        None => tx.cancel_wake(ANIM_WAKE),
    }
    changed
}

struct Shared {
    id: u64,
    bytes: Arc<[u8]>,
    handle: OnceLock<Pixels>,
}

impl PixelBuffer for Shared {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

pub fn install() {
    set_pixel_buffers(|_, _, bytes| {
        Box::new(Shared {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            bytes: bytes.into(),
            handle: OnceLock::new(),
        })
    });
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
/// kind's animation off.
pub fn image_kind(picture: &Picture, fit: SurfaceFit, kind: Kind) -> Option<El> {
    let source = picture.rgba.buffer::<Shared>()?;
    if let Some(anim) = &picture.animation
        && anim.delays.len() > 1
        && plays(kind)
    {
        let now = ANIM_NOW.with(|c| *c.borrow());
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
                    last_seen: now,
                    needs_restart: false,
                    finished: false,
                }
            });
            if entry.needs_restart {
                entry.frames = picture.frames();
                entry.needs_restart = false;
            }
            if now.is_some() {
                entry.last_seen = now;
            }
            entry.current.clone()
        });
        if let Some(pixels) = active {
            return Some(el().pixels_fit(&pixels, fit));
        }
    }
    still(picture, fit)
}

/// A picture that doesn't move, an animation's first frame: what a list draws
/// off screen, where decoding frames would be for nobody.
pub fn still(picture: &Picture, fit: SurfaceFit) -> Option<El> {
    let source = picture.rgba.buffer::<Shared>()?;
    let pixels = source
        .handle
        .get_or_init(|| Pixels::from_shared(picture.width, picture.height, source.bytes.clone()));
    Some(el().pixels_fit(pixels, fit))
}

/// Whether the window's view holds `picture`: an element draws it, on screen
/// or in the rows kept around the screen's, or it's animating. Rune clones a
/// picture's handle into the element that draws it.
fn held(picture: &Picture) -> bool {
    let Some(shared) = picture.rgba.buffer::<Shared>() else {
        return false;
    };
    ANIMS.with(|map| map.borrow().contains_key(&shared.id))
        || shared
            .handle
            .get()
            .is_some_and(|pixels| Arc::strong_count(&pixels.source) > 1)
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

    pub fn banner(&self, address: Option<&str>, height: f32) -> Option<El> {
        let picture = self.client.state().pictures.get(address?)?;
        Some(image_fit(picture, SurfaceFit::Fill)?.w_full().h(height))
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
        let Some(view) = self.client.state().profile.as_ref() else {
            self.profile_pictures = std::sync::Weak::new();
            return;
        };
        if std::ptr::eq(self.profile_pictures.as_ptr(), Arc::as_ptr(view)) {
            return;
        }
        self.profile_pictures = Arc::downgrade(view);
        if self.client.state().preview {
            return;
        }
        let profile = &view.profile;
        let wanted = profile
            .avatar
            .as_deref()
            .into_iter()
            .chain(profile.banner.as_deref())
            .chain(profile.server_icon.as_deref())
            .chain(profile.badges.iter().map(|b| b.icon.as_str()))
            .chain(profile.servers.iter().filter_map(|s| s.icon.as_deref()))
            .chain(profile.friends.iter().filter_map(|f| f.avatar.as_deref()))
            .chain(crate::profile_look::pictures(profile));
        let urls = self.missing(wanted);
        self.load(urls);
    }

    pub fn sidebar_visible(&mut self, range: Range<usize>) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_share_the_decoded_bytes_and_the_same_rune_handle() {
        install();
        let picture = Picture {
            width: 1,
            height: 1,
            rgba: icebreak_model::chat::Pixels::new(1, 1, vec![1, 2, 3, 255]),
            animation: None,
        };
        let shared = picture.rgba.buffer::<Shared>().unwrap();
        assert!(shared.handle.get().is_none());
        let _first = image(&picture).unwrap();
        let handle = shared.handle.get().unwrap();
        let _second = image(&picture).unwrap();
        assert_eq!(
            handle.with_rgba(|_, _, bytes| bytes.as_ptr()),
            Some(shared.bytes.as_ptr())
        );
        assert_eq!(Arc::strong_count(&shared.bytes), 2);
    }

    /// What is let go while memory is short turns on this: an element that
    /// draws a picture holds a clone of its handle.
    #[test]
    fn a_picture_is_held_while_an_element_draws_it() {
        install();
        let picture = Picture {
            width: 1,
            height: 1,
            rgba: icebreak_model::chat::Pixels::new(1, 1, vec![1, 2, 3, 255]),
            animation: None,
        };
        assert!(!held(&picture));
        let element = image(&picture).unwrap();
        assert!(held(&picture));
        drop(element);
        assert!(!held(&picture));
    }
}
