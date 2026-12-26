//! A phone's ways in and out of the system, from the window's side: Share in
//! a message's or a file's menu, which shows the system's share sheet, and
//! the system's photo picker and camera app, whose files the composer takes.
//! An attachment to be shared is saved first, as Save does (`saving.rs`).

use std::path::PathBuf;

use icebreak_app_state::Action;
use icebreak_protocol::share::{ShareSheet, Sharing};
use icebreak_text::i18n::tr;
use rune::{Share, Tx};

use crate::{uploads::Place, window::Window};

/// What is on its way out, and what a photo asked for is for.
#[derive(Default)]
pub struct Outgoing {
    /// Ready for the share sheet, which shows with the next
    /// [`Window::run_sharing`].
    pub ready: Option<Sharing>,
    /// The composer that asked for a photo, with its conversation then.
    pictures_for: Option<(Place, Option<String>)>,
}

impl Window {
    /// Whether Share is offered: where the platform has a share sheet.
    pub fn can_share(&self) -> bool {
        self.around.desktop().share_sheet() != ShareSheet::Absent
    }

    /// Shares a text or a link.
    pub fn share_text(&mut self, text: String) {
        self.outgoing.ready = Some(Sharing {
            text: Some(text),
            files: Vec::new(),
        });
    }

    /// Shares a message's attachment, saving it first.
    pub fn share_attachment(&mut self, item: String, index: usize, name: String) {
        let save = self.dialogs.staging.unique_name();
        match self.dialogs.staging.hold(&save) {
            Ok(held) => {
                self.saves_for_the_sheet(held.clone(), name);
                self.dispatch(Action::SaveAttachment {
                    item,
                    index,
                    path: held,
                });
            }
            Err(error) => {
                tracing::warn!(%error, "could not make room to share the attachment");
                self.client
                    .app
                    .state
                    .show_error(tr("Couldn't share the file."));
            }
        }
    }

    /// Hands the share sheet what's ready for it, and puts what another app
    /// shared into the composer chosen for it, once that can take it.
    pub fn run_sharing(&mut self, tx: &mut Tx) {
        if let Some(sharing) = self.outgoing.ready.take() {
            self.show_share_sheet(sharing, tx);
        }
        self.place_shared();
    }

    fn show_share_sheet(&self, sharing: Sharing, tx: &mut Tx) {
        match self.around.desktop().share_sheet() {
            ShareSheet::Absent => {}
            ShareSheet::Own => self.around.desktop().share(sharing),
            ShareSheet::Window => {
                let mut share = Share::new();
                if let Some(text) = sharing.text {
                    share = share.text(text);
                }
                for file in sharing.files {
                    share = share.file(file);
                }
                // A phone's sheet rises from the bottom, wherever it was asked.
                tx.share(share, (0.0, 0.0), |_: &mut Window, result, _| {
                    if let Err(error) = result {
                        tracing::warn!(%error, "could not show the share sheet");
                    }
                });
            }
        }
    }

    /// Shows the system's photo picker for the composer at `place`.
    pub fn pick_photos(&mut self, place: Place) {
        if self.ask_for_pictures(place) {
            self.around.desktop().pick_photos();
        }
    }

    /// Opens the camera app for a photo for the composer at `place`.
    pub fn take_photo(&mut self, place: Place) {
        if self.ask_for_pictures(place) {
            self.around.desktop().take_photo();
        }
    }

    fn ask_for_pictures(&mut self, place: Place) -> bool {
        let can = self.can_attach_at(place);
        if can {
            self.outgoing.pictures_for = Some((place, self.room_at(place)));
        }
        can
    }

    fn room_at(&self, place: Place) -> Option<String> {
        let state = self.client.state();
        match place {
            Place::Aside => state.aside.as_ref().map(|aside| aside.room.clone()),
            Place::Channel | Place::First => state.selected.clone(),
        }
    }

    /// The picker or the camera answered. Files for a conversation that is no
    /// longer the one shown ask where to go, as shared ones do, rather than
    /// land in another.
    pub fn pictures_taken(&mut self, files: Option<Vec<PathBuf>>) {
        let asked = self.outgoing.pictures_for.take();
        let Some(files) = files else {
            self.client
                .app
                .state
                .show_error(tr("Couldn't get the picture."));
            return;
        };
        if files.is_empty() {
            return;
        }
        match asked {
            Some((place, room)) if self.room_at(place) == room => {
                self.stage_picked(place, files);
            }
            _ => self.keep_for_later(files),
        }
    }
}
