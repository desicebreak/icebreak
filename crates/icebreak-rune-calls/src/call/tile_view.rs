//! A tile of the call's stage: its picture or avatar, name chip, marks, and
//! the buttons over it (Watch stream, Stop watching, zoom, full screen).

use icebreak_app_state::Action;
use icebreak_media_hw::{
    Direction, VideoCodec,
    display::{self, Unavailable},
};
use icebreak_model::voice::{Command, SharePhase};
use icebreak_model::voice::{Participant, Watching};
use icebreak_text::i18n::{self, tr};
use rune::{El, PointerPress, SurfaceFit, col, el, row, text};

use super::{
    popups::person,
    stage::{self, Focus, Rectangle, Slot, call_stage, focus_tile, status},
};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    ui::call_video::StreamPicture,
    widgets::avatar,
    window::Window,
};

/// A pill over a tile's picture.
pub fn pill(text_: &str, ground: rune::Color, ink: rune::Color) -> El {
    el().px(8.0)
        .py(2.0)
        .radius(10.0)
        .fill(ground)
        .child(text(text_).font(type_::SMALL).color(ink))
}

/// A button on a tile's picture.
pub fn glass(look: &Look, key: String, label: &str, press: impl Fn(&mut Window) + 'static) -> El {
    glass_face(look, key, label).on_press(press)
}

/// [`glass`] whose press has the window's `Tx`.
pub fn glass_with(
    look: &Look,
    key: String,
    label: &str,
    press: impl Fn(&mut Window, &mut rune::Tx) + 'static,
) -> El {
    glass_face(look, key, label).on_press(press)
}

fn glass_face(look: &Look, key: String, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(26.0)
        .px(8.0)
        .center()
        .radius(6.0)
        .fill(rgb(0x111214).alpha(0.7))
        .hover(rgb(0x111214).alpha(0.9))
        .child(text(label).font(type_::SMALL).color(look.text))
}

pub fn watch_status(watching: &Watching) -> String {
    if watching.frames.is_none() {
        return tr("Waiting for stream...").to_owned();
    }
    if watching.undecodable {
        return tr("This stream's video can't be decoded on this computer.").to_owned();
    }
    if watching.opening {
        i18n::fill(tr("Connecting to {}'s stream..."), &[&watching.name])
    } else if let Some(why) = video_unavailable() {
        why
    } else {
        i18n::fill(tr("Waiting for {}'s picture..."), &[&watching.name])
    }
}

/// Why no stream's video shows in this window, if none can: on Linux,
/// where video decodes on the GPU, the CPU renderer shows none.
fn video_unavailable() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let shown = display::get()?;
    (!shown.gpu).then(|| unavailable_words(Unavailable::NeedsGpuRenderer))
}

/// What the window says when video can't run one way; see
/// [`icebreak_media_hw::display::unavailable`].
pub fn unavailable_words(why: Unavailable) -> String {
    let codec_name = |codec: VideoCodec| match codec {
        VideoCodec::H264 => "H.264",
        VideoCodec::H265 => "H.265",
        VideoCodec::Av1 => "AV1",
        VideoCodec::Vp9 => "VP9",
        VideoCodec::Vp8 => "VP8",
    };
    match why {
        Unavailable::NeedsGpuRenderer => {
            tr("Video needs the GPU renderer. Turn on Render with the GPU in Settings → Advanced.")
                .to_owned()
        }
        Unavailable::NoHardware(Direction::Decode) => {
            tr("This GPU can't decode video in hardware, so video can't play.").to_owned()
        }
        Unavailable::NoHardware(Direction::Encode) => {
            tr("This GPU can't encode video in hardware, so video can't be sent.").to_owned()
        }
        Unavailable::NoHardwareFor(codec, Direction::Decode) => i18n::fill(
            tr("This GPU can't decode {} video in hardware."),
            &[&codec_name(codec)],
        ),
        Unavailable::NoHardwareFor(codec, Direction::Encode) => i18n::fill(
            tr("This GPU can't encode {} video in hardware."),
            &[&codec_name(codec)],
        ),
    }
}

