//! The call while it isn't on screen: the stream watched, this account's
//! own screen or someone's camera kept in a corner of the window. A click
//! returns to the call, a drag moves it to the nearest corner, and its grip
//! (the corner of it away from the window's) makes it larger or smaller,
//! its shape kept.

use icebreak_app_state::Action;
use icebreak_text::i18n::tr;
use rune::{Drag, El, Phase, col, el, row, text};

use super::{
    popout::{self, Source},
    popups::stream,
    stage::{self, Focus, Size, call_stage, voice_here},
    tile_view::{glass, glass_icon, pill},
};
use icebreak_rune_kit::{
    icons,
    look::{rgb, type_},
    window::Window,
};

/// From the window's edges.
const MARGIN: f32 = 16.0;
/// The width its grip drags it to at least, the step it settles on when let
/// go, and its default width: Discord's, a 16:9 picture.
const LEAST: f32 = 200.0;
const STEP: f32 = 40.0;
const WIDTH: f32 = 320.0;
const SHAPE: f32 = 9.0 / 16.0;
const GRIP: f32 = 22.0;
/// The button of this account's own stream opening its quality.
const QUALITY: &str = "voice/corner/quality";
/// A press moved less than this is a click.
const CLICK: f32 = 4.0;

/// What the corner shows: what's large if it moves, else the stream watched
/// last, this account's own, or someone else's camera, as Discord's picture
/// in picture does. What's popped out shows in its card instead.
pub fn pip(w: &Window) -> Option<Focus> {
    let stage = call_stage(w);
    let calls = &w.areas.calls;
    let voice = &w.client.state().voice;
    let out = |tile: &Focus| calls.popped.contains(tile);
    let watched = |id: &str| {
        let tile = Focus::Stream(id.to_owned());
        (voice.watching.iter().any(|watching| watching.user == id)
            && !out(&tile)
            && voice.participants.iter().any(|person| person.id == id))
        .then_some(tile)
    };
    let shared = voice.sharing.is_some() && !out(&Focus::OwnScreen);
    let camera = |id: &str| {
        let person = voice.participants.iter().find(|person| person.id == id)?;
        let tile = Focus::Person(id.to_owned());
        (stage::camera_shown(person, stage.disabled)
            && !(person.local && calls.hide_own_camera)
            && !out(&tile))
        .then_some(tile)
    };
    match &calls.focus {
        Some(Focus::OwnScreen) if shared => return Some(Focus::OwnScreen),
        Some(Focus::Stream(id)) => {
            if let Some(tile) = watched(id) {
                return Some(tile);
            }
        }
        Some(Focus::Person(id)) => {
            if let Some(tile) = camera(id) {
                return Some(tile);
            }
        }
        _ => {}
    }
    voice
        .watching
        .iter()
        .rev()
        .find_map(|watching| watched(&watching.user))
        .or(shared.then_some(Focus::OwnScreen))
        .or_else(|| {
            voice
                .participants
                .iter()
                .filter(|person| !person.local)
                .find_map(|person| camera(&person.id))
        })
}

/// The picture's width: as its grip left it, else Discord's.
pub fn width(w: &Window) -> f32 {
    let calls = &w.areas.calls;
    let wanted = calls
        .corner_width
        .or_else(|| w.prefs.value::<f32>("corner_width"))
        .unwrap_or(WIDTH);
    let room = calls.area.map_or(f32::MAX, room);
    wanted.clamp(LEAST, room.max(LEAST))
}

/// The widest the window has room for.
fn room(area: Size) -> f32 {
    (area.width - 2.0 * MARGIN).min((area.height - 2.0 * MARGIN) / SHAPE)
}

/// A width as Discord settles one when its grip is let go: on the nearest
/// 40 px step, no narrower than 200 px.
fn settle(width: f32) -> f32 {
    ((width / STEP).round() * STEP).max(LEAST)
}

/// The picture in its corner, while the call is off screen.
pub fn overlay(w: &Window, out: &mut Vec<El>) {
    let voice = &w.client.state().voice;
    if !voice.active() || voice_here(w) {
        return;
    }
    let Some(tile) = pip(w) else {
        return;
    };
    let Some(source) = popout::source(w, &tile, true) else {
        return;
    };
    out.push(layer(w, &tile, &source));
}

