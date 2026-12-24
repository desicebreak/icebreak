//! The call's dock above the account's card, drawn with Icebreak's icons as
//! the iced dock was: the signal, what the connection is doing, noise
//! suppression and leaving on one line, then the channel's line (which opens
//! the call) and for how long, which fit the default sidebar's width; who's
//! in the call, with their marks, when Settings turn the list
//! on; while sharing, that it's live; a line of soundboard, camera, share
//! and streamer mode buttons; and what went wrong, with a way to dismiss it.
//! Mute and deafen are the account card's.

use icebreak_model::voice::{Participant, SharePhase, Sharing};
use std::time::{Duration, Instant};

use icebreak_app_state::Action;
use icebreak_model::voice::{
    CameraPhase, Command, NO_CAMERA_ENCODING, NO_HARDWARE_ENCODING, Phase, Quality,
};
use icebreak_text::i18n::{self, tr};
use rune::{Color, El, Icon, PointerPress, col, row, text};

use super::{
    Press,
    popups::{Popup, device, open, person, stream::share},
    pressing, ready,
};
use icebreak_rune_kit::{
    icons,
    look::{Look, rgb, type_},
    ui::call::SHARE_CONTROL,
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
        w.areas.calls.last_call_secs = None;
    }
}

/// `0:42`, `12:05`, or `1:02:03`.
pub(super) fn elapsed(time: Duration) -> String {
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

/// The signal and what the connection is doing, which open its details once
/// the call measures it.
pub(super) fn status_row(w: &Window) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let tone = match voice.phase {
        Phase::Connected => rgb(0x43b581),
        Phase::Disconnected => look.danger,
        _ => look.accent,
    };
    // The status, as the signal before it, opens the connection's details.
    let measured = super::details::measured(w);
    let lead = if measured {
        let (icon, ink) = signal(look, voice.link_quality);
        icons::draw(icon, 20.0, ink)
    } else {
        icons::draw(&icons::VOLUME, 20.0, tone)
    };
    let mut status = row()
        .key("voice/status")
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .items_center()
        .child(lead)
        .child(
            text(status(w))
                .font(type_::NAME)
                .color(tone)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if measured {
        status = status
            .role("button")
            .label(tr("Connection"))
            .focusable(true)
            .on_press(|w: &mut Window| open(w, Popup::Link));
    }
    status
}

/// Turns noise suppression off and on, in a Discord call. Off shows red, so
/// it isn't forgotten.
pub(super) fn noise_button(w: &Window) -> Option<El> {
    let look = &w.look;
    if !(w.client.state().voice.active() && discord(w)) {
        return None;
    }
    let on = w.prefs.voice.noise_suppression != icebreak_audio::noise::Suppressor::Off;
    Some(icons::ghost_button(
        look,
        "voice/noise",
        if on {
            &icons::NOISE_BARS
        } else {
            &icons::NOISE_BARS_OFF
        },
        if on {
            tr("Turn off noise suppression")
        } else {
            tr("Turn on noise suppression")
        },
        (w.tap(32.0), 20.0),
        if on { look.secondary } else { look.danger },
        Some(device::toggle_noise),
    ))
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
    // The status, then noise suppression and Leave voice as icons, as the
    // iced dock had them.
    let mut top = row()
        .w_full()
        .items_center()
        .child(w.tapped(status_row(w)))
        .children(noise_button(w));
    if active {
        let leave = (voice.phase != Phase::Leaving)
            .then_some(|w: &mut Window| w.dispatch(Action::Voice(Command::Leave)));
        top = top.child(icons::ghost_button(
            look,
            "voice/leave",
            &icons::PHONE_OFF,
            tr("Leave voice"),
            (w.tap(32.0), 20.0),
            look.secondary,
            leave,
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
    if active {
        // The room's line and the call's time, under the status.
        let mut meta = row()
            .w_full()
            .pl(26.0)
            .gap(6.0)
            .items_center()
            .child(detail_line(w).grow(1.0).min_w(0.0));
        if let Some((_, since)) = &w.areas.calls.since {
            meta = meta.child(
                text(elapsed(since.elapsed()))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        dock = dock.child(meta);
    }
    if active
        && w.prefs.dock_people()
        && let Some(people) = people(w)
    {
        dock = dock.child(people);
    }
    if active && let Some(buttons) = buttons(w, ok) {
        dock = dock.child(buttons);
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
        dock = dock.child(w.tapped(small_button(
            look,
            "voice/dismiss-error",
            tr("Dismiss"),
            Kind::Plain,
            |w| w.dispatch(Action::DismissVoiceError),
        )));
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
    w.tapped(row().key("voice/dock-room"))
        .items_center()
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
        .gap(8.0)
        .items_center()
        .child(if live {
            super::tile_view::pill(tr("LIVE"), look.danger, look.on_danger)
        } else {
            icons::draw(&icons::SCREEN_SHARE, 20.0, look.accent)
        })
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
        .child(icons::ghost_button(
            look,
            "voice/stop-sharing",
            &icons::SCREEN_SHARE_OFF,
            tr("Stop sharing"),
            (w.tap(32.0), 20.0),
            look.secondary,
            Some(|w: &mut Window| w.dispatch(Action::Voice(Command::StopLive))),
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
    // The mic and headphone marks, red when a server set them.
    let mark = |icon: &'static Icon, label: &str, server: bool| {
        icons::draw(icon, 16.0, if server { look.danger } else { look.muted })
            .label(label)
            .help(label)
    };
    if person.speaking_blocked {
        line = line.child(mark(&icons::MIC_OFF, tr("Speaking restricted"), true));
    } else if person.muted || person.deafened {
        line = line.child(mark(&icons::MIC_OFF, tr("Muted"), person.server_muted));
    }
    if person.deafened {
        line = line.child(mark(
            &icons::HEADPHONE_OFF,
            tr("Deafened"),
            person.server_deafened,
        ));
    }
    let (user, menu_user) = (person.person.clone(), person.id.clone());
    w.tapped(line)
        .key(format!("dock/person/{}", person.id))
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
        .on_secondary_press(move |w: &mut Window, at: PointerPress, tx| {
            w.felt(tx);
            person::open(w, &menu_user, at);
        })
}

/// Whether the call is a Discord one, where noise suppression is Icebreak's.
fn discord(w: &Window) -> bool {
    w.client.state().voice.room.as_deref().is_some_and(|room| {
        icebreak_model::network::Network::of(room) == icebreak_model::network::Network::Discord
    })
}

/// The signal's bars and colour by the link's quality: grey while unknown.
fn signal(look: &Look, quality: Quality) -> (&'static Icon, Color) {
    match quality {
        Quality::Bad => (&icons::SIGNAL_LOW, look.danger),
        Quality::Average => (&icons::SIGNAL_MEDIUM, look.accent),
        Quality::Fine => (&icons::SIGNAL_HIGH, rgb(0x43b581)),
        Quality::Unknown => (&icons::SIGNAL_HIGH, look.muted),
    }
}

/// The soundboard, camera, share and streamer mode buttons, one equal-width
/// icon each on a line, as the iced dock had them; mute and deafen are the
/// account card's.
fn buttons(w: &Window, ok: bool) -> Option<El> {
    let voice = &w.client.state().voice;
    let can_share = super::can_share(w);
    let sharing = voice.sharing.is_some();
    if !(voice.can_film || can_share || sharing || voice.soundboard.is_some()) {
        return None;
    }
    let mut buttons = row().key("voice/buttons").w_full().gap(8.0);
    if voice.soundboard.is_some() {
        buttons = buttons.child(
            dock_button(
                w,
                "voice/soundboard",
                &icons::SOUNDBOARD,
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
        buttons = buttons.child(dock_button(
            w,
            "voice/camera",
            if on { &icons::VIDEO } else { &icons::VIDEO_OFF },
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
        buttons = buttons.child(dock_button(
            w,
            SHARE_CONTROL,
            &icons::SCREEN_SHARE,
            label,
            // Lit from the press, while what can be shared is listed.
            sharing || w.areas.calls.share_above == Some(SHARE_CONTROL),
            ok.then(|| pressing(|w| share(w, SHARE_CONTROL))).flatten(),
        ));
    }
    // Streamer mode by hand, beside the share that may turn it on by itself;
    // lit while it's on.
    let private = w.prefs.streamer.on;
    Some(buttons.child(dock_button(
        w,
        "voice/streamer",
        if private {
            &icons::EYE_OFF
        } else {
            &icons::EYE
        },
        if private {
            tr("Turn off streamer mode")
        } else {
            tr("Turn on streamer mode")
        },
        private,
        pressing(|w| {
            let on = !w.prefs.streamer.on;
            w.prefs.set_streamer_on(on);
        }),
    )))
}

/// One of the dock's row of icon buttons: an equal share of the line, 32
/// points tall, lit while `on`, greyed without `press`; `label` is its tip
/// and what a screen reader says.
fn dock_button(
    w: &Window,
    key: &str,
    icon: &'static Icon,
    label: &str,
    on: bool,
    press: Press,
) -> El {
    let look = &w.look;
    let ground = if on {
        look.accent.alpha(0.25)
    } else {
        look.raised
    };
    let enabled = press.is_some();
    let ink = match (enabled, on) {
        (false, _) => look.faint,
        (true, true) => look.text,
        (true, false) => look.secondary,
    };
    let mut button = row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .focusable(enabled)
        .grow(1.0)
        .min_w(0.0)
        .h(w.tap(32.0))
        .center()
        .radius(8.0)
        .fill(ground)
        .child(icons::draw(icon, 20.0, ink));
    if let Some(press) = press {
        button = button
            .hover(ground.mix(look.text, 0.08))
            .on_press(move |w: &mut Window| press(w));
    }
    button
}
