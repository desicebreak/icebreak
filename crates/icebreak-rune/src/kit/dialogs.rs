//! The system's file dialogs, through Rune's `Tx` (the XDG portal on Linux,
//! IFileDialog on Windows, NSOpenPanel on macOS, the document pickers on
//! Android and iOS). A view asks with [`Window::ask`], which only queues:
//! `poll` runs after every handler and holds the `Tx`, so it shows the
//! dialog, one at a time. What is chosen comes back as handles, as the
//! platforms with no paths give them; [`Staging`] gives a handle without a
//! path a copy, off the window's thread, and what the core does with a
//! path goes on from there through the pump.

use std::{collections::VecDeque, path::PathBuf, sync::Arc};

use icebreak_core::{
    application::Action,
    chat::ServerPicture,
    i18n::{fill, tr},
    themes::media::{SOUND_EXTENSIONS, SoundSlot},
};
use rune::{FileDialogOptions, FileHandle, FileHandleResult, FileHandlesResult, Tx};

use crate::{
    pump::{DialogIcon, Inbound},
    staging::Staging,
    ui::settings::SettingsAsk,
    uploads::Place,
    window::Window,
};

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

/// A dialog a view or a plugin asked for.
pub enum Ask {
    /// One of a server's pictures.
    Picture(ServerPicture),
    /// The icon of a server being made or a group being edited.
    DialogIcon(DialogIcon),
    /// The avatar or banner of this account's own profile.
    ProfilePicture(icebreak_core::chat::ProfilePicture),
    /// A soundboard audio file.
    Sound,
    /// A custom app sound, decoded and saved under `root`.
    CustomSound { root: PathBuf, slot: SoundSlot },
    /// Files to go with the next message.
    Attach(Place),
    /// Where to save a message's attachment.
    SaveAttachment {
        item: String,
        index: usize,
        name: String,
    },
    /// A file for a slash command's attachment option.
    CommandFile(usize),
    /// Files for a bot form's file upload, by the form field's index.
    ModalFiles(usize),
    /// A file for a Settings page: a game, a theme, fonts, an icon.
    Settings(SettingsAsk),
    #[cfg(feature = "plugins")]
    PluginSave(icebreak_core::application::plugins::SaveAsk),
    #[cfg(feature = "plugins")]
    PluginOpen(icebreak_core::application::plugins::OpenAsk),
    #[cfg(feature = "plugins")]
    PluginFile,
}

impl Ask {
    /// A plugin's ask waits its turn; a person's later ask replaces an
    /// earlier one still waiting, as a second click would.
    fn is_plugin(&self) -> bool {
        match self {
            #[cfg(feature = "plugins")]
            Ask::PluginSave(_) | Ask::PluginOpen(_) | Ask::PluginFile => true,
            _ => false,
        }
    }

