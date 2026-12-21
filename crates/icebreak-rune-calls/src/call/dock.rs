//! The call's dock above the account's card: what the connection is doing
//! and for how long, its channel's line (which opens the call), and
//! leaving; who's in the call, with their marks, when Settings turn the list
//! on; while sharing, that it's live; noise suppression and the soundboard,
//! camera and share buttons, which wrap in a narrow sidebar; and what went
//! wrong, with a way to dismiss it.

use icebreak_model::voice::{Participant, SharePhase, Sharing};
use std::time::{Duration, Instant};

use icebreak_app_state::Action;
use icebreak_model::voice::{
    CameraPhase, Command, NO_CAMERA_ENCODING, NO_HARDWARE_ENCODING, Phase,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, PointerPress, col, row, text};

use super::{
    control,
    popups::{Popup, device, open, person},
    pressing, ready,
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    widgets::{Kind, avatar, line, small_button},
    window::Window,
};

/// How many people the dock lists before "and N more".
const LISTED: usize = 8;

/// The call's clock starts as it connects and stops as it ends, by its
/// room.
pub fn time_call(w: &mut Window) {
    let voice = &w.client.state().voice;
    let timed = matches!(voice.phase, Phase::Connected | Phase::Reconnecting)
        .then(|| voice.room.clone())
        .flatten();
    let since = &mut w.areas.calls.since;
    let same = match (&*since, &timed) {
        (Some((room, _)), Some(timed)) => room == timed,
        (None, None) => true,
        _ => false,
    };
    if !same {
        *since = timed.map(|room| (room, Instant::now()));
    }
}

/// `0:42`, `12:05`, or `1:02:03`.
fn elapsed(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The words of the connection's state.
pub fn status(w: &Window) -> &'static str {
    let state = w.client.state();
    match state.voice.phase {
        Phase::Disconnected => tr("Voice disconnected"),
        Phase::Joining => tr("Joining voice..."),
        Phase::Connected if state.preview => tr("Preview voice"),
        Phase::Connected => tr("Voice connected"),
        Phase::Reconnecting => tr("Reconnecting voice..."),
        Phase::Leaving => tr("Leaving voice..."),
    }
}

