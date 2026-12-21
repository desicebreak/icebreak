//! Carries the backend's events and linking's progress from the Tokio
//! runtime to the window's thread. A task per stream receives on the
//! runtime, hands what came in batches to a channel and wakes the window,
//! whose `poll` takes them ([`Pump::next`]). No timer polls: an idle window
//! does nothing until something arrives.

use icebreak_media::decoders::decode_picture;
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};

use icebreak_discord_text::discord_link::Progress;
use icebreak_model::chat::Picture;
use icebreak_protocol::{
    chat::{Event, ServerPicture},
    desktop::{Heard, Tell},
    runtime::{BackgroundRuntime, BackgroundTask},
};
use rune::Waker;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::uploads::Place as UploadPlace;

/// The most events one batch carries, so a burst at sign-in still lets the
/// window draw between batches.
const BATCH: usize = 256;

/// What a dialog's icon is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogIcon {
    NewServer,
    Group,
}

pub enum Inbound {
    Events(Vec<Event>),
    /// The backend's events ended: it stopped.
    Stopped,
    Link(Progress),
    /// A picture chosen in the system's file dialog for a server's settings (by local path).
    Picked(ServerPicture, PathBuf),
    /// A picture chosen for the account's own profile.
    ProfilePicked(icebreak_protocol::chat::ProfilePicture, PathBuf),
    /// An icon chosen for a server being made or a group being edited.
    PickedIcon(DialogIcon, PathBuf),
    /// An audio file chosen in the system's file dialog for the server soundboard.
    PickedSound(PathBuf),
    /// The font files chosen, read off the UI thread, for the load asked (`apply.rs`).
    Fonts(u64, Vec<crate::apply::FontFile>),
    /// A custom app sound decoded and saved off the UI thread.
    CustomSound(
        icebreak_themes::themes::media::SoundSlot,
        Result<std::sync::Arc<[i16]>, String>,
    ),
    /// Files chosen in the system's file dialog to attach to a message.
    Attached(UploadPlace, Vec<PathBuf>),
    /// Files chosen in the system's file dialog for a bot form's file upload.
    ModalFiles(usize, Vec<PathBuf>),
    /// Files a Settings page's dialog opened, by what it asked them for.
    SettingsFiles(crate::ui::settings::Purpose, Vec<PathBuf>),
    /// A picture ready for the clipboard, as the PNG that Copy puts there.
    CopyPicture(rune::ClipboardImage),
    /// A staged image's thumbnail preview finished decoding.
    UploadPreview(PathBuf, Option<std::sync::Arc<Picture>>),
    /// A file chosen for a slash command's attachment option.
    CommandFile {
        index: usize,
        value: String,
    },
    /// Audio and camera devices listed off the UI thread.
    Devices(Result<icebreak_model::voice::Devices, String>),
    /// What the desktop heard: the tray, a notification's click, a later
    /// start of Icebreak.
    Heard(Heard),
    /// What the keybinds' watcher told, by the watch's count.
    Keybind(u64, crate::ui::keybinds::Told),
    /// A command line from `ICEBREAK_UI_TEST_CONTROL` on the isolated test display.
    Control(String),
    #[cfg(feature = "plugins")]
    PluginSaved {
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        saved: Result<Option<String>, String>,
    },
    #[cfg(feature = "plugins")]
    PluginOpened {
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        opened: Result<Option<icebreak_app_plugins::OpenedFile>, String>,
    },
    #[cfg(feature = "plugins")]
    PluginFile(PathBuf),
}

pub struct Pump {
    waker: Option<Waker>,
    sender: Sender<(u64, Inbound)>,
    receiver: Receiver<(u64, Inbound)>,
    /// Counts the backends followed; what an earlier one sent is dropped.
    generation: u64,
    link_generation: u64,
    /// The tasks receiving, which stop when dropped.
    backend: Option<BackgroundTask<()>>,
    linking: Option<BackgroundTask<()>>,
    /// Device enumeration task, kept alive until delivered.
    devices: Option<BackgroundTask<()>>,
    /// Test control file watcher (`scripts/ui-session`), when enabled.
    control: Option<BackgroundTask<()>>,
    /// Staged image thumbnail decoders, kept alive until delivered.
    previews: std::collections::HashMap<PathBuf, BackgroundTask<()>>,
}

impl Default for Pump {
    fn default() -> Self {
        let (sender, receiver) = channel();
        Self {
            waker: None,
            sender,
            receiver,
            generation: 0,
            link_generation: 0,
            backend: None,
            linking: None,
            devices: None,
            control: None,
            previews: std::collections::HashMap::new(),
        }
    }
}

impl Pump {
    /// The window's waker, which Rune gives once it runs.
    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn ready(&self) -> bool {
        self.waker.is_some()
    }

    /// Starts watching `ICEBREAK_UI_TEST_CONTROL` when running on the isolated test display.
    pub fn watch_control(&mut self, runtime: &BackgroundRuntime) {
        let Some(path) = crate::control_file::path() else {
            return;
        };
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let sender = self.sender.clone();
        self.control = Some(crate::control_file::watch(runtime, path, move |line| {
            if sender.send((0, Inbound::Control(line))).is_ok() {
                waker();
            }
        }));
    }