/// One tile on the stage.
pub fn tile(
    w: &Window,
    place: usize,
    slot: Slot,
    bounds: Rectangle,
    large: bool,
    full: bool,
) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let stage = call_stage(w);
    let calls = &w.areas.calls;
    let (width, height) = (bounds.width, bounds.height);
    let frame = |pixels: &rune::Pixels| {
        let framed = el().pixels_fit(pixels, SurfaceFit::Fit).size(width, height);
        if large && calls.zoom > 1.0 {
            framed.scale(calls.zoom)
        } else {
            framed
        }
    };
    let stream_frame = |picture: &StreamPicture| {
        let framed = picture.fill(el().size(width, height), SurfaceFit::Fit);
        if large && calls.zoom > 1.0 {
            framed.scale(calls.zoom)
        } else {
            framed
        }
    };
    let note = |words: String| {
        col()
            .size(width, height)
            .center()
            .child(text(words).font(type_::ROW).color(look.secondary).wrap())
    };
    let watched = |id: &str| voice.watching.iter().find(|watching| watching.user == id);
    let mut stop: Option<String> = None;
    let mut watch: Option<String> = None;
    let mut zooms = false;
    let mut tile_key = format!("voice/tile/{place}");
    let menu: Option<String>;
    let (content, ground, name, marks, live) = match slot {
        Slot::OwnScreen => {
            let sharing = voice.sharing.as_ref();
            let live = sharing.is_some_and(|sharing| sharing.phase == SharePhase::Live);
            tile_key = "voice/sharing".into();
            menu = voice
                .participants
                .iter()
                .find(|p| p.local)
                .map(|p| p.id.clone());
            let content = match &w.call_video.share_frame {
                Some(picture) => {
                    zooms = true;
                    let framed = stream_frame(picture);
                    if live && !w.around.focused {
                        el().size(width, height).child(framed).child(
                            col()
                                .absolute(0.0, 0.0)
                                .size(width, height)
                                .center()
                                .fill(rgb(0x121420).alpha(0.85))
                                .child(
                                    text(tr("Your stream is still running!"))
                                        .font(type_::ROW)
                                        .color(rgb(0xffffff)),
                                )
                                .child(
                                    text(tr("We’ve paused this preview to save your resources."))
                                        .font(type_::SMALL)
                                        .color(rgb(0xb5bac1)),
                                ),
                        )
                    } else {
                        framed
                    }
                }
                None => note(super::share_status(voice).to_owned()),
            };
            let content = super::popout::watch_own(w, content);
            (
                content,
                rgb(0x000000),
                tr("Your screen").to_owned(),
                String::new(),
                live,
            )
        }
        Slot::Stream(index) => {
            let person = &voice.participants[index];
            tile_key = format!("voice/watching/{}", person.id);
            menu = Some(person.id.clone());
            let content = if let Some(watching) = watched(&person.id) {
                stop = Some(person.id.clone());
                match w.call_video.watching_frames.get(&person.id) {
                    Some(picture) => {
                        zooms = true;
                        stream_frame(picture)
                    }
                    None => note(watch_status(watching)),
                }
            } else {
                watch = Some(person.id.clone());
                note(String::new())
            };
            (
                content,
                rgb(0x000000),
                person.user.clone(),
                String::new(),
                true,
            )
        }
        Slot::Person(index) => {
            let person = &voice.participants[index];
            tile_key = format!("voice/video/{}", person.id);
            menu = Some(person.id.clone());
            let streams_here = stage.stream_in_tile(person);
            let streaming = watched(&person.id).filter(|_| streams_here);
            let filmed = stage_layout_camera(w, person)
                .then(|| w.call_video.participant_frames.get(&person.id))
                .flatten();
            let content = if let Some(pixels) = filmed {
                frame(pixels)
            } else if let Some(watching) = streaming {
                stop = Some(person.id.clone());
                match w.call_video.watching_frames.get(&person.id) {
                    Some(picture) => {
                        zooms = true;
                        stream_frame(picture)
                    }
                    None => note(watch_status(watching)),
                }
            } else {
                if streams_here {
                    watch = Some(person.id.clone());
                }
                // On a small tile the picture sits above the name's chip.
                let small = height < 200.0;
                let side = ((height * 0.45).min(80.0)).round().max(16.0);
                col()
                    .size(width, height)
                    .center()
                    .pb(if small { 40.0 } else { 16.0 })
                    .child(avatar(
                        w,
                        person.avatar.as_deref(),
                        &person.user,
                        side,
                        None,
                        look.raised,
                    ))
            };
            let ground = if filmed.is_some() || streaming.is_some() {
                rgb(0x000000)
            } else {
                look.raised
            };
            (
                content,
                ground,
                person.user.clone(),
                status(person).to_owned(),
                streams_here,
            )
        }
    };
    let speaking = match slot {
        Slot::Person(index) => super::speaking(&voice.participants[index]),
        _ => false,
    };
    let mut tile = el()
        .key(tile_key)
        .size(width, height)
        .radius(if full { 0.0 } else { 8.0 })
        .fill(ground)
        .clip_rounded(if full { 0.0 } else { 8.0 })
        .on_press(move |w: &mut Window| focus_tile(w, Some(place)))
        .child(content);
    if speaking && !full {
        tile = tile.border(2.0, rgb(0x43b581));
    }
    if let Some(id) = menu {
        tile = tile.on_secondary_press(move |w: &mut Window, at: PointerPress, _| {
            person::open(w, &id, at);
        });
    }
    // The name's chip, with what they're doing.
    let mut chip = row()
        .gap(6.0)
        .items_center()
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(rgb(0x111214).alpha(0.7));
    if speaking && full {
        chip = chip.border(2.0, rgb(0x43b581));
    }
    chip = chip.child(
        text(&name)
            .font(type_::NAME)
            .color(rgb(0xffffff))
            .truncate(),
    );
    if !marks.is_empty() {
        chip = chip.child(text(marks).font(type_::SMALL).color(rgb(0xb5bac1)));
    }
    let mut bottom = row()
        .absolute(8.0, height - 36.0)
        .w(width - 16.0)
        .gap(6.0)
        .items_center()
        .child(chip);
    if live {
        bottom = bottom.child(pill(tr("LIVE"), look.danger, look.on_danger));
        let viewers = match slot {
            Slot::OwnScreen => voice
                .sharing
                .as_ref()
                .and_then(|s| stage::stream_viewers(voice, &s.viewers, None)),
            Slot::Stream(index) | Slot::Person(index) => {
                let id = &voice.participants[index].id;
                watched(id).and_then(|watching| {
                    stage::stream_viewers(voice, &watching.viewers, Some(&watching.user))
                })
            }
        };
        if let Some(viewers) = viewers {
            bottom = bottom.child(pill(&viewers, rgb(0x111214).alpha(0.7), rgb(0xffffff)));
        }
    }
    tile = tile.child(bottom);
    let mut top = row()
        .absolute(8.0, 8.0)
        .w(width - 16.0)
        .gap(6.0)
        .justify_end();
    let mut any = false;
    if let Some(id) = &watch {
        let others = !voice.watching.is_empty();
        any = true;
        if others {
            let alongside = id.clone();
            top = top.child(glass(
                look,
                format!("voice/watch-alongside/{id}"),
                tr("Start watching multiple streams"),
                move |w| w.dispatch(Action::WatchAlongside(alongside.clone())),
            ));
        }
        let user = id.clone();
        top = top.child(
            pill(tr("Watch stream"), look.danger, look.on_danger)
                .key(format!("voice/watch/{id}"))
                .role("button")
                .label(tr("Watch stream"))
                .focusable(true)
                .on_press(move |w: &mut Window| {
                    w.areas.calls.focus = Some(Focus::Stream(user.clone()));
                    w.dispatch(Action::Voice(Command::Watch(user.clone())));
                }),
        );
    }
    if let Some(id) = &stop {
        any = true;
        let user = id.clone();
        top = top.child(glass(
            look,
            format!("voice/stop-watch/{id}"),
            tr("Stop watching"),
            move |w| w.dispatch(Action::Voice(Command::StopWatching(user.clone()))),
        ));
    }
    if large && zooms {
        any = true;
        top = top
            .child(glass(look, "stage/zoom-in".into(), tr("Zoom in"), |w| {
                let zoom = &mut w.areas.calls.zoom;
                *zoom = (zoom.max(1.0) + 0.25).min(5.0);
            }))
            .child(glass(look, "stage/zoom-out".into(), tr("Zoom out"), |w| {
                let zoom = &mut w.areas.calls.zoom;
                *zoom = (*zoom - 0.25).max(1.0);
            }));
    }
    if large && (zooms || stop.is_some()) {
        any = true;
        top = top.child(glass(
            look,
            "stage/full".into(),
            if full {
                tr("Exit full screen")
            } else {
                tr("Full screen")
            },
            move |w| {
                w.areas.calls.full = !full;
            },
        ));
    }
    if width >= 160.0 {
        any = true;
        let tile_focus = stage.tile_of(slot);
        top = top.child(glass_with(
            look,
            format!("stage/pop-out/{place}"),
            super::popout::label(w, &tile_focus),
            move |w: &mut Window, tx: &mut rune::Tx| super::popout::pop(w, tx, tile_focus.clone()),
        ));
    }
    if any {
        tile = tile.child(top);
    }
    tile
}

/// A camera shows unless this account disabled it for them.
fn stage_layout_camera(w: &Window, person: &Participant) -> bool {
    stage::camera_shown(person, Some(&w.areas.calls.disabled_video))
        && !(person.local && w.areas.calls.hide_own_camera)
}
