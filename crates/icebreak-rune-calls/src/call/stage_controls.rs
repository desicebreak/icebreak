//! The controls under the stage, as round buttons: mute and deafen, the
//! camera, Go Live, the soundboard, More Options and leave.

use icebreak_app_state::Action;
use icebreak_model::voice::{CameraPhase, Command, Phase};
use icebreak_text::i18n::tr;
use rune::{El, Icon, row};

use super::{
    Press,
    popups::{Popup, open, open_above, route, shows_above, stream::share},
    pressing, ready,
};
use icebreak_rune_kit::{icons, mobile::TAP, window::Window};

/// How a round button shows.
#[derive(Clone, Copy)]
enum Shown {
    Rest,
    /// What it does is on, or what it opens is open.
    On,
    /// The microphone or the sound is off.
    Off,
}

impl Shown {
    fn on(on: bool) -> Self {
        if on { Self::On } else { Self::Rest }
    }

    fn off(off: bool) -> Self {
        if off { Self::Off } else { Self::Rest }
    }
}

/// One of the round buttons: greyed without `press`, and `label` its tip and
/// what a screen reader says.
fn round(
    w: &Window,
    key: &str,
    icon: &'static Icon,
    label: &str,
    shown: Shown,
    press: Press,
) -> El {
    let look = &w.look;
    let (side, glyph) = sides(w);
    let (ground, ink) = match shown {
        Shown::Rest => (look.raised, look.text),
        Shown::On => (look.accent, look.on_accent),
        Shown::Off => (look.danger.alpha(0.2), look.danger),
    };
    let enabled = press.is_some();
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .size(side, side)
        .center()
        .radius(side / 2.0)
        .fill(if enabled { ground } else { ground.alpha(0.5) })
        .child(icons::draw(icon, glyph, ink));
    if let Some(press) = press {
        button = button
            .hover(match shown {
                Shown::Rest => look.hover,
                Shown::On => look.accent.alpha(0.85),
                Shown::Off => look.danger.alpha(0.3),
            })
            .on_press(move |w: &mut Window| press(w));
    }
    button
}

/// Between two buttons, and from the row to the window's edges. A phone
/// with every button has them closer, so they share one row.
fn between(w: &Window) -> f32 {
    match (w.compact(), count(w)) {
        (false, _) => 12.0,
        (true, ..=7) => 8.0,
        (true, _) => 4.0,
    }
}

/// How many buttons [`controls`] draws, a plugin's aside.
fn count(w: &Window) -> u8 {
    let voice = &w.client.state().voice;
    // Mute, deafen, More Options and leave are always there.
    4 + u8::from(voice.can_film)
        + u8::from(super::can_share(w) || voice.sharing.is_some())
        + u8::from(route::routes(w).is_some())
        + u8::from(voice.soundboard.is_some())
}

/// A button's side and its icon's. On a phone it's as large as lets them
/// share one row, up to a size a thumb finds without looking.
fn sides(w: &Window) -> (f32, f32) {
    if !w.compact() {
        return (48.0, 22.0);
    }
    let count = f32::from(count(w));
    let room = w.mobile.layout().width - between(w) * (count + 1.0);
    let side = (room / count).floor().clamp(TAP, 56.0);
    (side, (side * 0.46).round())
}

