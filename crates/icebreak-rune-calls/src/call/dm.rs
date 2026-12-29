//! A DM's call: the call's stage above the messages while this account is
//! in it, else who is in it and a way to join or answer; a call ringing in
//! another conversation, over everything; and the question before leaving
//! one call for another.
use icebreak_model::capability::Capability;

use std::time::{Duration, Instant};

use icebreak_app_state::Action;
use icebreak_audio::ring::{Ringer, Tone};
use icebreak_model::chat::ChatRoom;
use icebreak_text::i18n::{self, tr};
use rune::{El, Tx, WakeKey, col, el, row, text};

use super::stage::{call_summary, joins_muted, voice_here};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, avatar, button, line},
    window::Window,
};

/// A DM's call panel above its messages: its height while in the call,
/// at least while a tile shows large, and while offering to join.
const CALL_HEIGHT: f32 = 380.0;
const CALL_FOCUSED: f32 = 480.0;
/// What the panel leaves of the window's height while a tile shows large:
/// the header, some messages and the composer.
const BESIDES_CALL: f32 = 360.0;
/// What's in the panel besides the large tile at its largest: the stage's
/// edges, the strip with the pill's band, and the controls.
const ROUND_LARGE: f32 = 320.0;
const INVITE: f32 = 210.0;
/// A phone's panel while in the call: this much of the room between the
/// system's bars, so the messages keep the rest.
const CALL_SHARE: f32 = 0.6;
/// The incoming call's card.
const INCOMING_WIDTH: f32 = 300.0;

/// How often the ring is drawn anew: a fade over a second needs no more
/// than 30 frames a second, whatever the screen's rate.
const PULSE_FRAME: Duration = Duration::from_millis(33);
const PULSE: WakeKey = WakeKey::new(0x7075_6c73_6572);

/// The open DM, where it has calls.
pub fn dm_call(w: &Window) -> Option<&ChatRoom> {
    w.client
        .state()
        .selected_room()
        .filter(|room| room.direct && room.capabilities.contains(Capability::DmCalls))
}

/// The DM's call shows above its messages: this account is in it, someone
/// else is, or it rings.
fn dm_call_shown(w: &Window) -> Option<&ChatRoom> {
    dm_call(w).filter(|room| voice_here(w) || !room.people.is_empty() || room.incoming)
}

/// The DMs whose calls ring this account, outside the call it's in.
pub fn ringing(state: &icebreak_app_state::AppState) -> impl Iterator<Item = &ChatRoom> {
    let voice = &state.voice;
    state
        .rooms
        .iter()
        .map(std::sync::Arc::as_ref)
        .filter(|room| room.incoming && !(voice.active() && voice.room.as_ref() == Some(&room.id)))
}

/// The panel's height while a tile shows large: what the window has beside
/// the messages, but no more than the tile fills at the panel's width.
fn focused_height(w: &Window) -> f32 {
    let room = w.mobile.layout().height - BESIDES_CALL;
    let filled = w.areas.calls.stage_seen.map_or(room, |stage| {
        stage.width * super::stage_view::large_shape(w) + ROUND_LARGE
    });
    room.min(filled).max(CALL_FOCUSED)
}

/// The DM's call above its messages, while it shows.
pub fn panel(w: &Window) -> Option<El> {
    let room = dm_call_shown(w)?;
    let look = &w.look;
    let (body, height) = if voice_here(w) {
        let height = if w.compact() {
            w.card_height(f32::MAX) * CALL_SHARE
        } else if w.areas.calls.focus.is_some() {
            focused_height(w)
        } else {
            CALL_HEIGHT
        };
        (super::stage_view::panel(w), height)
    } else {
        (call_invite(w, room), INVITE)
    };
    Some(
        col()
            .key("voice/dm-call")
            .w_full()
            .child(col().w_full().h(height).fill(look.rail).child(body))
            .child(line(look)),
    )
}

fn incoming_note(people: &[icebreak_model::chat::VoicePerson]) -> String {
    call_summary(people, tr("{} is calling you."), tr("{} are calling you."))
}

