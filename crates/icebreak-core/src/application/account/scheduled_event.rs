//! A Discord server's scheduled event that a clicked event link opens.
//! The event is looked up and shown first; marking this account
//! interested, or no longer interested, waits for the click, as joining
//! a server by an invite does.

use crate::application::account::prelude::*;
use crate::application::state::scheduled_event::*;
use crate::application::*;
use crate::chat::EventPreview;

#[doc(hidden)]
pub trait ScheduledEventActions {
    /// Opens the dialog for a clicked scheduled-event link, by its
    /// server and event, and looks the event up.
    fn open_event_link(&mut self, guild: String, event: String) -> Vec<Effect>;
    fn event_resolved(
        &mut self,
        event: String,
        result: Result<EventPreview, String>,
    ) -> Vec<Effect>;
    /// Marks this account interested in the event the dialog shows, or
    /// no longer interested in it, while the event is still to come.
    fn toggle_event_interest(&mut self) -> Vec<Effect>;
    fn event_interest_set(
        &mut self,
        event: String,
        interested: bool,
        result: Result<(), String>,
    ) -> Vec<Effect>;
}

impl ScheduledEventActions for Application {
    fn open_event_link(&mut self, guild: String, event: String) -> Vec<Effect> {
        if !self.state.discord_online && !self.state.preview {
            return vec![];
        }
        self.state.scheduled_event = Some(EventDialog {
            event: Some(event.clone()),
            resolving: true,
            ..EventDialog::default()
        });
        if self.state.preview {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::ResolveEvent { guild, event },
        ))]
    }

    fn event_resolved(
        &mut self,
        event: String,
        result: Result<EventPreview, String>,
    ) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .scheduled_event
            .as_mut()
            .filter(|dialog| dialog.resolving && dialog.event.as_ref() == Some(&event))
        else {
            return vec![];
        };
        dialog.resolving = false;
        match result {
            Ok(preview) => dialog.preview = Some(preview),
            Err(error) => dialog.error = Some(error),
        }
        vec![]
    }

    fn toggle_event_interest(&mut self) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .scheduled_event
            .as_mut()
            .filter(|dialog| !dialog.marking)
        else {
            return vec![];
        };
        let Some(preview) = dialog.preview.clone() else {
            return vec![];
        };
        if preview.over || self.state.preview {
            return vec![];
        }
        dialog.marking = true;
        dialog.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SetEventInterest {
                interested: !preview.interested,
                preview: Box::new(preview),
            },
        ))]
    }

    fn event_interest_set(
        &mut self,
        event: String,
        interested: bool,
        result: Result<(), String>,
    ) -> Vec<Effect> {
        let Some(dialog) = self
            .state
            .scheduled_event
            .as_mut()
            .filter(|dialog| dialog.marking && dialog.event.as_ref() == Some(&event))
        else {
            return vec![];
        };
        dialog.marking = false;
        match result {
            Ok(()) => {
                if let Some(preview) = dialog.preview.as_mut() {
                    preview.interested = interested;
                    if let Some(count) = preview.interested_count.as_mut() {
                        *count = if interested {
                            count.saturating_add(1)
                        } else {
                            count.saturating_sub(1)
                        };
                    }
                }
            }
            Err(error) => dialog.error = Some(error),
        }
        vec![]
    }
}
