//! Tells a phone's system of the call ([`Calls`]) from the task that carries
//! the backend's events, as the window doesn't run while the app is in the
//! background. It also keeps only the newest voice state for the window,
//! so an hour's call behind a locked screen doesn't pile up a state for
//! each time someone spoke.

use std::sync::{Arc, Mutex, PoisonError};

use icebreak_model::voice;
use icebreak_protocol::{
    chat::Event,
    desktop::calls::{Ask, Call, Calls},
};

/// The newest voice state the window hasn't taken.
pub type Latest = Arc<Mutex<Option<voice::State>>>;

pub struct CallWatch {
    calls: Arc<dyn Calls>,
    ask: Ask,
    told: Option<Call>,
    latest: Latest,
}

impl CallWatch {
    pub fn new(calls: Arc<dyn Calls>, ask: Ask) -> Self {
        Self {
            calls,
            ask,
            told: None,
            latest: Latest::default(),
        }
    }

    /// Takes the voice states out of `events`, telling the system of each
    /// change to the call and keeping the newest. Some where the window has
    /// yet to be told there is one to take.
    pub fn take(&mut self, events: &mut Vec<Event>) -> Option<Latest> {
        let mut unannounced = false;
        for event in events.extract_if(.., |event| matches!(event, Event::Voice(_))) {
            let Event::Voice(state) = event else {
                continue;
            };
            // A call being left isn't over: the network has yet to be told.
            let call = Call::of(&state);
            if state.phase != voice::Phase::Leaving && call != self.told {
                self.calls.changed(call.as_ref(), &self.ask);
                self.told = call;
            }
            let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
            unannounced |= latest.replace(state).is_none();
        }
        unannounced.then(|| Arc::clone(&self.latest))
    }
}

impl Drop for CallWatch {
    /// The backend has gone, and its call with it.
    fn drop(&mut self) {
        if self.told.is_some() {
            self.calls.changed(None, &self.ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Told(Mutex<Vec<Option<Call>>>);

    impl Calls for Told {
        fn changed(&self, call: Option<&Call>, _ask: &Ask) {
            self.0.lock().unwrap().push(call.cloned());
        }
    }

    fn state(phase: voice::Phase, muted: bool) -> Event {
        Event::Voice(voice::State {
            phase,
            muted,
            name: "Lounge".into(),
            ..voice::State::default()
        })
    }

    #[test]
    fn the_system_hears_each_change_and_the_window_only_the_newest() {
        let told = Arc::new(Told::default());
        let mut watch = CallWatch::new(told.clone(), Arc::new(|_| {}));
        let mut events = vec![
            state(voice::Phase::Joining, false),
            Event::Error("no".into()),
            state(voice::Phase::Connected, false),
            state(voice::Phase::Connected, false),
        ];
        let latest = watch.take(&mut events).expect("to be announced");
        assert!(matches!(events.as_slice(), [Event::Error(_)]));
        assert_eq!(told.0.lock().unwrap().len(), 2, "joining, then connected");

        let mut more = vec![state(voice::Phase::Connected, true)];
        assert!(watch.take(&mut more).is_none(), "one notice is waiting");
        assert!(latest.lock().unwrap().take().expect("a state").muted);
        let mut after = vec![state(voice::Phase::Connected, false)];
        assert!(watch.take(&mut after).is_some());
        watch.take(&mut vec![state(voice::Phase::Leaving, false)]);
        assert_eq!(told.0.lock().unwrap().len(), 4, "leaving is still the call");
        watch.take(&mut vec![state(voice::Phase::Disconnected, true)]);
        assert_eq!(told.0.lock().unwrap().last(), Some(&None), "left");

        watch.take(&mut vec![state(voice::Phase::Connected, false)]);
        drop(watch);
        let told = told.0.lock().unwrap();
        assert_eq!(told.len(), 7);
        assert_eq!(told.last(), Some(&None), "the backend took its call");
    }
}