/// A DM's call this account isn't in: who is, and a way to join it, or to
/// answer it when it rings.
fn call_invite(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let mut faces = row().gap(8.0);
    for person in &room.people {
        faces = faces.child(avatar(
            w,
            person.avatar.as_deref(),
            &person.name,
            56.0,
            None,
            look.rail,
        ));
    }
    let incoming = room.incoming;
    let anonymous = room.people.is_empty()
        || w.prefs
            .streamer
            .active(w.client.state().voice.sharing.is_some());
    let note = match (incoming, anonymous) {
        (true, true) => tr("Incoming call.").to_owned(),
        (true, false) => incoming_note(&room.people),
        (false, true) => tr("Call in progress.").to_owned(),
        (false, false) => call_summary(
            &room.people,
            tr("{} is in the call."),
            tr("{} are in the call."),
        ),
    };
    let can_join = w.client.state().can_join_voice(&room.id);
    let mut buttons = row().gap(16.0);
    let id = room.id.clone();
    if incoming {
        let id = id.clone();
        buttons = buttons.child(w.tapped(icebreak_rune_kit::widgets::small_button(
            look,
            "voice/incoming-decline",
            tr("Decline"),
            Kind::Danger,
            move |w| w.dispatch(Action::DeclineCall(id.clone())),
        )));
    }
    buttons = buttons.child(w.tapped(icebreak_rune_kit::widgets::small_button(
        look,
        "voice/incoming-accept",
        if incoming {
            tr("Accept")
        } else {
            tr("Join the call")
        },
        Kind::Primary,
        move |w| {
            if can_join {
                w.dispatch(Action::AcceptCall(id.clone()));
            }
        },
    )));
    col()
        .key("voice/incoming")
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .padding(20.0)
        .child(faces)
        .child(text(note).font(type_::ROW).color(look.secondary).wrap())
        .child(buttons)
}

/// The ring's opacity `elapsed` into its pulse.
pub fn pulse_opacity(elapsed: Duration) -> f32 {
    let degrees = elapsed.as_secs_f32() * 1000.0 * 0.36;
    0.45 + 0.4 * degrees.to_radians().sin()
}

