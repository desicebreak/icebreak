//! The call's stage: which room's call shows where, what's shown large,
//! and the words over the stage. Its tiles are `stage_layout.rs`; what it
//! draws is `stage_view.rs`.

use icebreak_model::chat::VoicePerson;
use icebreak_model::voice::State;
use icebreak_text::i18n::{self, tr};

pub use super::stage_layout::*;
use icebreak_rune_kit::window::Window;
use rune::Tx;

/// The line over a DM's call, and a voice channel's, once others are in
/// it; its close button hides it for good.
pub const CALL_HINT: &str =
    i18n::later("The call stays connected while you browse other conversations.");
pub const VOICE_HINT: &str =
    i18n::later("Voice stays connected while you browse other conversations.");

/// The open room's call is the one this account is in.
pub fn voice_here(w: &Window) -> bool {
    let state = w.client.state();
    state.voice.active() && state.voice.room.is_some() && state.voice.room == state.selected
}

/// The large tile is over the whole window.
pub fn full_shown(w: &Window) -> bool {
    let calls = &w.areas.calls;
    calls.full && w.client.state().voice.active() && calls.focus.is_some()
}

/// The window goes full screen on the desktop with the large tile, and back
/// with it. One that was already stays so, and a phone's has no other size.
pub fn fill_screen(w: &mut Window, tx: &mut Tx) {
    let shown = full_shown(w);
    let ours = !w.fingers() && !w.areas.calls.window_full.get();
    let calls = &mut w.areas.calls;
    match (shown, calls.filled) {
        (true, None) => {
            if ours {
                tx.set_full_screen(true);
            }
            calls.filled = Some(ours);
        }
        (false, Some(ours)) => {
            if ours {
                tx.set_full_screen(false);
            }
            calls.filled = None;
        }
        _ => {}
    }
}

/// The call's tiles, as the stage's settings leave them.
pub fn call_stage(w: &Window) -> Stage<'_> {
    let calls = &w.areas.calls;
    let mut stage = Stage::of(&w.client.state().voice).without(&calls.popped);
    stage.hide_own_camera = calls.hide_own_camera;
    stage.hide_non_video = calls.hide_non_video;
    stage.disabled = Some(&calls.disabled_video);
    stage
}

/// A tile was clicked, by its place, and is shown large; or beside the
/// tiles, and none is.
pub fn focus_tile(w: &mut Window, place: Option<usize>) {
    let focus = place.and_then(|place| call_stage(w).focus_at(place));
    let calls = &mut w.areas.calls;
    if focus != calls.focus {
        calls.fit();
    }
    calls.focus = focus;
    if calls.focus.is_none() {
        calls.full = false;
    }
}

/// A tile shown large that's gone (its stream ended, they left) shows
/// none.
pub fn keep_focus(w: &mut Window) {
    let gone = {
        let stage = call_stage(w);
        w.areas
            .calls
            .focus
            .as_ref()
            .is_some_and(|focus| stage.slot(focus).is_none())
    };
    if gone {
        let calls = &mut w.areas.calls;
        calls.focus = None;
        calls.full = false;
        calls.fit();
    }
}

/// Whether the call's strip of members under a large tile is hidden.
pub fn members_hidden(w: &Window) -> bool {
    w.client
        .state()
        .voice
        .room
        .as_ref()
        .is_some_and(|room| w.areas.calls.members_hidden.contains(room))
}

/// The next call starts muted.
pub fn joins_muted(w: &Window) -> bool {
    !w.prefs.unmute_on_join || w.prefs.deafen_on_join
}

/// `one` for a person, `many` for the names of more.
pub fn call_summary(people: &[VoicePerson], one: &str, many: &str) -> String {
    let names = match people {
        [] => return String::new(),
        [person] => return i18n::fill(one, &[&person.name]),
        [a, b] => i18n::fill(tr("{0} and {1}"), &[&a.name, &b.name]),
        [a, b, c] => i18n::fill(tr("{0}, {1}, and {2}"), &[&a.name, &b.name, &c.name]),
        [a, b, rest @ ..] => {
            let others = i18n::trn("{n} other", "{n} others", rest.len());
            i18n::fill(tr("{0}, {1}, and {2}"), &[&a.name, &b.name, &others])
        }
    };
    i18n::fill(many, &[&names])
}

/// What the line over the stage, or a channel's Join, says of the call.
pub fn description(w: &Window) -> String {
    let state = w.client.state();
    let voice = &state.voice;
    let room = state.selected_room();
    let present = room.map_or(&[][..], |room| room.people.as_slice());
    if room.is_some_and(|room| room.locked) {
        return tr("Your roles on this Discord server don't let you join this channel.").into();
    }
    if let Some(room) = super::dm::dm_call(w).filter(|_| voice_here(w)) {
        if !room.ringing.is_empty() && w.prefs.streamer.active(voice.sharing.is_some()) {
            return tr("Calling...").into();
        }
        let ringing: Vec<&str> = room
            .ringing
            .iter()
            .map(|person| person.name.as_str())
            .collect();
        return if !ringing.is_empty() {
            i18n::fill(tr("Calling {}..."), &[&ringing.join(", ")])
        } else if voice.participants.len() == 1 {
            tr("Nobody else is in the call yet.").into()
        } else {
            tr(CALL_HINT).into()
        };
    }
    if voice_here(w) {
        return if voice.participants.len() == 1 {
            tr("You're here alone. Stay as long as you like; others can join later.").into()
        } else {
            tr(VOICE_HINT).into()
        };
    }
    let join = if joins_muted(w) {
        tr("Join muted and hang out.")
    } else {
        tr("Join and hang out.")
    };
    if present.is_empty() {
        i18n::fill(tr("{} The channel stays here when empty."), &[&join])
    } else {
        let here = call_summary(present, tr("{} is here."), tr("{} are here."));
        format!("{here} {join}")
    }
}

/// Who watches a stream, in the call's order, but its streamer, in words.
pub fn stream_viewers(voice: &State, ids: &[String], streamer: Option<&str>) -> Option<String> {
    if ids.is_empty() {
        return None;
    }
    let id_set: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    let names: Vec<&str> = voice
        .participants
        .iter()
        .filter(|person| {
            Some(person.id.as_str()) != streamer && id_set.contains(person.id.as_str())
        })
        .map(|person| person.user.as_str())
        .collect();
    (!names.is_empty()).then(|| i18n::fill(tr("Watching: {}"), &[&names.join(", ")]))
}