fn layer(w: &Window, tile: &Focus, source: &Source<'_>) -> El {
    let look = &w.look;
    let calls = &w.areas.calls;
    let width = width(w);
    let height = width * SHAPE;
    let (left, top) = (calls.corner_left, calls.corner_top);
    let mut picture = el()
        .key("voice/corner")
        .role("button")
        .label(&source.title)
        .focusable(true)
        .size(width, height)
        .fill(rgb(0x000000))
        .radius(8.0)
        .clip_rounded(8.0)
        .child({
            let shown = popout::picture(w, source, width, height);
            match tile {
                Focus::OwnScreen => popout::watch_own(w, shown),
                Focus::Person(id) => popout::watch_camera(w, id, shown),
                _ => shown,
            }
        });
    // The title over a shade along its foot, the pills over its corners.
    picture = picture.child(
        row()
            .absolute(0.0, height - 34.0)
            .w(width)
            .h(34.0)
            .px(12.0)
            .items_center()
            .fill(rgb(0x000000).alpha(0.45))
            .child(
                text(&source.title)
                    .font(type_::NAME)
                    .color(rgb(0xffffff))
                    .truncate(),
            ),
    );
    let mut top_row = row()
        .absolute(8.0, 8.0)
        .w(width - 16.0)
        .gap(6.0)
        .items_center();
    if source.live {
        top_row = top_row.child(pill(tr("LIVE"), look.danger, look.on_danger));
    }
    if let Some(viewers) = &source.viewers {
        top_row = top_row.child(
            text(viewers)
                .font(type_::SMALL)
                .color(rgb(0xffffff))
                .grow(1.0)
                .truncate(),
        );
    } else {
        top_row = top_row.child(el().grow(1.0));
    }
    if source.live {
        let quality = glass_icon(look, QUALITY.into(), &icons::ELLIPSIS, tr("Stream Quality"));
        top_row = top_row.child(quality.on_press(|w: &mut Window| stream::quality(w, QUALITY)));
    }
    if let Some((words, command)) = source.stop.clone() {
        top_row = top_row.child(glass(look, "voice/corner/stop".into(), words, move |w| {
            w.dispatch(Action::Voice(command.clone()));
        }));
    }
    picture = picture.child(top_row);
    let focus = tile.clone();
    picture = picture.on_drag(move |w: &mut Window, d: &mut Drag, _| {
        if d.phase != Phase::Up {
            return;
        }
        if d.dx.abs() < CLICK && d.dy.abs() < CLICK {
            w.areas.calls.focus = Some(focus.clone());
            w.dispatch(Action::GoToCall);
        } else if let Some(area) = w.areas.calls.area {
            let [x, y] = d.window;
            let calls = &mut w.areas.calls;
            calls.corner_left = x < area.width / 2.0;
            calls.corner_top = y < area.height / 2.0;
        }
    });
    // The grip, at the picture's corner away from the window's.
    let grip = el()
        .key("voice/corner/grip")
        .absolute(
            if left { width - GRIP } else { 0.0 },
            if top { height - GRIP } else { 0.0 },
        )
        .size(GRIP, GRIP)
        .on_drag(move |w: &mut Window, d: &mut Drag, _| {
            let calls = &mut w.areas.calls;
            if d.phase == Phase::Down {
                d.data = width;
            }
            let across = if left { d.dx } else { -d.dx };
            let wanted = (d.data + across).max(LEAST);
            if d.phase == Phase::Up {
                let settled = settle(wanted);
                calls.corner_width = Some(settled);
                w.prefs.set_value("corner_width", &settled);
            } else {
                calls.corner_width = Some(wanted);
            }
        });
    picture = picture.child(grip);
    let mut layer = col()
        .key("voice/corner-layer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(MARGIN)
        .on_layout(|w: &mut Window, [_, _, width, height]: [f32; 4]| {
            let seen = Size::new(width, height);
            if w.areas.calls.area != Some(seen) {
                w.areas.calls.area = Some(seen);
            }
        });
    layer = if top { layer } else { layer.justify_end() };
    layer = if left { layer } else { layer.items_end() };
    layer.child(picture)
}
