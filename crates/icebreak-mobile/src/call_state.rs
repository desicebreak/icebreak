//! What a phone's system knows of the call, and what its notification's
//! buttons and audio focus ask of it (`android_call.rs`). Apart from the
//! platform, so it's tested on the desktop.

use icebreak_model::voice::Command;
use icebreak_protocol::desktop::calls::{Ask, Call, Routes};

/// What the system's side of a call heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The notification's Mute or Unmute.
    Mute,
    /// The notification's Leave, or the app swiped away.
    Leave,
    /// Another use of the audio took it for a while, as a phone call does.
    FocusLost,
    /// And gave it back.
    FocusGained,
}

impl Press {
    /// As `CallService.kt` numbers them.
    pub fn from_code(code: i32) -> Option<Self> {
        [Self::Mute, Self::Leave, Self::FocusLost, Self::FocusGained]
            .get(usize::try_from(code).ok()?)
            .copied()
    }
}

#[derive(Default)]
pub struct CallState {
    call: Option<Call>,
    ask: Option<Ask>,
    /// This side deafened the call for another use of the audio, and owes
    /// it its sound back.
    held: bool,
    pub routes: Routes,
}

impl CallState {
    pub const fn new() -> Self {
        Self {
            call: None,
            ask: None,
            held: false,
            routes: Routes {
                current: None,
                all: Vec::new(),
            },
        }
    }

    pub fn changed(&mut self, call: Option<&Call>, ask: &Ask) {
        self.call = call.cloned();
        self.ask = call.map(|_| ask.clone());
        if call.is_none() {
            self.held = false;
            self.routes = Routes::default();
        }
    }

    pub fn in_call(&self) -> bool {
        self.call.is_some()
    }

    /// The command `press` asks for and how to send it, where the call
    /// calls for one. Send it with this state unlocked.
    pub fn press(&mut self, press: Press) -> Option<(Ask, Command)> {
        let call = self.call.as_mut()?;
        // The call is taken as changed before the backend says so, so a
        // second press right behind the first isn't the first again.
        let command = match press {
            Press::Mute => {
                call.muted = !call.muted;
                call.deafened &= call.muted;
                Command::Mute(call.muted)
            }
            Press::Leave => Command::Leave,
            Press::FocusLost if !self.held && !call.deafened => {
                self.held = true;
                call.deafened = true;
                Command::Deafen(true)
            }
            // Undeafening unmutes only where the person hadn't muted. One who
            // undeafened meanwhile has their own say already.
            Press::FocusGained if std::mem::take(&mut self.held) && call.deafened => {
                call.deafened = false;
                Command::Deafen(false)
            }
            Press::FocusLost | Press::FocusGained => return None,
        };
        Some((self.ask.clone()?, command))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn joined(muted: bool, deafened: bool) -> CallState {
        let mut state = CallState::new();
        let call = Call {
            name: "Lounge".into(),
            muted,
            deafened,
            connected: true,
        };
        let ask: Ask = Arc::new(|_| {});
        state.changed(Some(&call), &ask);
        state
    }

    /// The command `press` asks for, in a word (`Command` has no equality).
    fn asked(state: &mut CallState, press: Press) -> &'static str {
        match state.press(press).map(|(_, command)| command) {
            None => "nothing",
            Some(Command::Mute(true)) => "mute",
            Some(Command::Mute(false)) => "unmute",
            Some(Command::Deafen(true)) => "deafen",
            Some(Command::Deafen(false)) => "undeafen",
            Some(Command::Leave) => "leave",
            Some(_) => "something else",
        }
    }

    #[test]
    fn a_phone_call_deafens_and_gives_the_sound_back() {
        let mut state = joined(false, false);
        assert_eq!(asked(&mut state, Press::FocusLost), "deafen");
        assert_eq!(asked(&mut state, Press::FocusLost), "nothing");
        assert_eq!(asked(&mut state, Press::FocusGained), "undeafen");
        assert_eq!(asked(&mut state, Press::FocusGained), "nothing");
    }

    #[test]
    fn one_who_had_deafened_stays_so() {
        let mut state = joined(true, true);
        assert_eq!(asked(&mut state, Press::FocusLost), "nothing");
        assert_eq!(asked(&mut state, Press::FocusGained), "nothing");
    }

    #[test]
    fn mute_from_the_notification_toggles() {
        let mut state = joined(false, false);
        assert_eq!(asked(&mut state, Press::Mute), "mute");
        assert_eq!(asked(&mut state, Press::Mute), "unmute");
        assert_eq!(asked(&mut state, Press::Leave), "leave");
    }

    #[test]
    fn nothing_is_asked_without_a_call() {
        let mut state = joined(false, false);
        let ask: Ask = Arc::new(|_| {});
        assert!(state.in_call());
        state.changed(None, &ask);
        assert!(!state.in_call());
        assert_eq!(asked(&mut state, Press::Leave), "nothing");
        assert_eq!(Press::from_code(1), Some(Press::Leave));
        assert_eq!(Press::from_code(9), None);
    }
}