/// The dock, while there's a call or what went wrong with the last.
pub fn view(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let voice = &state.voice;
    let active = voice.active();
    if !active && voice.error.is_none() {
        return None;
    }
    let ok = ready(voice);
    let tone = match voice.phase {
        Phase::Connected => rgb(0x43b581),
        Phase::Disconnected => look.danger,
        _ => look.accent,
    };
    let mut head = row().w_full().gap(6.0).items_center().child(
        text(status(w))
            .font(type_::NAME)
            .color(tone)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
    );
    if let Some((_, since)) = &w.areas.calls.since {
        head = head.child(
            text(elapsed(since.elapsed()))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    // The status, as the signal, opens the connection's details.
    let measured = super::details::measured(w);
    let mut status = col().key("voice/status").grow(1.0).min_w(0.0).child(head);
    if measured {
        status = status
            .role("button")
            .label(tr("Connection"))
            .focusable(true)
            .on_press(|w: &mut Window| open(w, Popup::Link));
    }
    if active {
        status = status.child(detail_line(w));
    }
    // The status keeps the room beside Leave voice; the noise switch, which
    // took it all in the sidebar's width, is with the other buttons.
    let mut top = row().w_full().gap(6.0).items_center().child(status);
    if active {
        top = top.child(control(
            look,
            "voice/leave",
            tr("Leave voice"),
            false,
            (voice.phase != Phase::Leaving)
                .then(|| pressing(|w| w.dispatch(Action::Voice(Command::Leave))))
                .flatten(),
        ));
    }
    let mut dock = col()
        .key("voice/dock")
        .w_full()
        .px(8.0)
        .py(8.0)
        .gap(6.0)
        .fill(look.rail);
    if active && let Some(sharing) = &voice.sharing {
        dock = dock.child(sharing_line(w, sharing));
    }
    dock = dock.child(top);
    if active
        && w.prefs.value::<bool>("dock_people").unwrap_or(false)
        && let Some(people) = people(w)
    {
        dock = dock.child(people);
    }
    if active {
        dock = dock.child(devices_row(w, ok)).child(buttons(w, ok));
    }
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_voice_panel(w) {
        dock = dock.child(extra);
    }
    let note = |words: &str, ink| text(words).font(type_::SMALL).color(ink).w_full().wrap();
    if let Some(error) = &voice.error {
        // The errors worded here; the rest come as services word them.
        let error = match error.as_str() {
            NO_HARDWARE_ENCODING => tr(NO_HARDWARE_ENCODING),
            NO_CAMERA_ENCODING => tr(NO_CAMERA_ENCODING),
            error => error,
        };
        dock = dock.child(
            note(error, look.danger)
                .key("voice/error")
                .fill(look.danger.alpha(0.2))
                .padding(6.0)
                .radius(6.0),
        );
    } else if let Some(warning) = &voice.warning {
        dock = dock.child(note(warning, look.accent));
    }
    if voice
        .sharing
        .as_ref()
        .is_some_and(|sharing| sharing.gpu_encoding_fallback)
    {
        dock = dock.child(note(
            tr("GPU encoding is unavailable for this stream. Using H.264 on the CPU."),
            look.accent,
        ));
    }
    if voice.error.is_some() {
        dock = dock.child(small_button(
            look,
            "voice/dismiss-error",
            tr("Dismiss"),
            Kind::Plain,
            |w| w.dispatch(Action::DismissVoiceError),
        ));
    }
    Some(col().w_full().child(line(look)).child(dock))
}

/// The call's channel and how it's secured; a click opens the call, as
/// Discord's link under "Voice Connected" does.
fn detail_line(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let voice = &state.voice;
    let detail = if state.preview {
        i18n::fill(tr("{} · Sample"), &[&voice.name])
    } else if voice.end_to_end {
        i18n::fill(tr("{} · End-to-end encrypted"), &[&voice.name])
    } else {
        i18n::fill(tr("{} · Secure connection"), &[&voice.name])
    };
    let line = text(detail)
        .font(type_::SMALL)
        .color(look.secondary)
        .truncate();
    if voice.room.is_none() {
        return row().child(line);
    }
    row()
        .key("voice/dock-room")
        .role("button")
        .label(&voice.name)
        .focusable(true)
        .on_press(|w: &mut Window| w.dispatch(Action::GoToCall))
        .child(line)
}

/// This account's screen in the dock: LIVE, or how it's starting, and whom
/// it streams to; and stopping it.
fn sharing_line(w: &Window, sharing: &Sharing) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let live = sharing.phase == SharePhase::Live;
    let watchers = sharing.viewers.len();
    let words = if !live {
        super::share_status(voice).to_owned()
    } else if watchers > 0 {
        i18n::fill(
            tr("Streaming to {0} · {1} watching"),
            &[&voice.name, &watchers],
        )
    } else {
        i18n::fill(tr("Streaming to {}"), &[&voice.name])
    };
    row()
        .key("voice/sharing-line")
        .w_full()
        .gap(6.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(sharing.source_title.as_deref().unwrap_or(tr("Your screen")))
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(text(words).font(type_::SMALL).color(look.muted).truncate()),
        )
        .child(control(
            look,
            "voice/stop-sharing",
            tr("Stop sharing"),
            false,
            pressing(|w| w.dispatch(Action::Voice(Command::StopLive))),
        ))
}

/// Who else is in the call, under the dock's status: the first eight and
/// how many more. The named list is Icebreak's own (Discord's panel has only
/// an opt-in row of faces); like that row it leaves this account out, and
/// alone in the call there's no list.
fn people(w: &Window) -> Option<El> {
    let voice = &w.client.state().voice;
    let others = || voice.participants.iter().filter(|person| !person.local);
    let count = others().count();
    if count == 0 {
        return None;
    }
    let mut list = col().key("voice/people").w_full().gap(2.0);
    for person in others().take(LISTED) {
        list = list.child(person_row(w, person));
    }
    let more = count.saturating_sub(LISTED);
    if more > 0 {
        list = list.child(
            text(format!("and {more} more"))
                .font(type_::SMALL)
                .color(w.look.muted)
                .pl(30.0),
        );
    }
    Some(list)
}

/// Someone in the call: their picture, their name, bold while they speak,
/// and their mic and headphone marks. A click opens their card, a right
/// click their voice menu.
fn person_row(w: &Window, person: &Participant) -> El {
    let look = &w.look;
    let speaking = super::speaking(person);
    let ink = if speaking { look.text } else { look.secondary };
    let ring = if speaking { rgb(0x43b581) } else { look.rail };
    let mut line = row()
        .w_full()
        .gap(6.0)
        .items_center()
        .child(avatar(
            w,
            person.avatar.as_deref(),
            &person.user,
            20.0,
            None,
            ring,
        ))
        .child(
            text(&person.user)
                .font(if speaking { type_::NAME } else { type_::ROW })
                .color(if person.connected {
                    ink
                } else {
                    ink.alpha(0.5)
                })
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    let mark = |glyph: &str, server: bool| {
        text(glyph)
            .font(type_::SMALL)
            .color(if server { look.danger } else { look.muted })
    };
    if person.speaking_blocked {
        line = line.child(mark(tr("Speaking restricted"), true));
    } else if person.muted || person.deafened {
        line = line.child(mark(tr("Muted"), person.server_muted));
    }
    if person.deafened {
        line = line.child(mark(tr("Deafened"), person.server_deafened));
    }
    let (user, menu_user) = (person.person.clone(), person.id.clone());
    line.key(format!("dock/person/{}", person.id))
        .role("button")
        .label(&person.user)
        .focusable(true)
        .radius(4.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::ShowProfile {
                user: user.clone(),
                large: false,
            });
        })
        .on_secondary_press(move |w: &mut Window, at: PointerPress, _| {
            person::open(w, &menu_user, at);
        })
}

