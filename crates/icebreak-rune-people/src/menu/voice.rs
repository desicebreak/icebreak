//! What someone's menu adds where they're in a voice channel: their mute and
//! soundboard for this account alone, this account's own mute and deafen,
//! and a server's moderation of the call. A box shows how each is now.

use std::collections::BTreeSet;

use icebreak_app_conversation::prelude::*;
use icebreak_app_state::{Action, Application, MenuChoice, SettingsAction};
use icebreak_audio::volume;
use icebreak_model::voice::Command;
use icebreak_protocol::chat::MemberChange;

use super::{Check, Row};
use icebreak_rune_kit::window::Window;

/// The people whose camera is off for this account, in `layout.toml`; the
/// call's stage reads it (`area/calls.rs` of `icebreak-rune-calls`).
const VIDEO_OFF: &str = "video_disabled_people";

fn video_off(w: &Window) -> BTreeSet<String> {
    w.prefs.value(VIDEO_OFF).unwrap_or_default()
}

/// The call or voice channel `user` is in whose choices their menu has: the
/// one it was opened in, else the one on screen.
pub(super) fn room_of(app: &Application, room: Option<&str>, user: &str) -> Option<String> {
    let state = &app.state;
    room.or(state.selected.as_deref())
        .filter(|room| {
            app.voice_person(room, user).is_some()
                || state.voice.active()
                    && state.voice.room.as_deref() == Some(*room)
                    && state.voice.participants.iter().any(|live| live.is(user))
        })
        .map(str::to_owned)
}

/// Whether `choice` is one of a call's, which [`choose`] carries out.
pub(super) fn is_voice(choice: MenuChoice) -> bool {
    use MenuChoice as C;
    matches!(
        choice,
        C::LocalMute
            | C::SoundboardMute
            | C::DisableVideo
            | C::SelfMute
            | C::SelfDeafen
            | C::MoveTo
            | C::ServerMute
            | C::ServerDeafen
            | C::Disconnect
    )
}

/// Ticks `row`'s box as the call has it, or lists where Move to goes.
pub(super) fn dress(w: &Window, row: &mut Row, choice: MenuChoice, room: &str, user: &str) {
    let app = &w.client.app;
    let listed = app.voice_person(room, user);
    let voice = &app.state.voice;
    row.check = match choice {
        MenuChoice::LocalMute => Check::Box(volume::muted(volume::Kind::Voice, user)),
        MenuChoice::SoundboardMute => Check::Box(volume::soundboard_muted(user)),
        MenuChoice::DisableVideo => Check::Box(video_off(w).contains(user)),
        MenuChoice::SelfMute => Check::Box(voice.muted),
        MenuChoice::SelfDeafen => Check::Box(voice.deafened),
        MenuChoice::ServerMute => Check::Box(listed.is_some_and(|person| person.server_muted)),
        MenuChoice::ServerDeafen => Check::Box(listed.is_some_and(|person| person.server_deafened)),
        MenuChoice::MoveTo => {
            row.submenu = app
                .move_targets(room, user)
                .into_iter()
                .map(|(to, name)| Row::plain(super::Act::Person(choice), name).key(to))
                .collect();
            Check::None
        }
        _ => Check::None,
    };
}

/// Carries out a call's `choice` for `user` in `room`: `on` is the box's new
/// state, and `to` the channel Move to was given.
pub(super) fn choose(
    w: &mut Window,
    (room, user): (&str, String),
    choice: MenuChoice,
    on: bool,
    to: &str,
) {
    let change = match choice {
        MenuChoice::LocalMute => {
            volume::mute(volume::Kind::Voice, &user, on);
            return keep(w, "muted_people", user, on);
        }
        MenuChoice::SoundboardMute => {
            volume::mute_soundboard(&user, on);
            return keep(w, "soundboard_muted_people", user, on);
        }
        MenuChoice::DisableVideo => {
            let mut off = video_off(w);
            if on {
                off.insert(user);
            } else {
                off.remove(&user);
            }
            return w.prefs.set_value(VIDEO_OFF, &off);
        }
        MenuChoice::SelfMute => return w.dispatch(Action::Voice(Command::Mute(on))),
        MenuChoice::SelfDeafen => return w.dispatch(Action::Voice(Command::Deafen(on))),
        MenuChoice::MoveTo => {
            if let Some(action) = w.client.app.move_to(room, &user, to) {
                w.dispatch(action);
            }
            return;
        }
        MenuChoice::ServerMute => MemberChange::ServerMute(on),
        MenuChoice::ServerDeafen => MemberChange::ServerDeafen(on),
        MenuChoice::Disconnect => MemberChange::Move(None),
        _ => return,
    };
    w.dispatch(Action::Settings(SettingsAction::ChangeMember {
        place: room.to_owned(),
        user,
        change,
    }));
}

/// Keeps someone in, or out of, one of the lists of people muted here.
fn keep(w: &mut Window, key: &'static str, user: String, on: bool) {
    let voice = &mut w.prefs.voice;
    let kept = if key == "muted_people" {
        &mut voice.muted_people
    } else {
        &mut voice.soundboard_muted_people
    };
    if on {
        kept.insert(user);
    } else {
        kept.remove(&user);
    }
    let kept = kept.clone();
    w.prefs.set_value(key, &kept);
}
