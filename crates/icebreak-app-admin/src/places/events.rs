//! Making a server's scheduled event, from its menu or its Events row.

use super::*;
use icebreak_app_state::NewEventDialog;
use icebreak_model::chat::{EventPlace, MarkKind, NewEvent};
use icebreak_text::{clock, i18n::tr};

/// The most characters Discord takes in an event's name and its place, and
/// in what it says about itself.
const NAME_LIMIT: usize = 100;
const ABOUT_LIMIT: usize = 1000;

pub trait NewEventActions {
    /// Opens the dialog, for a server this account may create events in.
    fn open_new_event(&mut self, server: String) -> Vec<Effect>;
    /// Makes the event, or says in the dialog what it still lacks.
    fn create_event(&mut self, event: NewEvent) -> Vec<Effect>;
    fn event_created(&mut self, server: &str, result: Result<(), String>);
}

impl NewEventActions for Application {
    fn open_new_event(&mut self, server: String) -> Vec<Effect> {
        if !self.state.discord().online || !self.may(&server, Permission::CreateEvents) {
            return vec![];
        }
        let Some(listed) = self.state.servers.iter().find(|known| known.id == server) else {
            return vec![];
        };
        let channels = self
            .state
            .rooms
            .iter()
            .filter(|room| room.voice && listed.channels.contains(&room.id))
            .filter(|room| {
                self.may(&room.id, Permission::ViewChannel)
                    && self.may(&room.id, Permission::Connect)
            })
            .map(|room| {
                let stage = room.mark.kind == MarkKind::Stage;
                (room.id.clone(), room.name.clone(), stage)
            })
            .collect();
        self.state.new_event = Some(NewEventDialog {
            name: listed.name.clone(),
            server,
            channels,
            saving: false,
            error: None,
        });
        vec![]
    }

    fn create_event(&mut self, event: NewEvent) -> Vec<Effect> {
        let Some(dialog) = self.state.new_event.as_mut().filter(|open| !open.saving) else {
            return vec![];
        };
        dialog.error = lacking(&event, clock::now_ms()).map(str::to_owned);
        if dialog.error.is_some() {
            return vec![];
        }
        dialog.saving = true;
        vec![Effect::Backend(Command::Server(
            ServerCommand::CreateEvent {
                server: dialog.server.clone(),
                event: Box::new(event),
            },
        ))]
    }

    fn event_created(&mut self, server: &str, result: Result<(), String>) {
        let open = &mut self.state.new_event;
        let Some(dialog) = open.as_mut().filter(|dialog| dialog.server == server) else {
            return;
        };
        match result {
            // The gateway lists it under the server's Events.
            Ok(()) => *open = None,
            Err(error) => {
                dialog.saving = false;
                dialog.error = Some(error);
            }
        }
    }
}

/// What keeps Discord from taking `event`, in words for the dialog.
fn lacking(event: &NewEvent, now_ms: u64) -> Option<&'static str> {
    let fits = |words: &str, limit| {
        let words = words.trim();
        !words.is_empty() && words.chars().count() <= limit
    };
    if !fits(&event.name, NAME_LIMIT) {
        return Some(tr("Give the event a name of up to 100 characters."));
    }
    if event.description.trim().chars().count() > ABOUT_LIMIT {
        return Some(tr("The description can have up to 1000 characters."));
    }
    if let EventPlace::Elsewhere(place) = &event.place {
        if !fits(place, NAME_LIMIT) {
            return Some(tr("Say where the event is, in up to 100 characters."));
        }
        if event.end_ms.is_none() {
            return Some(tr("An event outside Discord needs an end."));
        }
    }
    if event.start_ms <= now_ms {
        return Some(tr("The event has to start later than now."));
    }
    if event.end_ms.is_some_and(|end| end <= event.start_ms) {
        return Some(tr("The event has to end after it starts."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_says_what_it_lacks() {
        let event = NewEvent {
            name: "Game night".into(),
            description: String::new(),
            place: EventPlace::Channel {
                room: "discord:1:2".into(),
                stage: false,
            },
            start_ms: 2_000,
            end_ms: None,
        };
        let lacks = |change: fn(&mut NewEvent)| {
            let mut event = event.clone();
            change(&mut event);
            lacking(&event, 1_000).is_some()
        };
        assert!(!lacks(|_| {}));
        assert!(lacks(|event| event.name = "  ".into()));
        assert!(lacks(|event| event.name = "x".repeat(101)));
        assert!(lacks(|event| event.start_ms = 1_000));
        assert!(lacks(|event| event.end_ms = Some(2_000)));
        assert!(lacks(
            |event| event.place = EventPlace::Elsewhere("Park".into())
        ));
        assert!(!lacks(|event| {
            event.place = EventPlace::Elsewhere("Park".into());
            event.end_ms = Some(3_000);
        }));
    }
}
