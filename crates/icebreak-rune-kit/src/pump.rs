//! Carries the backend's events from the Tokio
//! runtime to the window's thread. A task per stream receives on the
//! runtime, hands what came in batches to a channel and wakes the window,
//! whose `poll` takes them ([`Pump::next`]). No timer polls: an idle window
//! does nothing until something arrives.

use icebreak_media::decoders::decode_picture;
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
};

use icebreak_protocol::{
    chat::{Event, ServerPicture},
    desktop::{Heard, Tell},
    runtime::{BackgroundRuntime, BackgroundTask},
};
use rune::Waker;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{call_watch::CallWatch, uploads::Place as UploadPlace};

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
    /// Where a phone's newest voice state waits ([`CallWatch`]).
    Voice(crate::call_watch::Latest),
    /// The backend's events ended: it stopped.
    Stopped,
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
    /// The copies of the files another app shared, by the share's count, and
    /// whether some were left out.
    Shared(u64, Vec<PathBuf>, bool),
    /// Files chosen in the system's file dialog to attach to a message.
    Attached(UploadPlace, Vec<PathBuf>),
    /// Files chosen in the system's file dialog for a bot form's file upload.
    ModalFiles(usize, Vec<PathBuf>),
    /// Files a Settings page's dialog opened, by what it asked them for.
    SettingsFiles(crate::ui::settings::Purpose, Vec<PathBuf>),
    /// A file a Settings page saved couldn't be written to where it was
    /// asked, and why.
    SettingsSaveFailed(crate::ui::settings::Purpose, String),
    /// A picture ready for the clipboard, as the PNG that Copy puts there.
    CopyPicture(rune::ClipboardImage),
    /// A staged image finished decoding, as its thumbnail or large.
    UploadPreview(PathBuf, Option<crate::uploads::Decoded>),
    /// A file chosen for a slash command's attachment option.
    CommandFile {
        index: usize,
        value: String,
    },
    /// Audio and camera devices listed off the UI thread.
    Devices(Result<icebreak_model::voice::Devices, String>),
    /// A message's reading ended, or couldn't start.
    Spoken(u64, Result<(), icebreak_audio::speech::SpeechError>),
    /// What the desktop heard: the tray, a notification's click, a later
    /// start of Icebreak.
    Heard(Heard),
    /// What the keybinds' watcher told, by the watch's count.
    Keybind(u64, crate::ui::keybinds::Told),
    /// A command line from `ICEBREAK_UI_TEST_CONTROL` on the isolated test display.
    Control(String),
    /// The plugin system's notices, whichever backend runs.
    #[cfg(feature = "plugins")]
    PluginEvents(Vec<Event>),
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

/// Takes what arrived where the window doesn't run.
pub type Quiet = std::sync::Arc<dyn Fn() + Send + Sync>;

pub struct Pump {
    waker: Option<Waker>,
    /// A phone's, called beside the waker, whose frames don't run while the
    /// app is in the background.
    quiet: Option<Quiet>,
    sender: Sender<(u64, Inbound)>,
    receiver: Receiver<(u64, Inbound)>,
    /// Counts the backends followed; what an earlier one sent is dropped.
    generation: u64,
    /// The tasks receiving, which stop when dropped.
    backend: Option<BackgroundTask<()>>,
    /// The plugin system's notices, followed from when it first opens.
    #[cfg(feature = "plugins")]
    plugins: Option<BackgroundTask<()>>,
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
            quiet: None,
            sender,
            receiver,
            generation: 0,
            backend: None,
            #[cfg(feature = "plugins")]
            plugins: None,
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

