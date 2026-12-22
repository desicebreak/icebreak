//! A tile popped out of the stage: what it shows (the stream or camera, or
//! the person's picture, with its title) and the window it pops out into
//! (`popout_window.rs`); the stage and the corner leave out what is popped.

use icebreak_model::voice::{Command, SharePhase};
use icebreak_text::i18n::{self, tr};
use rune::{El, Pixels, SurfaceFit, Tx, col, el, text};

use super::{
    share_status,
    stage::{self, Focus},
    tile_view::{camera_status, undecodable, watch_status},
};
use icebreak_rune_kit::{look::type_, ui::call_video::StreamPicture, window::Window};

/// A tile's picture: a camera's or the share preview's pixels, or a
/// watched stream's.
#[derive(Clone, Copy)]
pub enum Shown<'a> {
    Pixels(&'a Pixels),
    Stream(&'a StreamPicture),
}

/// What a tile shows, wherever it is drawn: the corner, or its window.
pub struct Source<'a> {
    pub picture: Option<Shown<'a>>,
    pub title: String,
    /// What the stream or camera is doing while it has no picture.
    pub status: String,
    pub live: bool,
    pub viewers: Option<String>,
    /// What stops it: the button's words, and the command.
    pub stop: Option<(&'static str, Command)>,
    /// A stream not watched, by its streamer's id.
    pub watch: Option<String>,
}

/// A pop-out window's first picture size.
pub const PICTURE: (f32, f32) = (320.0, 180.0);

/// What a tile pops out as, in the menu's words: a stream, a camera
/// (Video) or someone's picture (User).
pub fn label(w: &Window, tile: &Focus) -> &'static str {
    match tile {
        Focus::OwnScreen | Focus::Stream(_) => tr("Pop Out Stream"),
        Focus::Person(id) => {
            let filming = w.client.state().voice.participants.iter().any(|person| {
                &person.id == id && stage::camera_shown(person, Some(&w.areas.calls.disabled_video))
            });
            if filming {
                tr("Pop Out Video")
            } else {
                tr("Pop Out User")
            }
        }
    }
}

/// Pops `tile` out of the stage into a window of its own; what was large
/// there is no longer.
pub fn pop(w: &mut Window, tx: &mut Tx, tile: Focus) {
    let calls = &mut w.areas.calls;
    if calls.popped.contains(&tile) {
        return;
    }
    if calls.focus.as_ref() == Some(&tile) {
        calls.focus = None;
        calls.full = false;
    }
    calls.popped.push(tile.clone());
    super::popout_window::open(w, tx, &tile);
}

/// Returns `tile` to the stage.
pub fn bring_back(w: &mut Window, tile: &Focus) {
    w.areas.calls.popped.retain(|popped| popped != tile);
}

/// What `tile` shows now, `corner` saying whose screen it is the way the
/// corner does ("{}'s screen") instead of a card's ("{}'s Stream").
pub fn source<'a>(w: &'a Window, tile: &Focus, corner: bool) -> Option<Source<'a>> {
    let voice = &w.client.state().voice;
    let frames = &w.call_video;
    match tile {
        Focus::OwnScreen => {
            let sharing = voice.sharing.as_ref()?;
            let own = voice.participants.iter().find(|person| person.local);
            let title = match (&sharing.source_title, own) {
                (Some(title), _) => title.to_string(),
                (None, Some(own)) if !corner => i18n::fill(tr("{}'s Stream"), &[&own.user]),
                _ => tr("Your screen").to_owned(),
            };
            Some(Source {
                picture: frames.share_frame.as_ref().map(Shown::Stream),
                title,
                status: share_status(voice).to_owned(),
                live: sharing.phase == SharePhase::Live,
                viewers: stage::stream_viewers(voice, &sharing.viewers, None),
                stop: Some((tr("Stop sharing"), Command::StopLive)),
                watch: None,
            })
        }
        Focus::Stream(id) => {
            let person = voice.participants.iter().find(|person| &person.id == id)?;
            let watching = voice.watching.iter().find(|watching| &watching.user == id);
            let name = watching.map_or(person.user.as_str(), |watching| watching.name.as_str());
            let title = i18n::fill(
                if corner {
                    tr("{}'s screen")
                } else {
                    tr("{}'s Stream")
                },
                &[&name],
            );
            Some(Source {
                picture: watching
                    .and_then(|watching| frames.watched_picture(watching))
                    .map(Shown::Stream),
                title,
                status: watching.map(watch_status).unwrap_or_default(),
                live: false,
                viewers: watching
                    .and_then(|w| stage::stream_viewers(voice, &w.viewers, Some(&w.user))),
                stop: watching.map(|_| (tr("Stop watching"), Command::StopWatching(id.clone()))),
                watch: watching.is_none().then(|| id.clone()),
            })
        }
        Focus::Person(id) => {
            let person = voice.participants.iter().find(|person| &person.id == id)?;
            // A camera nothing here decodes says so where it would show.
            let undecodable = undecodable(person);
            Some(Source {
                picture: frames
                    .participant_frames
                    .get(id)
                    .filter(|_| !undecodable)
                    .map(Shown::Stream),
                title: person.user.clone(),
                status: if undecodable {
                    camera_status()
                } else {
                    stage::status(person).to_owned()
                },
                live: false,
                viewers: None,
                stop: None,
                watch: None,
            })
        }
    }
}

/// The picture of `source`, `width` by `height`, or what it says instead.
pub fn picture(w: &Window, source: &Source<'_>, width: f32, height: f32) -> El {
    let look = &w.look;
    match source.picture {
        Some(Shown::Pixels(pixels)) => el().size(width, height).pixels_fit(pixels, SurfaceFit::Fit),
        Some(Shown::Stream(picture)) => picture.fill(el().size(width, height), SurfaceFit::Fit),
        None => col().size(width, height).center().px(16.0).child(
            text(&source.status)
                .font(type_::ROW)
                .color(look.secondary)
                .wrap(),
        ),
    }
}

/// This account's stream's `picture`, telling the window it's drawn and,
/// as Rune reports it, on screen, so the stream worker makes the preview
/// only while it shows (`sync_call_video`).
pub fn watch_own(w: &Window, picture: El) -> El {
    w.call_video.own_drawn.set(true);
    picture.on_visible(|w: &mut Window, on: bool, _: &mut rune::Tx| {
        w.call_video.own_visible = on;
    })
}

/// Someone else's camera `picture`, of participant `id`, telling the window
/// it's drawn and, as Rune reports it, on screen, so only cameras someone
/// sees are asked for and decoded (`sync_call_video`).
pub fn watch_camera(w: &Window, id: &str, picture: El) -> El {
    w.call_video
        .cameras_drawn
        .borrow_mut()
        .insert(id.to_owned());
    let id = id.to_owned();
    el().key(format!("voice/camera/{id}"))
        .child(picture)
        .on_visible(move |w: &mut Window, on: bool, _: &mut rune::Tx| {
            if on {
                w.call_video.cameras_visible.insert(id.clone());
            } else {
                w.call_video.cameras_visible.remove(&id);
            }
        })
}
