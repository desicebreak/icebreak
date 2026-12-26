//! Saving to a place with no path of its own: a document provider's, as
//! Android's Storage Access Framework gives. The core and the settings pages
//! write to a path, so they write into [`Staging`]'s folder, and the file is
//! then streamed into the chosen handle off the window's thread. A handle
//! with a path is written where it is, and never comes here. An attachment
//! on its way to the share sheet is saved into the folder the same way.

use std::{
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
};

use icebreak_app_state::Action;
use icebreak_protocol::{
    chat::{Event, MediaEvent},
    share::Sharing,
};
use icebreak_text::i18n::tr;
use rune::{FileHandle, FileHandleResult};

use crate::{pump::Inbound, ui::settings::Purpose, window::Window};

/// An attachment the backend is writing into the folder.
pub struct Saving {
    /// Where the backend writes it, under a name no other save has.
    held: PathBuf,
    to: To,
}

/// Where a saved attachment goes from the folder.
enum To {
    /// A handle with no path.
    Handle(FileHandle),
    /// The share sheet, under this name (`outgoing.rs`).
    Sheet(String),
}

/// Writes the file at `held` into `handle`, then removes it.
fn hand_over(held: &Path, handle: &FileHandle) -> io::Result<()> {
    let written = File::open(held).and_then(|mut file| {
        let mut out = handle.writer()?;
        io::copy(&mut file, &mut out)?;
        out.flush()
    });
    if let Err(error) = std::fs::remove_file(held) {
        tracing::debug!(%error, "could not remove a saved file's copy");
    }
    written
}

impl Window {
    /// Where an attachment is to be saved.
    pub fn saved_attachment(&mut self, result: FileHandleResult, item: String, index: usize) {
        self.answered();
        let handle = match result {
            Ok(Some(handle)) => handle,
            Ok(None) => return,
            Err(error) => return tracing::warn!(%error, "could not show the save dialog"),
        };
        if let Some(path) = handle.path() {
            let path = path.to_owned();
            return self.dispatch(Action::SaveAttachment { item, index, path });
        }
        // Told apart by name when the backend says it's done.
        let name = self.dialogs.staging.unique_name();
        match self.dialogs.staging.hold(&name) {
            Ok(held) => {
                let path = held.clone();
                let to = To::Handle(handle);
                self.dialogs.saving.push(Saving { held, to });
                self.dispatch(Action::SaveAttachment { item, index, path });
            }
            Err(error) => {
                tracing::warn!(%error, "could not make room to save the attachment");
                self.client
                    .app
                    .state
                    .show_error(tr("Couldn't save the file."));
            }
        }
    }

    /// The backend's next save at `held` goes to the share sheet, as `name`.
    pub(crate) fn saves_for_the_sheet(&mut self, held: PathBuf, name: String) {
        let to = To::Sheet(name);
        self.dialogs.saving.push(Saving { held, to });
    }

    /// A save for the share sheet ended: it takes the attachment's own name,
    /// in the folder of its own that `held` is in.
    fn saved_for_the_sheet(&mut self, held: &Path, name: &str, result: Result<(), &str>) {
        let named = held.with_file_name(crate::staging::safe_name(name));
        let result = result.and_then(|()| {
            std::fs::rename(held, &named).map_err(|error| {
                tracing::warn!(%error, "could not name the file to share");
                tr("Couldn't share the file.")
            })
        });
        match result {
            Ok(()) => {
                self.outgoing.ready = Some(Sharing {
                    text: None,
                    files: vec![named],
                });
            }
            Err(why) => {
                let _ = std::fs::remove_file(held);
                self.client.app.state.show_error(why);
            }
        }
    }

    /// Where the backend is writing the saves that don't stay where they are.
    pub fn saves_waiting(&self) -> impl Iterator<Item = &Path> {
        self.dialogs
            .saving
            .iter()
            .map(|saving| saving.held.as_path())
    }

    /// Takes a backend event before the core sees it. A save that went into
    /// the folder is handed over to its handle first; the event comes back
    /// through the pump once it has, under the handle's name.
    pub fn saved_event(&mut self, event: Event) -> Option<Event> {
        let Event::Media(MediaEvent::Saved { name, .. }) = &event else {
            return Some(event);
        };
        let ours = self.dialogs.saving.iter().position(|saving| {
            saving
                .held
                .file_name()
                .is_some_and(|held| held == name.as_str())
        });
        let Some(at) = ours else {
            return Some(event);
        };
        let Saving { held, to } = self.dialogs.saving.swap_remove(at);
        let Event::Media(MediaEvent::Saved { room, result, .. }) = event else {
            return None;
        };
        let handle = match to {
            To::Handle(handle) => handle,
            To::Sheet(name) => {
                self.saved_for_the_sheet(&held, &name, result);
                return None;
            }
        };
        let send = self.pump.sender()?;
        self.client.runtime().handle().spawn_blocking(move || {
            let result = match result {
                Ok(()) => hand_over(&held, &handle).map_err(|error| {
                    tracing::warn!(%error, "could not write the saved attachment");
                    tr("Couldn't save the file.")
                }),
                // The handle is left as it was; whatever was half written goes.
                Err(why) => {
                    let _ = std::fs::remove_file(&held);
                    Err(why)
                }
            };
            let name = handle.name().to_owned();
            send(Inbound::Events(vec![Event::Media(MediaEvent::Saved {
                room,
                name,
                result,
            })]));
        });
        None
    }

    /// A settings page's file for a handle with no path: the page writes it
    /// into the folder as it writes any file, and it is handed over after.
    pub fn save_settings_file(
        &mut self,
        purpose: Purpose,
        handle: FileHandle,
        write: impl FnOnce(&mut Window, &Path),
    ) {
        let held = match self.dialogs.staging.hold(handle.name()) {
            Ok(held) => held,
            Err(error) => {
                tracing::warn!(%error, "could not make room to save the file");
                let why = tr("Couldn't save the file.").to_owned();
                if let Some(send) = self.pump.sender() {
                    send(Inbound::SettingsSaveFailed(purpose, why));
                }
                return;
            }
        };
        write(self, &held);
        let Some(send) = self.pump.sender() else {
            return;
        };
        self.client.runtime().handle().spawn_blocking(move || {
            // Nothing there: the page couldn't write it, and has said so.
            if !held.exists() {
                return;
            }
            if let Err(error) = hand_over(&held, &handle) {
                tracing::warn!(%error, "could not write the saved file");
                send(Inbound::SettingsSaveFailed(purpose, error.to_string()));
            }
        });
    }
}
