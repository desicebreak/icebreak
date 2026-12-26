//! What a playing video or sound is controlled with: play and pause, where
//! it is and how long it lasts, a track to drag, its volume, and a video's
//! full screen.

use icebreak_app_state::Action;
use icebreak_model::chat::{Video, VideoCommand};
use icebreak_rune_kit::{icons, look::type_, window::Window};
use icebreak_text::i18n::tr;
use rune::{Color, El, row, text};

use crate::call::slider;

/// How finely the track is dragged.
const STEPS: u32 = 1000;
/// The bar's height, and its buttons' and icons'.
const HEIGHT: f32 = 40.0;
const BUTTON: f32 = 30.0;
const GLYPH: f32 = 18.0;
const VOLUME: f32 = 56.0;
/// The least room the time and the volume's track are shown in, beside the
/// track the bar can't do without.
const TIMED: f32 = 220.0;
const VOLUMED: f32 = 300.0;
/// The same for the time where buttons are as large as a finger: a phone shows
/// it in full screen, not over a message's picture.
const TIMED_TOUCH: f32 = 330.0;

/// The bar's row for `video`, `at_ms` in, `room` wide, drawn in `ink`.
/// `toggles` says whether it has the button that plays and pauses.
pub(super) fn bar(
    w: &Window,
    video: &Video,
    at_ms: u64,
    room: f32,
    ink: Color,
    toggles: bool,
) -> El {
    let look = &w.look;
    let (item, index) = (&video.item, video.index);
    let button = (w.tap(BUTTON), GLYPH);
    let lasts = video.duration_ms.unwrap_or(0);
    let step = match w.playback.seeking {
        Some(step) => step,
        None => (at_ms.min(lasts) * u64::from(STEPS))
            .checked_div(lasts)
            .unwrap_or(0) as u32,
    };
    let at_ms = match w.playback.seeking {
        Some(step) => lasts * u64::from(step) / u64::from(STEPS),
        None => at_ms,
    };
    let mut bar = row()
        .key(format!("media/controls/{item}/{index}"))
        .w_full()
        .h(w.tap(HEIGHT))
        .px(6.0)
        .gap(6.0)
        .items_center();
    if toggles {
        let playing = video.playing;
        let words = if playing { tr("Pause") } else { tr("Play") };
        bar = bar.child(icons::ghost_button(
            look,
            format!("media/toggle/{item}/{index}"),
            if video.loading {
                &icons::ELLIPSIS
            } else if playing {
                &icons::PAUSE
            } else {
                &icons::PLAY
            },
            words,
            button,
            ink,
            Some(toggle),
        ));
    }
    if room >= if w.fingers() { TIMED_TOUCH } else { TIMED } {
        let words = if lasts > 0 {
            format!("{} / {}", clock(at_ms), clock(lasts))
        } else {
            clock(at_ms)
        };
        bar = bar.child(text(words).font(type_::SMALL).color(ink));
    }
    bar = bar.child(
        slider::track(
            w,
            format!("media/seek/{item}/{index}"),
            tr("Seek"),
            (step, STEPS),
            ink,
            move |w, step, done| {
                if lasts == 0 {
                    return;
                }
                if !done {
                    w.playback.seeking = Some(step);
                    return;
                }
                w.playback.seeking = None;
                let to = lasts * u64::from(step) / u64::from(STEPS);
                w.dispatch(Action::Video(VideoCommand::Seek(to)));
            },
        )
        .w(0.0)
        .grow(1.0),
    );
    let muted = video.muted || video.volume <= 0.0;
    let unmuted = !video.muted;
    bar = bar.child(icons::ghost_button(
        look,
        format!("media/mute/{item}/{index}"),
        if muted {
            &icons::VOLUME_OFF
        } else {
            &icons::VOLUME
        },
        if video.muted {
            tr("Unmute")
        } else {
            tr("Mute")
        },
        button,
        ink,
        Some(move |w: &mut Window| w.dispatch(Action::Video(VideoCommand::Mute(unmuted)))),
    ));
    // A phone has volume keys of its own.
    if room >= VOLUMED && !w.fingers() {
        let volume = if video.muted { 0.0 } else { video.volume };
        bar = bar.child(
            slider::track(
                w,
                format!("media/volume/{item}/{index}"),
                tr("Volume"),
                ((volume.clamp(0.0, 1.0) * 100.0).round() as u32, 100),
                ink,
                move |w, percent, _| {
                    if !unmuted {
                        w.dispatch(Action::Video(VideoCommand::Mute(false)));
                    }
                    w.dispatch(Action::Video(VideoCommand::Volume(percent as f32 / 100.0)));
                },
            )
            .w(VOLUME),
        );
    }
    if !video.audio {
        let full = w.playback.fullscreen;
        bar = bar.child(icons::ghost_button(
            look,
            format!("media/fullscreen/{item}/{index}"),
            if full {
                &icons::MINIMIZE
            } else {
                &icons::MAXIMIZE
            },
            if full {
                tr("Exit full screen")
            } else {
                tr("Full screen")
            },
            button,
            ink,
            Some(|w: &mut Window| w.playback.fullscreen = !w.playback.fullscreen),
        ));
    }
    bar
}

/// Plays what's paused, and the other way round.
pub(super) fn toggle(w: &mut Window) {
    let playing = w
        .client
        .state()
        .video
        .as_ref()
        .is_some_and(|video| video.playing);
    w.dispatch(Action::Video(if playing {
        VideoCommand::Pause
    } else {
        VideoCommand::Play
    }));
}

fn clock(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}