    /// Follows a new backend's events in place of the last one's.
    pub fn follow_events(
        &mut self,
        runtime: &BackgroundRuntime,
        mut events: UnboundedReceiver<Event>,
    ) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let sender = self.sender.clone();
        self.backend = Some(runtime.spawn(async move {
            while let Some(first) = events.recv().await {
                let mut batch = vec![first];
                while batch.len() < BATCH {
                    match events.try_recv() {
                        Ok(event) => batch.push(event),
                        Err(_) => break,
                    }
                }
                if sender.send((generation, Inbound::Events(batch))).is_err() {
                    return;
                }
                waker();
            }
            if sender.send((generation, Inbound::Stopped)).is_ok() {
                waker();
            }
        }));
    }

    /// Follows linking's progress in place of an earlier linking's.
    pub fn follow_linking(
        &mut self,
        runtime: &BackgroundRuntime,
        mut progress: UnboundedReceiver<Progress>,
    ) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        self.link_generation += 1;
        let generation = self.link_generation;
        let sender = self.sender.clone();
        self.linking = Some(runtime.spawn(async move {
            while let Some(step) = progress.recv().await {
                if sender.send((generation, Inbound::Link(step))).is_err() {
                    return;
                }
                waker();
            }
        }));
    }

    /// Decodes a staged image's thumbnail off the window thread and delivers it.
    pub fn preview_upload(&mut self, runtime: &BackgroundRuntime, path: PathBuf) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let sender = self.sender.clone();
        let key = path.clone();
        let task = runtime.spawn(async move {
            let target = path.clone();
            let picture = tokio::task::spawn_blocking(move || {
                std::fs::read(&target)
                    .ok()
                    .and_then(|data| decode_picture(&data, 240, 240))
                    .map(std::sync::Arc::new)
            })
            .await
            .ok()
            .flatten();
            if sender
                .send((0, Inbound::UploadPreview(path, picture)))
                .is_ok()
            {
                waker();
            }
        });
        self.previews.insert(key, task);
    }

    pub fn finish_preview(&mut self, path: &std::path::Path) {
        self.previews.remove(path);
    }

    pub fn retain_previews(&mut self, keep: impl Fn(&PathBuf) -> bool) {
        self.previews.retain(|path, _| keep(path));
    }

    /// Hands what the desktop hears, from its own threads, to the window's
    /// `poll`: always delivered, whichever backend runs. `first` runs on
    /// the hearing thread before the window wakes, for what has to happen
    /// even while the window is closed (opening it). None until Rune gives
    /// the waker.
    pub fn tell(&self, first: impl Fn(&Heard) + Send + Sync + 'static) -> Option<Tell> {
        let send = self.sender()?;
        Some(std::sync::Arc::new(move |heard: Heard| {
            first(&heard);
            send(Inbound::Heard(heard));
        }))
    }

    /// Hands what another thread has for the window to its `poll`, waking
    /// it: always delivered, whichever backend runs. None until Rune gives
    /// the waker.
    pub fn sender(&self) -> Option<impl Fn(Inbound) + Send + Sync + 'static> {
        let waker = self.waker.clone()?;
        let sender = self.sender.clone();
        Some(move |inbound| {
            if sender.send((0, inbound)).is_ok() {
                waker();
            }
        })
    }

    /// Lists audio and camera devices off the UI thread, sending the result
    /// back as [`Inbound::Devices`].
    pub fn list_devices(&mut self, runtime: &BackgroundRuntime) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let sender = self.sender.clone();
        self.devices = Some(runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(icebreak_media::voice_devices::list_devices)
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
            if sender.send((0, Inbound::Devices(result))).is_ok() {
                waker();
            }
        }));
    }

    /// Linking stopped: its task goes.
    pub fn stop_linking(&mut self) {
        if self.linking.take().is_some() {
            self.link_generation += 1;
        }
    }

    /// Check the source again after each delivery. A sign-in update can
    /// start a replacement stream while older updates are still queued.
    pub fn next(&self) -> Option<Inbound> {
        self.receiver.try_iter().find_map(|(source, inbound)| {
            let current = match inbound {
                Inbound::Link(_) => self.link_generation,
                Inbound::Picked(..)
                | Inbound::ProfilePicked(..)
                | Inbound::PickedIcon(..)
                | Inbound::PickedSound(_)
                | Inbound::CustomSound(..)
                | Inbound::Fonts(..)
                | Inbound::Attached(..)
                | Inbound::ModalFiles(..)
                | Inbound::SettingsFiles(..)
                | Inbound::UploadPreview(..)
                | Inbound::CopyPicture(_)
                | Inbound::CommandFile { .. }
                | Inbound::Devices(_)
                | Inbound::Heard(_)
                | Inbound::Keybind(..)
                | Inbound::Control(_) => {
                    return Some(inbound);
                }
                #[cfg(feature = "plugins")]
                Inbound::PluginSaved { .. }
                | Inbound::PluginOpened { .. }
                | Inbound::PluginFile(_) => {
                    return Some(inbound);
                }
                Inbound::Events(_) | Inbound::Stopped => self.generation,
            };
            (source == current).then_some(inbound)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_sign_in_discards_queued_progress_but_keeps_backend_events() {
        let mut pump = Pump::default();
        pump.sender
            .send((0, Inbound::Link(Progress::Expired)))
            .unwrap();
        pump.sender.send((0, Inbound::Stopped)).unwrap();
        pump.link_generation += 1;
        assert!(matches!(pump.next(), Some(Inbound::Stopped)));
        assert!(pump.next().is_none());
    }
}