/// Mute and deafen, each with its device menu; right-clicking deafen opens
/// the output menu, as Discord's does.
fn devices_row(w: &Window, ok: bool) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let (muted, deafened) = (voice.muted, voice.deafened);
    let when = |f: fn(&mut Window)| ok.then(|| pressing(f)).flatten();
    row()
        .w_full()
        .gap(4.0)
        .child(
            control(
                look,
                "voice/mute",
                if muted { tr("Unmute") } else { tr("Mute") },
                muted,
                pressing(move |w| w.dispatch(Action::Voice(Command::Mute(!muted)))),
            )
            .grow(1.0),
        )
        .child(control(
            look,
            "voice/input",
            tr("Input"),
            w.areas.calls.popup == Some(Popup::Input),
            when(|w| open(w, Popup::Input)),
        ))
        .child(
            control(
                look,
                "voice/deafen",
                if deafened {
                    tr("Undeafen")
                } else {
                    tr("Deafen")
                },
                deafened,
                pressing(move |w| w.dispatch(Action::Voice(Command::Deafen(!deafened)))),
            )
            .grow(1.0)
            .on_secondary_press(|w: &mut Window, _, _| open(w, Popup::Output)),
        )
        .child(control(
            look,
            "voice/output",
            tr("Output"),
            w.areas.calls.popup == Some(Popup::Output),
            when(|w| open(w, Popup::Output)),
        ))
}

/// The noise switch and the soundboard, camera and share buttons. They wrap
/// onto a second line rather than run past the sidebar's edge.
fn buttons(w: &Window, ok: bool) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let can_share = super::can_share(w);
    let sharing = voice.sharing.is_some();
    let mut buttons = row().key("voice/buttons").w_full().gap(4.0).flex_wrap();
    let discord = voice.room.as_deref().is_some_and(|room| {
        icebreak_model::network::Network::of(room) == icebreak_model::network::Network::Discord
    });
    if discord {
        let on = w.prefs.voice.noise_suppression != icebreak_audio::noise::Suppressor::Off;
        buttons = buttons.child(control(
            look,
            "voice/noise",
            if on {
                tr("Turn off noise suppression")
            } else {
                tr("Turn on noise suppression")
            },
            !on,
            pressing(device::toggle_noise),
        ));
    }
    if voice.soundboard.is_some() {
        buttons = buttons.child(
            control(
                look,
                "voice/soundboard",
                tr("Open Soundboard"),
                w.areas.calls.popup == Some(Popup::Soundboard),
                ok.then(|| pressing(|w| open(w, Popup::Soundboard)))
                    .flatten(),
            )
            .on_secondary_press(|w: &mut Window, _, _| open(w, Popup::SoundboardVolume)),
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
        buttons = buttons.child(control(
            look,
            "voice/camera",
            label,
            on,
            ok.then(|| {
                pressing(move |w| {
                    // A click while the camera starts cancels it.
                    let off = w.client.state().voice.camera_phase == CameraPhase::Off;
                    w.dispatch(Action::Voice(Command::Video(off)));
                })
            })
            .flatten(),
        ));
    }
    if can_share || sharing {
        let label = if sharing {
            tr("Stream Settings")
        } else {
            tr("Share your screen")
        };
        buttons = buttons.child(control(
            look,
            "voice/share",
            label,
            sharing,
            ok.then(|| pressing(|w| open(w, Popup::Share))).flatten(),
        ));
    }
    buttons
}
