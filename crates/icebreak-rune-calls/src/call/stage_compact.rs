//! The call's screen on a phone (the compact layout): the connection's
//! line over the stage, and round buttons under it, each a finger wide,
//! wrapping onto a second row where there are more than fit.

use icebreak_app_state::Action;
use icebreak_model::voice::{CameraPhase, Command, Phase};
use icebreak_text::i18n::tr;
use rune::{El, Icon, col, row, text};

use super::{
    Press, dock,
    popups::{Popup, open, route, stream::share},
    pressing, ready,
};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    window::Window,
};

/// A control's side: more than the least a finger presses, so a thumb finds
/// it without looking.
pub const SIDE: f32 = 56.0;

/// The connection's line: the signal and what the call is doing, which open
/// its details, and noise suppression. The dock has both on the desktop,
/// which a phone's call screen doesn't show.
pub fn status(w: &Window) -> El {
    let mut line = row()
        .key("stage/status")
        .w_full()
        .px(16.0)
        .pt(4.0)
        .items_center()
        .child(w.tapped(dock::status_row(w)));
    if let Some(noise) = dock::noise_button(w) {
        line = line.child(noise);
    }
    let mut status = col().w_full().child(line);
    if let Some(warning) = &w.client.state().voice.warning {
        status = status.child(note(w, warning.clone()));
    }
    for refused in refused(w) {
        status = status.child(note(w, refused.to_owned()));
    }
    status
}

fn note(w: &Window, words: String) -> El {
    text(words)
        .font(type_::SMALL)
        .color(w.look.accent)
        .w_full()
        .px(16.0)
        .wrap()
}

/// What a refused permission costs the call, in plain words.
fn refused(w: &Window) -> impl Iterator<Item = &'static str> {
    let desktop = w.around.desktop();
    let microphone = (!desktop.microphone_allowed()).then(|| {
        tr("Icebreak may not use the microphone, so others can't hear you. Allow it in the system's settings, then join again.")
    });
    let notification = desktop
        .calls()
        .is_some_and(|calls| !calls.notification_allowed())
        .then(|| {
            tr("Notifications are off for Icebreak, so a locked phone shows no mute or leave button. Allow them in the system's settings.")
        });
    microphone.into_iter().chain(notification)
}

/// One of the round buttons: lit while `on`, greyed without `press`, and
/// `label` what a screen reader says.
fn round(look: &Look, key: &str, icon: &'static Icon, label: &str, on: bool, press: Press) -> El {
    let (ground, ink) = if on {
        (look.accent, look.on_accent)
    } else {
        (look.raised, look.text)
    };
    let enabled = press.is_some();
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .size(SIDE, SIDE)
        .center()
        .radius(SIDE / 2.0)
        .fill(if enabled { ground } else { ground.alpha(0.5) })
        .child(icons::draw(icon, 26.0, ink));
    if let Some(press) = press {
        button = button
            .hover(ground.mix(look.text, 0.08))
            .on_press(move |w: &mut Window| press(w));
    }
    button
}

/// Mute, deafen, the camera and Go Live where there are any, where it's
/// heard, the soundboard, More Options and leave.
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
        .gap(12.0)
        .px(12.0)
        .py(10.0)
        .child(round(
            look,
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
            mic_off,
            (ok && !blocked)
                .then(|| pressing(move |w| w.dispatch(Action::Voice(Command::Mute(!muted)))))
                .flatten(),
        ))
        .child(round(
            look,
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
            deafened,
            ok.then(|| pressing(move |w| w.dispatch(Action::Voice(Command::Deafen(!deafened)))))
                .flatten(),
        ));
    if voice.can_film {
        let on = voice.camera_phase != CameraPhase::Off;
        controls = controls.child(round(
            look,
            "stage/camera",
            if on { &icons::VIDEO } else { &icons::VIDEO_OFF },
            if voice.camera_phase == CameraPhase::Starting {
                tr("Starting camera...")
            } else if on {
                tr("Turn off camera")
            } else {
                tr("Turn on camera")
            },
            on,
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
            look,
            "stage/share",
            &icons::SCREEN_SHARE,
            if sharing {
                tr("Stream Settings")
            } else {
                tr("Share your screen")
            },
            sharing,
            ok.then(|| pressing(|w| share(w, "stage/share"))).flatten(),
        ));
    }
    if let Some(routes) = route::routes(w) {
        controls = controls.child(round(
            look,
            "stage/route",
            route::icon(&routes),
            tr("Sound output"),
            w.areas.calls.popup == Some(Popup::Route),
            pressing(|w| open(w, Popup::Route)),
        ));
    }
    if voice.soundboard.is_some() {
        controls = controls.child(
            round(
                look,
                "stage/soundboard",
                &icons::SOUNDBOARD,
                tr("Open Soundboard"),
                w.areas.calls.popup == Some(Popup::Soundboard),
                ok.then(|| pressing(|w| open(w, Popup::Soundboard)))
                    .flatten(),
            )
            .on_secondary_press(|w: &mut Window, _, _: &mut rune::Tx| {
                open(w, Popup::SoundboardVolume);
            }),
        );
    }
    controls = controls.child(round(
        look,
        "stage/more",
        &icons::ELLIPSIS,
        tr("More Options"),
        w.areas.calls.popup == Some(Popup::MoreOptions),
        pressing(|w| open(w, Popup::MoreOptions)),
    ));
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_call_actions(w) {
        controls = controls.child(extra);
    }
    let leave: Press = (voice.phase != Phase::Leaving)
        .then(|| pressing(|w| w.dispatch(Action::Voice(Command::Leave))))
        .flatten();
    let enabled = leave.is_some();
    let mut button = row()
        .key("stage/leave")
        .role("button")
        .label(tr("Leave voice"))
        .help(tr("Leave voice"))
        .focusable(enabled)
        .size(SIDE, SIDE)
        .center()
        .radius(SIDE / 2.0)
        .fill(look.danger)
        .child(icons::draw(&icons::PHONE_OFF, 26.0, look.on_danger));
    if let Some(press) = leave {
        button = button.on_press(move |w: &mut Window| press(w));
    }
    controls.child(button)
}
