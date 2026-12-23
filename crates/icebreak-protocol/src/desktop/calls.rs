//! What a phone keeps going for the call this account is in: the system's
//! call notification, the call's audio and what holds the device awake. A
//! phone's window doesn't run while it's locked or behind another app, so
//! this is told as the backend reports the call, off the window's thread,
//! and acts on the call by asking the backend itself.

use std::sync::Arc;

use icebreak_model::voice;

/// A call as the system shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The voice channel's or conversation's name.
    pub name: String,
    pub muted: bool,
    pub deafened: bool,
    /// Carrying sound now, rather than still connecting.
    pub connected: bool,
}

impl Call {
    /// The call `voice` is in; none once it's leaving.
    pub fn of(voice: &voice::State) -> Option<Self> {
        let connected = match voice.phase {
            voice::Phase::Connected => true,
            voice::Phase::Joining | voice::Phase::Reconnecting => false,
            voice::Phase::Disconnected | voice::Phase::Leaving => return None,
        };
        Some(Self {
            name: voice.name.clone(),
            muted: voice.muted,
            deafened: voice.deafened,
            connected,
        })
    }
}

/// Asks the backend to act on the call, from any thread.
pub type Ask = Arc<dyn Fn(voice::Command) + Send + Sync>;

/// A way to hear the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteKind {
    Earpiece,
    Speaker,
    Bluetooth,
    Headset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// The system's number for it, which [`Calls::choose_route`] takes.
    pub id: i32,
    pub kind: RouteKind,
    /// The device's own name, as a Bluetooth headset has one.
    pub name: String,
}

/// Where the call can be heard, and where it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Routes {
    pub current: Option<i32>,
    pub all: Vec<Route>,
}

/// The system's side of a call.
pub trait Calls: Send + Sync {
    /// The call as it is now, or none once it has been left. Told on every
    /// change, from the thread that carries the backend's events.
    fn changed(&self, call: Option<&Call>, ask: &Ask);
    /// Where the call can be heard, as last heard of; a change tells
    /// [`super::Heard::CallAudio`].
    fn routes(&self) -> Routes {
        Routes::default()
    }
    fn choose_route(&self, _id: i32) {}
    /// Whether the system shows the call's notification.
    fn notification_allowed(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_told_from_joining_until_it_is_left() {
        let mut voice = voice::State {
            name: "Lounge".into(),
            muted: true,
            ..voice::State::default()
        };
        assert_eq!(Call::of(&voice), None);
        voice.phase = voice::Phase::Joining;
        assert_eq!(Call::of(&voice).map(|call| call.connected), Some(false));
        voice.phase = voice::Phase::Connected;
        let call = Call::of(&voice).expect("a call");
        assert!(call.connected && call.muted && !call.deafened);
        assert_eq!(call.name, "Lounge");
        voice.phase = voice::Phase::Leaving;
        assert_eq!(Call::of(&voice), None);
    }
}
