//! Files waiting to go with the next message (the channel composer, the
//! thread beside it, or the New Thread form's first message), drag-and-drop
//! onto the window with Discord's upload/refusal card, and attachment saving.

mod shown;
mod tray;

pub use shown::shown_overlay;
pub use tray::{aside_tray, facts, first_tray, tray};

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use icebreak_app_state::{Action, PickerAction};
use icebreak_model::chat::Picture;
use icebreak_text::i18n::tr;
use rune::{El, col, el, text};

use crate::widgets::{Kind, button};
use crate::{
    look::{rgb, type_},
    window::Window,
};

const DROP_CARD_W: f32 = 320.0;

/// Which composer a staged file list, file dialog, or drop targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    Channel,
    Aside,
    First,
}

impl Place {
    fn key(self) -> &'static str {
        match self {
            Place::Channel => "channel",
            Place::Aside => "aside",
            Place::First => "first",
        }
    }
}

/// A staged picture as decoded to show here, and the size it is sent at.
pub struct Decoded {
    pub picture: Arc<Picture>,
    pub size: (u32, u32),
}

/// Window-local state for staged file previews and drag-and-drop feedback.
#[derive(Default)]
pub struct UploadsUi {
    /// Decoded thumbnails for staged images, keyed by path (`None` while decoding).
    pub thumbnails: HashMap<PathBuf, Option<Decoded>>,
    /// The staged files' cards: what is written on them, and what is open.
    pub tray: tray::Tray,
    /// Which composer a file drag is currently hovering over.
    pub dragging: Option<Place>,
    /// Why the last drop was refused: title and help text.
    pub refusal: Option<(String, String)>,
}

impl Window {
    /// Open the system file dialog to attach files to `place`.
    pub fn attach_files(&mut self, place: Place) {
        if !self.can_attach_at(place) {
            return;
        }
        self.ask(crate::dialogs::Ask::Attach(place));
    }

    /// Read files or pictures from the clipboard (if any) and stage them on the
    /// active composer, through Rune's clipboard. Leaves text pasting to Rune's
    /// focused `TextEdit`.
    pub fn try_paste_attachments(&mut self) {
        let state = self.client.state();
        // What's written in the channel stays there while a thread is beside it.
        let place = if self.composer.focused && self.can_attach_at(Place::Channel) {
            Place::Channel
        } else if state.new_thread().is_some() && self.can_attach_at(Place::First) {
            Place::First
        } else if state.aside.is_some() && self.can_attach_at(Place::Aside) {
            Place::Aside
        } else if self.can_attach_at(Place::Channel) {
            Place::Channel
        } else {
            return;
        };
        // `poll` has the `Tx` the clipboard is read with.
        self.dialogs.paste = Some(place);
    }

    /// Handle files dropped onto `place` (or chosen via dialog when `from_drop` is false).
    pub fn stage_dropped(&mut self, place: Place, paths: &[PathBuf]) {
        self.uploads.dragging = None;
        if paths.is_empty() {
            return;
        }
        let state = self.client.state();
        let (can_attach, refusal) = match place {
            Place::Channel => (state.can_attach(), state.drop_refusal(paths)),
            Place::Aside => (state.aside_can_attach(), state.aside_drop_refusal(paths)),
            Place::First => (state.can_attach_first(), state.first_drop_refusal(paths)),
        };
        let stage = match place {
            Place::Channel => Action::Stage,
            Place::Aside => Action::StageAside,
            Place::First => |value| Action::Picker(PickerAction::StageFirst(value)),
        };
        // When attaching isn't allowed (e.g. while editing), forward to core so it explains why.
        if !can_attach {
            self.dispatch(stage(paths.to_vec()));
            return;
        }
        if let Some(refusal) = refusal {
            self.uploads.refusal = Some((refusal.title().to_owned(), refusal.help()));
            return;
        }
        self.uploads.refusal = None;
        self.dispatch(stage(paths.to_vec()));
        self.sync_uploads();
    }

    /// Stage files returned from the system file picker for `place`.
    pub fn stage_picked(&mut self, place: Place, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let action = match place {
            Place::Channel => Action::Stage(paths),
            Place::Aside => Action::StageAside(paths),
            Place::First => Action::Picker(PickerAction::StageFirst(paths)),
        };
        self.dispatch(action);
        self.sync_uploads();
    }

    /// Open the system save dialog for a message attachment.
    pub fn save_attachment(&mut self, item: String, index: usize, name: String) {
        self.ask(crate::dialogs::Ask::SaveAttachment { item, index, name });
    }

