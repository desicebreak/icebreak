//! A tile of the call's stage: its picture or avatar, name chip, marks, and
//! the buttons over it (Watch stream, Stop watching, zoom, full screen), as
//! icons on a tile too narrow for their labels.

use icebreak_app_state::Action;
use icebreak_media_hw::{
    Direction, VideoCodec,
    display::{self, Unavailable},
};
use icebreak_model::picture::Feed;
use icebreak_model::voice::{Command, SharePhase};
use icebreak_model::voice::{Participant, Watching};
use icebreak_text::i18n::{self, tr};
use rune::{Color, El, Icon, PointerPress, SurfaceFit, col, el, row, text};

use super::{
    popout,
    popups::{person, stream},
    stage::{self, Focus, Rectangle, Slot, call_stage, focus_tile, trouble},
};
use icebreak_rune_kit::{
    icons,
    look::{Look, rgb, type_},
    ui::call_video::StreamPicture,
    widgets::avatar,
    window::Window,
};

/// A pill over a tile's picture.
pub fn pill(text_: &str, ground: Color, ink: Color) -> El {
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

macro_rules! icons {
    ($($name:ident => $file:literal),* $(,)?) => {
        $(static $name: Icon = Icon::svg($file, include_str!(concat!("../../../../assets/icons/ui/", $file, ".svg")));)*
    };
}

// The buttons over a tile too narrow for their labels.
icons! {
    WATCH => "eye",
    WATCH_ALONGSIDE => "eye-plus",
    STOP_WATCHING => "eye-off",
    POP_OUT => "external-link",
}

/// A button over a tile drawn as an icon, its label its tooltip.
fn icon_face(key: String, icon: &'static Icon, label: &str, ground: Color, ink: Color) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(26.0, 26.0)
        .center()
        .radius(6.0)
        .fill(ground)
        .hover(ground.alpha(1.0))
        .child(rune::icon(icon, 16.0).color(ink))
}

/// A [`glass`] button drawn as an icon.
pub fn glass_icon(look: &Look, key: String, icon: &'static Icon, label: &str) -> El {
    icon_face(key, icon, label, rgb(0x111214).alpha(0.7), look.text)
}

/// About how wide a pill or [`glass`] button with this label is: the small
/// type's average letter and the 8 px each side. Translations change the
/// labels' lengths, so the tile estimates rather than fixes its threshold.
fn label_width(label: &str) -> f32 {
    label.chars().count() as f32 * 6.5 + 16.0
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
        return if cfg!(target_os = "android") {
            tr("This phone can't play this stream's video.").to_owned()
        } else if cfg!(target_os = "ios") {
            tr("This stream's video can't play on phones yet.").to_owned()
        } else {
            // Windows' CPU renderer shows only what the CPU decodes: say
            // what turns the rest on.
            video_unavailable()
                .filter(|_| cfg!(all(windows, target_arch = "x86_64")))
                .unwrap_or_else(|| {
                    tr("This stream's video can't be decoded on this computer.").to_owned()
                })
        };
    }
    if watching.opening {
        i18n::fill(tr("Connecting to {}'s stream..."), &[&watching.name])
    } else if let Some(why) = video_unavailable().filter(|_| cfg!(target_os = "linux")) {
        why
    } else {
        i18n::fill(tr("Waiting for {}'s picture..."), &[&watching.name])
    }
}

/// Why no stream's video shows in this window, if none can: where video
/// decodes on the GPU (Linux, and Windows but for VP8), the CPU renderer
/// shows none.
fn video_unavailable() -> Option<String> {
    if !cfg!(any(target_os = "linux", windows)) {
        return None;
    }
    let shown = display::get()?;
    (!shown.gpu).then(|| unavailable_words(Unavailable::NeedsGpuRenderer))
}

/// Whether nothing here decodes someone else's camera.
pub fn undecodable(person: &Participant) -> bool {
    !person.local && person.video.as_ref().is_some_and(Feed::undecodable)
}