    /// Calls `quiet` as events arrive, for backends followed from now on.
    pub fn set_quiet(&mut self, quiet: Quiet) {
        self.quiet = Some(quiet);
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
        mut calls: Option<CallWatch>,
    ) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let sender = self.sender.clone();
        let quiet = self.quiet.clone();
        self.backend = Some(runtime.spawn(async move {
            while let Some(first) = events.recv().await {
                let mut batch = vec![first];
                while batch.len() < BATCH {
                    match events.try_recv() {
                        Ok(event) => batch.push(event),
                        Err(_) => break,
                    }
                }
                let voice = calls.as_mut().and_then(|calls| calls.take(&mut batch));
                let held = voice.is_none() && batch.is_empty();
                // A call's voice states alone wait for the window: the
                // system hears of the call from `CallWatch`.
                let arrived = !batch.is_empty();
                if !batch.is_empty() && sender.send((generation, Inbound::Events(batch))).is_err() {
                    return;
                }
                if let Some(voice) = voice
                    && sender.send((generation, Inbound::Voice(voice))).is_err()
                {
                    return;
                }
                if !held {
                    waker();
                }
                if arrived && let Some(quiet) = &quiet {
                    quiet();
                }
            }
            if sender.send((generation, Inbound::Stopped)).is_ok() {
                waker();
                if let Some(quiet) = &quiet {
                    quiet();
                }
            }
        }));
    }

    /// Follows the plugin system's notices, for as long as the window lives.
    #[cfg(feature = "plugins")]
    pub fn follow_plugins(
        &mut self,
        runtime: &BackgroundRuntime,
        mut events: UnboundedReceiver<Event>,
    ) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let sender = self.sender.clone();
        let quiet = self.quiet.clone();
        self.plugins = Some(runtime.spawn(async move {
            loop {
                let mut batch = Vec::new();
                if events.recv_many(&mut batch, BATCH).await == 0
                    || sender.send((0, Inbound::PluginEvents(batch))).is_err()
                {
                    return;
                }
                waker();
                if let Some(quiet) = &quiet {
                    quiet();
                }
            }
        }));
    }

    /// Decodes a staged image, to fit `side`, off the window thread and
    /// delivers it.
    pub fn preview_upload(&mut self, runtime: &BackgroundRuntime, path: PathBuf, side: u32) {
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let sender = self.sender.clone();
        let key = path.clone();
        let task = runtime.spawn(async move {
            let target = path.clone();
            let picture = tokio::task::spawn_blocking(move || {
                let data = std::fs::read(&target).ok()?;
                let picture = decode_picture(&data, side, side)?;
                let size = icebreak_media::decoders::picture_size(&data)
                    .unwrap_or((picture.width, picture.height));
                let picture = std::sync::Arc::new(picture);
                Some(crate::uploads::Decoded { picture, size })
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

    /// Check the source again after each delivery: a new backend can
    /// start while an older one's events are still queued.
    pub fn next(&self) -> Option<Inbound> {
        self.receiver.try_iter().find_map(|(source, inbound)| {
            let current = match inbound {
                Inbound::Picked(..)
                | Inbound::ProfilePicked(..)
                | Inbound::PickedIcon(..)
                | Inbound::PickedSound(_)
                | Inbound::CustomSound(..)
                | Inbound::Fonts(..)
                | Inbound::Attached(..)
                | Inbound::Shared(..)
                | Inbound::ModalFiles(..)
                | Inbound::SettingsFiles(..)
                | Inbound::SettingsSaveFailed(..)
                | Inbound::UploadPreview(..)
                | Inbound::CopyPicture(_)
                | Inbound::CommandFile { .. }
                | Inbound::Devices(_)
                | Inbound::Spoken(..)
                | Inbound::Heard(_)
                | Inbound::Keybind(..)
                | Inbound::Control(_) => {
                    return Some(inbound);
                }
                #[cfg(feature = "plugins")]
                Inbound::PluginEvents(_)
                | Inbound::PluginSaved { .. }
                | Inbound::PluginOpened { .. }
                | Inbound::PluginFile(_) => {
                    return Some(inbound);
                }
                Inbound::Events(_) | Inbound::Voice(_) | Inbound::Stopped => self.generation,
            };
            if source != current {
                return None;
            }
            match inbound {
                Inbound::Voice(latest) => latest
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                    .map(|state| Inbound::Events(vec![Event::Voice(state)])),
                inbound => Some(inbound),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_backend_discards_the_old_ones_queued_events_but_not_files() {
        let mut pump = Pump::default();
        pump.sender.send((0, Inbound::Stopped)).unwrap();
        pump.sender
            .send((0, Inbound::PickedSound(PathBuf::from("a.ogg"))))
            .unwrap();
        pump.generation += 1;
        assert!(matches!(pump.next(), Some(Inbound::PickedSound(_))));
        assert!(pump.next().is_none());
    }
}
