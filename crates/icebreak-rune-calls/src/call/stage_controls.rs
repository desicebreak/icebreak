//! The controls under the stage, in this order: mute and deafen, the
//! soundboard, the camera, Go Live, More Options and leave.

use icebreak_app_state::Action;
use icebreak_model::voice::Phase;
use icebreak_model::voice::{CameraPhase, Command};
use icebreak_text::i18n::tr;
use rune::{El, row};

use super::{
    control,
    popups::{Popup, open, stream::share},
    pressing, ready,
};
use icebreak_rune_kit::{
    widgets::{Kind, button},
    window::Window,
};

/// The controls' height under the stage.
pub const HEIGHT: f32 = 76.0;

/// The controls under the stage, in this order: mute and deafen, the
/// camera, Go Live, the soundboard, More Options and leave.
pub fn controls(w: &Window) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let ok = ready(voice);
    let blocked = voice.speaking_blocked();
    let mic_off = voice.muted || blocked;
    let mic_label = if blocked {
        tr("Speaking is restricted in this channel")
    } else if voice.muted {
        tr("Unmute")
    } else {
        tr("Mute")
    };
    let (muted, deafened) = (voice.muted, voice.deafened);
    let mut controls = row()
        .key("stage/controls")
        .w_full()
        .h(HEIGHT)
        .justify_center()
        .items_center()
        .gap(10.0)
        .px(12.0)
        .child(control(
            look,
            "stage/mute",
            mic_label,
            mic_off,
            (ok && !blocked)
                .then(|| pressing(move |w| w.dispatch(Action::Voice(Command::Mute(!muted)))))
                .flatten(),
        ))
        .child(
            control(
                look,
                "stage/deafen",
                if deafened {
                    tr("Undeafen")
                } else {
                    tr("Deafen")
                },
                deafened,
                ok.then(|| {
                    pressing(move |w| w.dispatch(Action::Voice(Command::Deafen(!deafened))))
                })
                .flatten(),
            )
            .on_secondary_press(|w: &mut Window, _, _: &mut rune::Tx| open(w, Popup::Output)),
        );
    if voice.soundboard.is_some() {
        controls = controls.child(
            control(
                look,
                "stage/soundboard",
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
    if voice.can_film {
        let on = voice.camera_phase != CameraPhase::Off;
        let label = if voice.camera_phase == CameraPhase::Starting {
            tr("Starting camera...")
        } else if on {
            tr("Turn off camera")
        } else {
            tr("Turn on camera")
        };
        controls = controls.child(control(
            look,
            "stage/camera",
            label,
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
        controls = controls.child(control(
            look,
            "stage/share",
            if sharing {
                tr("Stream Settings")
            } else {
                tr("Share your screen")
            },
            sharing || w.areas.calls.share_above == Some("stage/share"),
            ok.then(|| pressing(|w| share(w, "stage/share"))).flatten(),
        ));
    }
    controls = controls.child(control(
        look,
        "stage/more",
        tr("More Options"),
        w.areas.calls.popup == Some(Popup::MoreOptions),
        pressing(|w| open(w, Popup::MoreOptions)),
    ));
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_call_actions(w) {
        controls = controls.child(extra);
    }
    controls.child(button(
        look,
        "stage/leave",
        tr("Leave voice"),
        Kind::Danger,
        (voice.phase != Phase::Leaving).then_some(
            (|w: &mut Window| w.dispatch(Action::Voice(Command::Leave))) as fn(&mut Window),
        ),
    ))
}