    fn show(self, tx: &mut Tx) {
        match self {
            Ask::Picture(kind) => {
                let title = match kind {
                    ServerPicture::Icon => tr("Change Server Icon"),
                    ServerPicture::Banner => tr("Upload Server Banner"),
                    ServerPicture::Splash => tr("Upload Invite Background"),
                    ServerPicture::RoleIcon => tr("Choose Role Icon"),
                    ServerPicture::Emoji => tr("Upload Emoji"),
                    ServerPicture::Sticker => tr("Upload Sticker"),
                };
                // Discord's stickers are PNG, APNG, JPEG or GIF.
                let kinds: &[&str] = if kind == ServerPicture::Sticker {
                    &["png", "apng", "jpg", "jpeg", "gif"]
                } else {
                    PICTURES
                };
                let options = options(title).filter(tr("Pictures"), kinds);
                tx.pick_file(options, move |w: &mut Window, result, _| {
                    w.picked_one(result, move |path| Inbound::Picked(kind, path));
                });
            }
            Ask::DialogIcon(target) => {
                let title = match target {
                    DialogIcon::NewServer => tr("Upload Server Icon"),
                    DialogIcon::Group => tr("Edit Group Icon"),
                };
                let options = options(title).filter(tr("Pictures"), PICTURES);
                tx.pick_file(options, move |w: &mut Window, result, _| {
                    w.picked_one(result, move |path| Inbound::PickedIcon(target, path));
                });
            }
            Ask::ProfilePicture(kind) => {
                let title = match kind {
                    icebreak_core::chat::ProfilePicture::Avatar => tr("Change Avatar"),
                    icebreak_core::chat::ProfilePicture::Banner => tr("Change Banner"),
                };
                let options = options(title).filter(tr("Pictures"), PICTURES);
                tx.pick_file(options, move |w: &mut Window, result, _| {
                    w.picked_one(result, move |path| Inbound::ProfilePicked(kind, path));
                });
            }
            Ask::Sound => {
                let options = options(tr("Upload Sound")).filter(tr("Audio"), &["mp3", "ogg"]);
                tx.pick_file(options, |w: &mut Window, result, _| {
                    w.picked_one(result, Inbound::PickedSound);
                });
            }
            Ask::CustomSound { root, slot } => {
                let options =
                    options(tr("Choose a custom sound")).filter(tr("Audio"), &SOUND_EXTENSIONS);
                tx.pick_file(options, move |w: &mut Window, result, _| {
                    w.picked_one(result, move |path| custom_sound(&root, slot, &path));
                });
            }
            Ask::Attach(place) => {
                let options = options(tr("Attach files"));
                tx.pick_files(options, move |w: &mut Window, result, _| {
                    w.picked_many(result, move |paths| Inbound::Attached(place, paths));
                });
            }
            Ask::SaveAttachment { item, index, name } => {
                let mut options = options(tr("Save attachment"));
                options.file_name = Some(name);
                tx.pick_save_file(options, move |w: &mut Window, result, _| {
                    w.saved_attachment(result, item, index);
                });
            }
            Ask::ModalFiles(index) => {
                let options = options(tr("Choose a file"));
                tx.pick_files(options, move |w: &mut Window, result, _| {
                    w.picked_many(result, move |files| Inbound::ModalFiles(index, files));
                });
            }
            Ask::Settings(ask) => show_settings(ask, tx),
            Ask::CommandFile(index) => {
                tx.pick_file(
                    options(tr("Choose a file")),
                    move |w: &mut Window, result, _| {
                        w.picked_one(result, move |path| Inbound::CommandFile {
                            index,
                            value: path.to_string_lossy().into_owned(),
                        });
                    },
                );
            }
            #[cfg(feature = "plugins")]
            Ask::PluginSave(ask) => crate::plugins::files::show_save(ask, tx),
            #[cfg(feature = "plugins")]
            Ask::PluginOpen(ask) => crate::plugins::files::show_open(ask, tx),
            #[cfg(feature = "plugins")]
            Ask::PluginFile => crate::plugins::files::show_file(tx),
        }
    }
}

pub(crate) fn options(title: &str) -> FileDialogOptions {
    FileDialogOptions {
        title: title.to_owned(),
        ..FileDialogOptions::default()
    }
}

/// A custom app sound decoded and saved, which is slow enough to leave the
/// window's thread: the chosen file's path is already local here.
fn custom_sound(root: &std::path::Path, slot: SoundSlot, path: &std::path::Path) -> Inbound {
    let result = crate::custom_sounds::decode(slot, path).and_then(|samples| {
        crate::custom_sounds::save(root, slot, &samples)
            .map_err(|error| fill(tr("Couldn't save the sound. {}"), &[&error.to_string()]))?;
        Ok(samples)
    });
    Inbound::CustomSound(slot, result)
}

/// What the window keeps for its dialogs.
#[derive(Default)]
pub struct Dialogs {
    asked: VecDeque<Ask>,
    /// A dialog is showing: Rune shows one at a time.
    open: bool,
    /// Ctrl+V asked for a paste into this composer.
    pub(crate) paste: Option<Place>,
    pub(crate) staging: Arc<Staging>,
}

impl Window {
    /// Asks for a dialog; it shows once the handler's frame is done.
    pub(crate) fn ask(&mut self, ask: Ask) {
        if !ask.is_plugin() {
            self.dialogs.asked.retain(Ask::is_plugin);
        }
        self.dialogs.asked.push_back(ask);
    }

    /// Shows the next dialog asked for, and starts a paste asked for, with
    /// the `Tx` `poll` has.
    pub(crate) fn run_dialogs(&mut self, tx: &mut Tx) {
        if let Some(place) = self.dialogs.paste.take() {
            crate::clipboard::read_paste(place, tx);
        }
        if self.dialogs.open {
            return;
        }
        if let Some(ask) = self.dialogs.asked.pop_front() {
            self.dialogs.open = true;
            ask.show(tx);
        }
    }

    /// A dialog was answered or never showed.
    pub(crate) fn answered(&mut self) {
        self.dialogs.open = false;
    }