    /// Update drag-over state when a file drag enters or leaves `place`.
    pub fn set_drop_hover(&mut self, place: Place, over: bool) {
        if over {
            self.uploads.dragging = Some(place);
            self.uploads.refusal = None;
        } else if self.uploads.dragging == Some(place) {
            self.uploads.dragging = None;
        }
    }

    /// Prune stale staged thumbnails and start decoding previews for new staged images.
    pub fn sync_uploads(&mut self) {
        self.sync_staged_fields();
        let state = self.client.state();
        let staged = state.staged();
        let aside = state.aside_staged();
        let first = state.new_thread().map_or(&[][..], |form| &form.files);
        if staged.is_empty()
            && aside.is_empty()
            && first.is_empty()
            && self.uploads.thumbnails.is_empty()
        {
            return;
        }
        self.uploads.thumbnails.retain(|path, _| {
            staged
                .iter()
                .chain(aside)
                .chain(first)
                .any(|file| &file.path == path)
        });
        let thumbs = &self.uploads.thumbnails;
        self.pump.retain_previews(|path| thumbs.contains_key(path));
        let to_decode: Vec<PathBuf> = staged
            .iter()
            .chain(aside)
            .chain(first)
            .filter(|file| file.image && !self.uploads.thumbnails.contains_key(&file.path))
            .map(|file| file.path.clone())
            .collect();
        if to_decode.is_empty() {
            return;
        }
        let runtime = self.client.runtime().clone();
        for path in to_decode {
            self.uploads.thumbnails.insert(path.clone(), None);
            self.pump.preview_upload(&runtime, path, tray::DECODED);
        }
    }

    pub fn upload_preview(&mut self, path: PathBuf, preview: Option<Decoded>) {
        if let Some(shown) = &mut self.uploads.tray.shown
            && shown.path == path
        {
            shown.large = preview.map(|preview| preview.picture);
            return;
        }
        if let Some(slot) = self.uploads.thumbnails.get_mut(&path) {
            *slot = preview;
        }
    }

    pub fn can_attach_at(&self, place: Place) -> bool {
        let state = self.client.state();
        match place {
            Place::Channel => state.can_attach(),
            Place::Aside => state.aside_can_attach(),
            Place::First => state.can_attach_first(),
        }
    }
}

/// Overlay card while files are dragged over the window, or explaining why a drop was refused.
pub fn drop_overlay(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let dragging = w.uploads.dragging.filter(|&place| w.can_attach_at(place));
    let refusal = w.uploads.refusal.as_ref();
    if dragging.is_none() && refusal.is_none() {
        return None;
    }

    let (ground, inner) = if let Some(place) = dragging {
        let dest = match place {
            Place::Aside => state
                .aside_room()
                .map(|room| state.destination(room))
                .unwrap_or_default(),
            Place::Channel | Place::First => state.upload_destination(),
        };
        let card = col()
            .w_full()
            .padding(20.0)
            .gap(8.0)
            .items_center()
            .child(
                text(format!("{}{dest}", tr("Upload to ")))
                    .font(type_::TITLE)
                    .color(look.on_accent)
                    .wrap(),
            )
            .child(
                text(tr("You can add comments before uploading."))
                    .font(type_::ROW)
                    .color(look.on_accent)
                    .wrap(),
            );
        (look.accent, card)
    } else if let Some((title, help)) = refusal {
        let card = col()
            .w_full()
            .padding(20.0)
            .gap(10.0)
            .items_center()
            .child(
                text(title.clone())
                    .font(type_::TITLE)
                    .color(look.on_danger)
                    .wrap(),
            )
            .child(
                text(help.clone())
                    .font(type_::ROW)
                    .color(look.on_danger)
                    .wrap(),
            )
            .child(button(
                look,
                "upload/refusal-dismiss",
                tr("Got It"),
                Kind::Plain,
                Some(|w| w.uploads.refusal = None),
            ));
        (look.danger, card)
    } else {
        return None;
    };

    let card = col()
        .key(if dragging.is_some() {
            "upload/drop-card"
        } else {
            "upload/refusal-card"
        })
        .w(DROP_CARD_W)
        .padding(8.0)
        .radius(12.0)
        .fill(ground)
        .child(inner);

    Some(
        el().key("upload/overlay")
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .fill(rgb(0x000000).alpha(0.65))
            .center()
            .on_press(|w: &mut Window| w.uploads.refusal = None)
            .child(card),
    )
}