/// Mute, deafen, the camera and Go Live where there are any, where it's
/// heard, the soundboard, More Options and leave, wrapping onto a second row
/// where there are more than fit.
pub fn controls(w: &Window) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let ok = ready(voice);
    let blocked = voice.speaking_blocked();
    let (muted, deafened) = (voice.muted, voice.deafened);
    let mic_off = muted || blocked;
    let mut controls = row()
        .key("stage/controls")
        .w_full()
        .flex_wrap()
        .justify_center()
        .items_center()
        .gap(between(w))
        .px(between(w))
        .py(10.0)
        .child(round(
            w,
            "stage/mute",
            if mic_off {
                &icons::MIC_OFF
            } else {
                &icons::MIC
            },
            if blocked {
                tr("Speaking is restricted in this channel")
            } else if muted {
                tr("Unmute")
            } else {
                tr("Mute")
            },
            Shown::off(mic_off),
            (ok && !blocked)
                .then(|| pressing(move |w| w.dispatch(Action::Voice(Command::Mute(!muted)))))
                .flatten(),
        ))
        .child(
            round(
                w,
                "stage/deafen",
                if deafened {
                    &icons::HEADPHONE_OFF
                } else {
                    &icons::HEADPHONES
                },
                if deafened {
                    tr("Undeafen")
                } else {
                    tr("Deafen")
                },
                Shown::off(deafened),
                ok.then(|| {
                    pressing(move |w| w.dispatch(Action::Voice(Command::Deafen(!deafened))))
                })
                .flatten(),
            )
            .on_secondary_press(|w: &mut Window, _, _: &mut rune::Tx| {
                open_above(w, Popup::Output, "stage/deafen");
            }),
        );
    if voice.can_film {
        let on = voice.camera_phase != CameraPhase::Off;
        controls = controls.child(round(
            w,
            "stage/camera",
            if on { &icons::VIDEO } else { &icons::VIDEO_OFF },
            if voice.camera_phase == CameraPhase::Starting {
                tr("Starting camera...")
            } else if on {
                tr("Turn off camera")
            } else {
                tr("Turn on camera")
            },
            Shown::on(on),
            ok.then(|| {
                pressing(|w| {
                    let off = w.client.state().voice.camera_phase == CameraPhase::Off;
                    w.dispatch(Action::Voice(Command::Video(off)));
                })
            })
            .flatten(),
        ));
    }
    let sharing = voice.sharing.is_some();
    if super::can_share(w) || sharing {
        controls = controls.child(round(
            w,
            "stage/share",
            &icons::SCREEN_SHARE,
            if sharing {
                tr("Stream Settings")
            } else {
                tr("Share your screen")
            },
            // Lit from the press, while what can be shared is listed.
            Shown::on(sharing || w.areas.calls.popup_above == Some("stage/share")),
            ok.then(|| pressing(|w| share(w, "stage/share"))).flatten(),
        ));
    }
    if let Some(routes) = route::routes(w) {
        controls = controls.child(round(
            w,
            "stage/route",
            route::icon(&routes),
            tr("Sound output"),
            Shown::on(w.areas.calls.popup == Some(Popup::Route)),
            pressing(|w| open(w, Popup::Route)),
        ));
    }
    if voice.soundboard.is_some() {
        controls = controls.child(
            round(
                w,
                "stage/soundboard",
                &icons::SOUNDBOARD,
                tr("Open Soundboard"),
                Shown::on(shows_above(w, Popup::Soundboard, "stage/soundboard")),
                ok.then(|| pressing(|w| open_above(w, Popup::Soundboard, "stage/soundboard")))
                    .flatten(),
            )
            .on_secondary_press(|w: &mut Window, _, _: &mut rune::Tx| {
                open_above(w, Popup::SoundboardVolume, "stage/soundboard");
            }),
        );
    }
    controls = controls.child(round(
        w,
        "stage/more",
        &icons::ELLIPSIS,
        tr("More Options"),
        Shown::on(w.areas.calls.popup == Some(Popup::MoreOptions)),
        pressing(|w| open(w, Popup::MoreOptions)),
    ));
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_call_actions(w) {
        controls = controls.child(extra);
    }
    let leave: Press = (voice.phase != Phase::Leaving)
        .then(|| pressing(|w| w.dispatch(Action::Voice(Command::Leave))))
        .flatten();
    let enabled = leave.is_some();
    let (side, glyph) = sides(w);
    let mut button = row()
        .key("stage/leave")
        .role("button")
        .label(tr("Leave voice"))
        .help(tr("Leave voice"))
        .focusable(enabled)
        .size(if w.compact() { side } else { side * 1.4 }, side)
        .center()
        .radius(side / 2.0)
        .fill(look.danger)
        .hover(look.danger.alpha(0.85))
        .child(icons::draw(&icons::PHONE_OFF, glyph, look.on_danger));
    if let Some(press) = leave {
        button = button.on_press(move |w: &mut Window| press(w));
    }
    controls.child(button)
}