    /// The one file chosen, as `make` has it by its local path.
    pub(crate) fn picked_one(
        &mut self,
        result: FileHandleResult,
        make: impl FnOnce(PathBuf) -> Inbound + Send + 'static,
    ) {
        self.answered();
        match result {
            Ok(Some(handle)) => self.local_files(vec![handle], move |paths| {
                paths.into_iter().next().map(make)
            }),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not show the file dialog"),
        }
    }

    /// The files chosen, as `make` has them by their local paths.
    pub(crate) fn picked_many(
        &mut self,
        result: FileHandlesResult,
        make: impl FnOnce(Vec<PathBuf>) -> Inbound + Send + 'static,
    ) {
        self.answered();
        match result {
            Ok(Some(handles)) => self.local_files(handles, move |paths| {
                (!paths.is_empty()).then(|| make(paths))
            }),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not show the file dialog"),
        }
    }

    /// Where an attachment is to be saved: the backend writes to a path, so
    /// a place with none (a document provider's) can't take it yet.
    fn saved_attachment(&mut self, result: FileHandleResult, item: String, index: usize) {
        self.answered();
        match result {
            Ok(Some(handle)) => match handle.path() {
                Some(path) => {
                    let path = path.to_owned();
                    self.dispatch(Action::SaveAttachment { item, index, path });
                }
                None => tracing::warn!(
                    name = handle.name(),
                    "saving an attachment needs a place with a path"
                ),
            },
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not show the save dialog"),
        }
    }

    /// Gives each handle a local path, copying those with none, then sends
    /// what `then` makes of the paths to the window. Off the window's thread:
    /// a copy streams a whole file. A handle that can't be read is left out,
    /// and logged.
    pub(crate) fn local_files(
        &self,
        handles: Vec<FileHandle>,
        then: impl FnOnce(Vec<PathBuf>) -> Option<Inbound> + Send + 'static,
    ) {
        self.local_results(handles, move |results| {
            let paths = results.into_iter().filter_map(Result::ok).collect();
            then(paths)
        });
    }

    /// [`Self::local_files`] for a caller that answers a failed copy too.
    pub(crate) fn local_results(
        &self,
        handles: Vec<FileHandle>,
        then: impl FnOnce(Vec<Result<PathBuf, String>>) -> Option<Inbound> + Send + 'static,
    ) {
        let Some(send) = self.pump.sender() else {
            return;
        };
        let staging = self.dialogs.staging.clone();
        self.client.runtime().handle().spawn_blocking(move || {
            let results = handles
                .iter()
                .map(|handle| {
                    staging.path_of(handle).map_err(|error| {
                        tracing::warn!(%error, name = handle.name(), "could not read the chosen file");
                        format!("Icebreak could not read {}.", handle.name())
                    })
                })
                .collect();
            if let Some(inbound) = then(results) {
                send(inbound);
            }
        });
    }
}

/// Shows the dialog asked for, with the `Tx` the window's `poll` has.
pub fn show_settings(ask: SettingsAsk, tx: &mut Tx) {
    let SettingsAsk {
        purpose,
        title,
        filters,
        many,
        save,
        picked,
    } = ask;
    let mut options = options(title);
    for (name, extensions) in filters {
        options = options.filter(name, extensions);
    }
    let found = move |paths: Vec<PathBuf>| Inbound::SettingsFiles(purpose, paths);
    if let Some(name) = save {
        options.file_name = Some(name);
        tx.pick_save_file(options, move |w: &mut Window, result, _| {
            w.answered();
            match result {
                Ok(Some(handle)) => match handle.path() {
                    Some(path) => picked(w, purpose, &[path.to_owned()]),
                    None => {
                        tracing::warn!(name = handle.name(), "saving needs a place with a path");
                    }
                },
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "could not show the save dialog"),
            }
        });
    } else if many {
        tx.pick_files(options, move |w: &mut Window, result, _| {
            w.picked_many(result, found);
        });
    } else {
        tx.pick_file(options, move |w: &mut Window, result, _| {
            w.picked_one(result, move |path| found(vec![path]));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_ask_replaces_an_earlier_one_but_not_a_plugins() {
        let mut asked: VecDeque<Ask> = VecDeque::new();
        asked.push_back(Ask::Sound);
        asked.retain(Ask::is_plugin);
        asked.push_back(Ask::CommandFile(1));
        assert_eq!(asked.len(), 1);
        assert!(matches!(asked[0], Ask::CommandFile(1)));
    }
}