/// A call ringing this account in a DM that isn't open, at the window's
/// top until it's answered or stops.
pub fn incoming_card(w: &Window) -> Option<El> {
    let state = w.client.state();
    // The open DM's own call answers in its panel.
    let room = ringing(state).find(|room| state.selected.as_ref() != Some(&room.id))?;
    let look = &w.look;
    let detail = if room.person.is_some()
        || room.people.is_empty()
        || w.prefs
            .streamer
            .active(w.client.state().voice.sharing.is_some())
    {
        tr("Incoming call").to_owned()
    } else {
        call_summary(&room.people, tr("{} is calling"), tr("{} are calling"))
    };
    // A ring that pulses while it rings.
    let elapsed = w
        .areas
        .calls
        .ring_began
        .map_or(Duration::ZERO, |began| began.elapsed());
    let ring = el()
        .size(92.0, 92.0)
        .radius(46.0)
        .center()
        .border(
            3.0,
            rune::Color::srgba_u8(0x43, 0xb5, 0x81, (pulse_opacity(elapsed) * 255.0) as u8),
        )
        .child(avatar(
            w,
            room.avatar.as_deref(),
            &room.name,
            72.0,
            None,
            look.raised,
        ));
    let (accept, decline) = (room.id.clone(), room.id.clone());
    let card = col()
        .key("voice/incoming")
        .w(INCOMING_WIDTH)
        .padding(20.0)
        .gap(10.0)
        .items_center()
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(ring)
        .child(
            text(&room.name)
                .font(type_::TITLE)
                .color(look.text)
                .truncate(),
        )
        .child(text(detail).font(type_::ROW).color(look.secondary))
        .child(
            row()
                .gap(20.0)
                .pt(6.0)
                .child(w.tapped(icebreak_rune_kit::widgets::small_button(
                    look,
                    "voice/incoming-decline",
                    tr("Decline"),
                    Kind::Danger,
                    move |w| w.dispatch(Action::DeclineCall(decline.clone())),
                )))
                .child(w.tapped(icebreak_rune_kit::widgets::small_button(
                    look,
                    "voice/incoming-accept",
                    tr("Accept"),
                    Kind::Primary,
                    move |w| w.dispatch(Action::AcceptCall(accept.clone())),
                ))),
        );
    Some(
        col()
            .key("voice/incoming-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .items_center()
            .pt(64.0)
            .child(icebreak_rune_kit::motion::drop(card)),
    )
}

/// What switching calls asks, while it asks: to leave the call this
/// account is in for another, perhaps to watch someone's stream; and
/// whether it joins one (from none, to watch).
fn switch_prompt(w: &Window, id: &str) -> (String, bool) {
    let state = w.client.state();
    let voice = &state.voice;
    let room = state.rooms.iter().find(|room| room.id == id);
    let target = room.map_or(tr("the other channel"), |room| room.name.as_str());
    let muted = if joins_muted(w) {
        tr(" You'll join muted.")
    } else {
        ""
    };
    let watch = state
        .pending_watch
        .as_ref()
        .filter(|(watched, _)| watched == id)
        .map(|(_, user)| {
            room.and_then(|room| room.people.iter().find(|person| &person.id == user))
                .map_or(tr("someone"), |person| person.name.as_str())
        });
    match watch {
        Some(name) if !voice.active() => (
            i18n::fill(tr("Join {0} to watch {1}'s stream?"), &[&target, &name]),
            true,
        ),
        Some(name) => (
            i18n::fill(
                tr("You're already in {0}. Leave it and join {1} to watch {2}'s stream?{3}"),
                &[&voice.name, &target, &name, &muted],
            ),
            false,
        ),
        None => (
            i18n::fill(
                tr("You're already in {0}. Leave it and join {1}?{2}"),
                &[&voice.name, &target, &muted],
            ),
            false,
        ),
    }
}

/// Switching voice channels asks first; Escape cancels and Enter confirms.
pub fn switch_modal(w: &Window, target: &str) -> El {
    let look = &w.look;
    let (prompt, joins) = switch_prompt(w, target);
    let modal = col()
        .key("voice/switch-modal")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(18.0)
        .radius(12.0)
        .fill(look.sidebar)
        .child(
            col()
                .gap(6.0)
                .child(
                    text(if joins {
                        tr("Watch stream?")
                    } else {
                        tr("Switch voice channel?")
                    })
                    .font(type_::TITLE)
                    .color(look.text)
                    .wrap(),
                )
                .child(text(prompt).font(type_::ROW).color(look.secondary).wrap()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(w.tapped(button(
                    look,
                    "voice/switch-cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::CancelVoiceSwitch)),
                )))
                .child(w.tapped(button(
                    look,
                    "voice/switch-confirm",
                    if joins {
                        tr("Join")
                    } else {
                        tr("Switch channel")
                    },
                    Kind::Primary,
                    Some(|w| w.dispatch(Action::ConfirmVoiceSwitch)),
                ))),
        );
    icebreak_rune_kit::motion::layer(
        col()
            .key("voice/switch-backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(modal)),
    )
}

/// Each frame: a call ringing this account rings until it's answered or
/// stops, and its ring pulses. True while it does.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let state = w.client.state();
    let rings = ringing(state).next().is_some() && !state.do_not_disturb();
    let calls = &mut w.areas.calls;
    if !rings {
        calls.ringer = None;
        calls.ring_began = None;
        calls.last_ring_alpha = None;
        return false;
    }
    let speaker = w.client.state().voice.speaker.clone();
    let calls = &mut w.areas.calls;
    if calls.ringer.is_none() {
        calls.ringer = Ringer::start(Tone::Incoming, speaker.as_deref())
            .inspect_err(|error| tracing::warn!(%error, "could not ring"))
            .ok();
    }
    let began = *calls.ring_began.get_or_insert_with(Instant::now);
    let alpha = (pulse_opacity(began.elapsed()) * 255.0) as u8;
    let changed = calls.last_ring_alpha != Some(alpha);
    calls.last_ring_alpha = Some(alpha);
    tx.wake_after_key(PULSE, PULSE_FRAME);
    changed
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_ring_pulses_once_a_second() {
        use std::time::Duration;
        let at = |ms| super::pulse_opacity(Duration::from_millis(ms));
        assert!((at(0) - 0.45).abs() < 0.001);
        assert!((at(250) - 0.85).abs() < 0.001);
        assert!((at(750) - 0.05).abs() < 0.001);
        assert!((at(1000) - 0.45).abs() < 0.001);
    }
}