/// What a camera nothing here decodes says in place of its picture.
pub fn camera_status() -> String {
    video_unavailable()
        .unwrap_or_else(|| tr("This stream's video can't be decoded on this computer.").to_owned())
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
                match w.call_video.watched_picture(watching) {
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
            let camera = stage_layout_camera(w, person);
            let unseeable = camera && undecodable(person);
            let filmed = (camera && !unseeable)
                .then(|| w.call_video.participant_frames.get(&person.id))
                .flatten();
            let content = if unseeable {
                note(camera_status())
            } else if let Some(picture) = filmed {
                stream_frame(picture)
            } else if let Some(watching) = streaming {
                stop = Some(person.id.clone());
                match w.call_video.watched_picture(watching) {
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
                let side = ((height * 0.45).min(120.0)).round().max(16.0);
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
            let content = if camera && !person.local {
                popout::watch_camera(w, &person.id, content)
            } else {
                content
            };
            let ground = if filmed.is_some() || unseeable || streaming.is_some() {
                rgb(0x000000)
            } else {
                look.raised
            };
            (
                content,
                ground,
                person.user.clone(),
                trouble(person).unwrap_or_default().to_owned(),
                streams_here,
            )
        }
    };
    let speaking = match slot {
        Slot::Person(index) => super::speaking(&voice.participants[index]),
        _ => false,
    };
    let mut tile = el()
        .key(tile_key.clone())
        .size(width, height)
        .radius(if full { 0.0 } else { 8.0 })
        .fill(ground)
        .clip_rounded(if full { 0.0 } else { 8.0 })
        .on_press(move |w: &mut Window| focus_tile(w, Some(place)))
        .child(content);
    if speaking && !full {
        tile = tile.border(2.0, rgb(0x43b581));
    }
    let own_stream = matches!(slot, Slot::OwnScreen);
    if let Some(id) = menu {
        tile = tile.on_secondary_press(move |w: &mut Window, at: PointerPress, tx| {
            w.felt(tx);
            if own_stream {
                stream::tile_menu(w, at);
            } else {
                person::open(w, &id, at);
            }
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
    if let Slot::Person(index) = slot {
        let person = &voice.participants[index];
        let mark = if person.deafened {
            Some((&icons::HEADPHONE_OFF, tr("Deafened")))
        } else if person.muted {
            Some((&icons::MIC_OFF, tr("Muted")))
        } else {
            None
        };
        chip = chip.children(mark.map(|(icon, label)| {
            row()
                .role("img")
                .label(label)
                .child(icons::draw(icon, 16.0, rgb(0xb5bac1)))
        }));
    }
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
        let viewers_key = format!("{tile_key}/viewers");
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
            // The names give way where the tile is narrow, as in the
            // strip.
            let ground = rgb(0x111214).alpha(0.7);
            let names = text(&viewers)
                .font(type_::SMALL)
                .color(rgb(0xffffff))
                .truncate()
                .shrink();
            let names = el()
                .key(viewers_key)
                .shrink()
                .px(8.0)
                .py(2.0)
                .radius(10.0)
                .fill(ground)
                .child(names);
            bottom = bottom.child(names);
        }
    }
    tile = tile.child(bottom);
    let alongside = watch.is_some() && !voice.watching.is_empty();
    // A phone has no second window to pop one out into.
    let pop_out = (width >= 160.0 && !w.compact()).then(|| stage.tile_of(slot));
    // Labelled while the labels fit across the tile; else icons, named by
    // their tooltips.
    let labels = [
        watch.as_ref().map(|_| tr("Watch stream")),
        stop.as_ref().map(|_| tr("Stop watching")),
    ];
    let wanted = labels
        .iter()
        .flatten()
        .map(|label| label_width(label) + 6.0)
        .sum::<f32>()
        + if alongside { 32.0 } else { 0.0 }
        + if pop_out.is_some() { 32.0 } else { 0.0 };
    let compact = wanted > width - 16.0;
    let mut top = row()
        .absolute(8.0, 8.0)
        .w(width - 16.0)
        .gap(6.0)
        .items_center()
        .justify_end();
    let mut any = false;
    if let Some(id) = &watch {
        any = true;
        if alongside {
            let alongside = id.clone();
            top = top.child(
                w.tapped(glass_icon(
                    look,
                    format!("voice/watch-alongside/{id}"),
                    &WATCH_ALONGSIDE,
                    tr("Start watching multiple streams"),
                ))
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::WatchAlongside(alongside.clone()));
                }),
            );
        }
        let user = id.clone();
        let button = if compact {
            icon_face(
                format!("voice/watch/{id}"),
                &WATCH,
                tr("Watch stream"),
                look.danger,
                look.on_danger,
            )
        } else {
            pill(tr("Watch stream"), look.danger, look.on_danger)
                .key(format!("voice/watch/{id}"))
                .role("button")
                .label(tr("Watch stream"))
                .focusable(true)
                // Its words in the middle where a finger makes it taller.
                .center()
        };
        top = top.child(w.tapped(button).on_press(move |w: &mut Window| {
            w.areas.calls.focus = Some(Focus::Stream(user.clone()));
            w.dispatch(Action::Voice(Command::Watch(user.clone())));
        }));
    }
    if let Some(id) = &stop {
        any = true;
        let user = id.clone();
        let key = format!("voice/stop-watch/{id}");
        let button = if compact {
            glass_icon(look, key, &STOP_WATCHING, tr("Stop watching"))
        } else {
            glass_face(look, key, tr("Stop watching"))
        };
        top = top.child(w.tapped(button).on_press(move |w: &mut Window| {
            w.dispatch(Action::Voice(Command::StopWatching(user.clone())));
        }));
    }
    if large && zooms {
        any = true;
        top = top
            .child(
                w.tapped(glass(look, "stage/zoom-in".into(), tr("Zoom in"), |w| {
                    let zoom = &mut w.areas.calls.zoom;
                    *zoom = (zoom.max(1.0) + 0.25).min(5.0);
                })),
            )
            .child(
                w.tapped(glass(look, "stage/zoom-out".into(), tr("Zoom out"), |w| {
                    let zoom = &mut w.areas.calls.zoom;
                    *zoom = (*zoom - 0.25).max(1.0);
                })),
            );
    }
    if large && (zooms || stop.is_some()) {
        any = true;
        top = top.child(w.tapped(glass(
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
        )));
    }
    if let Some(tile_focus) = pop_out {
        any = true;
        let key = format!("stage/pop-out/{place}");
        let label = super::popout::label(w, &tile_focus);
        let button = glass_icon(look, key, &POP_OUT, label);
        top = top.child(button.on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            super::popout::pop(w, tx, tile_focus.clone());
        }));
    }
    if any {
        // What a watched or filmed tile offers shows under the pointer;
        // Watch stream always, and all of it where there's no pointer.
        if watch.is_none() && !w.compact() {
            tile = tile.hover_group();
            top = top.group_opacity(0.0, 1.0);
        }
        tile = tile.child(top);
    }
    tile
}

/// A camera shows unless this account disabled it for them.
fn stage_layout_camera(w: &Window, person: &Participant) -> bool {
    stage::camera_shown(person, Some(&w.areas.calls.disabled_video))
        && !(person.local && w.areas.calls.hide_own_camera)
}
