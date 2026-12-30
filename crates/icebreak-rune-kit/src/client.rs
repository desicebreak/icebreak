//! The application and its backend: actions go to the application, its
//! effects to the backend, and the backend's events back to the
//! application. The same loop as icebreak-iced's `client.rs`, carrying the
//! effects the Rune window shows so far; the rest are dropped here until
//! the parts of the window that use them are ported (docs/client/rune.md).

use icebreak_app_account::prelude::*;
use icebreak_app_conversation::traits::SpeechActions;
use std::{path::PathBuf, sync::Arc};

use icebreak_app_state::{Action, AppState, Application, Effect};
use icebreak_audio::{sounds::Sound, speech::SpeechError};
use icebreak_core::{
    application::{DriverActions, new_application},
    backend::Backend,
};
use icebreak_protocol::{
    chat::{Alert, Event},
    desktop::calls::Ask,
    runtime::BackgroundRuntime,
};
use tokio::sync::mpsc::UnboundedReceiver;

#[cfg(feature = "plugins")]
mod plugins;

pub struct Client {
    runtime: Arc<BackgroundRuntime>,
    root: PathBuf,
    pub app: Application,
    /// Icebreak's version, as a plugin reads it.
    pub version: String,
    /// Whether others are told of typing (Settings' "Let others see when you're typing").
    pub share_typing: bool,
    backend: Option<Backend>,
    /// The backend's events, until the window's pump takes them.
    events: Option<UnboundedReceiver<Event>>,
    /// An external URL the core asked to confirm before opening.
    ask_to_open: Option<String>,
    /// Queued request to refresh audio/video devices.
    list_devices: bool,
    /// Pending camera preview change from `Effect::PreviewCamera`.
    preview_camera: Option<Option<(Option<String>, icebreak_model::picture::Feed)>>,
    /// Queued external URLs to open via `rune::Tx::open_url`.
    open_urls: Vec<String>,
    /// What the core asked of the desktop since the window last looked.
    for_desktop: ForDesktop,
    #[cfg(feature = "plugins")]
    plugin_notices: plugins::Notices,
    #[cfg(feature = "plugins")]
    plugin_copy_texts: Vec<String>,
    #[cfg(feature = "plugins")]
    plugin_confirm_open: Option<(String, String)>,
    #[cfg(feature = "plugins")]
    plugin_open_settings: Option<String>,
    #[cfg(feature = "plugins")]
    plugin_voice_settings: Option<icebreak_app_plugins::VoiceChange>,
    #[cfg(feature = "plugins")]
    plugin_saves: Vec<icebreak_app_plugins::SaveAsk>,
    #[cfg(feature = "plugins")]
    plugin_opens: Vec<icebreak_app_plugins::OpenAsk>,
    #[cfg(feature = "plugins")]
    plugin_page_dirty: bool,
    #[cfg(feature = "plugins")]
    plugin_interface: bool,
}

/// A message to read aloud (`Effect::Speak`), or the reading to stop.
pub enum SpeechOrder {
    Speak { id: u64, text: String },
    Stop,
}

/// Notifications, sounds, a copied picture and speech, for the desktop around the
/// window (`desktop.rs`) to show, play, copy and read.
#[derive(Default)]
pub struct ForDesktop {
    pub alerts: Vec<Alert>,
    /// Each at a share of its loudness, from 0 to 1.
    pub sounds: Vec<(Sound, f32)>,
    pub picture: Option<Vec<u8>>,
    /// What to read aloud now, or to stop reading: only the last asked.
    pub speech: Option<SpeechOrder>,
}

impl ForDesktop {
    pub fn is_empty(&self) -> bool {
        self.alerts.is_empty()
            && self.sounds.is_empty()
            && self.picture.is_none()
            && self.speech.is_none()
    }
}

impl Client {
    pub fn new(runtime: Arc<BackgroundRuntime>, root: PathBuf) -> Self {
        let mut app = new_application();
        app.emoji_drawn = Some(crate::emoji_fonts::draws);
        app.waits_to_show = true;
        Self {
            runtime,
            root,
            app,
            version: String::new(),
            share_typing: true,
            backend: None,
            events: None,
            ask_to_open: None,
            list_devices: false,
            preview_camera: None,
            open_urls: Vec::new(),
            for_desktop: ForDesktop::default(),
            #[cfg(feature = "plugins")]
            plugin_notices: plugins::Notices::default(),
            #[cfg(feature = "plugins")]
            plugin_copy_texts: Vec::new(),
            #[cfg(feature = "plugins")]
            plugin_confirm_open: None,
            #[cfg(feature = "plugins")]
            plugin_open_settings: None,
            #[cfg(feature = "plugins")]
            plugin_voice_settings: None,
            #[cfg(feature = "plugins")]
            plugin_saves: Vec::new(),
            #[cfg(feature = "plugins")]
            plugin_opens: Vec::new(),
            #[cfg(feature = "plugins")]
            plugin_page_dirty: false,
            #[cfg(feature = "plugins")]
            plugin_interface: false,
        }
    }

    pub fn runtime(&self) -> &Arc<BackgroundRuntime> {
        &self.runtime
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    pub fn state(&self) -> &AppState {
        &self.app.state
    }

    /// The backend's events once it has started, for the pump.
    pub fn take_events(&mut self) -> Option<UnboundedReceiver<Event>> {
        self.events.take()
    }

    /// Asks the running backend to act on the call, from any thread.
    pub fn call_ask(&self) -> Option<Ask> {
        let commands = self.backend.as_ref()?.commands();
        Some(Arc::new(move |command| {
            let command = icebreak_protocol::chat::Command::Voice(command);
            // Gone with its backend, and the call with it.
            let _ = commands.send(command);
        }))
    }

    /// An external link the core asked to confirm before leaving Icebreak.
    pub fn take_ask_to_open(&mut self) -> Option<String> {
        self.ask_to_open.take()
    }

    /// Queue an external URL to be opened through Rune's `Tx::open_url`.
    pub fn queue_open_url(&mut self, url: impl Into<String>) {
        self.open_urls.push(url.into());
    }

    /// Drain queued external URLs for `Window::poll`.
    pub fn take_open_urls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.open_urls)
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_copy_texts(&mut self) -> Vec<String> {
        std::mem::take(&mut self.plugin_copy_texts)
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_confirm_open(&mut self) -> Option<(String, String)> {
        self.plugin_confirm_open.take()
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_open_settings(&mut self) -> Option<String> {
        self.plugin_open_settings.take()
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_voice_settings(&mut self) -> Option<icebreak_app_plugins::VoiceChange> {
        self.plugin_voice_settings.take()
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_saves(&mut self) -> Vec<icebreak_app_plugins::SaveAsk> {
        std::mem::take(&mut self.plugin_saves)
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_opens(&mut self) -> Vec<icebreak_app_plugins::OpenAsk> {
        std::mem::take(&mut self.plugin_opens)
    }

    /// Whether the enabled plugins changed what they ask of the window
    /// (`Effect::Interface`) since last asked.
    #[cfg(feature = "plugins")]
    pub fn take_plugin_interface(&mut self) -> bool {
        std::mem::take(&mut self.plugin_interface)
    }

    #[cfg(feature = "plugins")]
    pub fn take_plugin_page_dirty(&mut self) -> bool {
        std::mem::take(&mut self.plugin_page_dirty)
    }

    /// Returns true once when the core asked to list audio/video devices.
    pub fn take_list_devices(&mut self) -> bool {
        std::mem::take(&mut self.list_devices)
    }

    /// Returns the newest camera preview request from the core, if any.
    pub fn take_preview_camera(
        &mut self,
    ) -> Option<Option<(Option<String>, icebreak_model::picture::Feed)>> {
        self.preview_camera.take()
    }

    /// What the core asked of the desktop since the last call; nothing
    /// allocated while it asked nothing.
    pub fn take_for_desktop(&mut self) -> Option<ForDesktop> {
        (!self.for_desktop.is_empty()).then(|| std::mem::take(&mut self.for_desktop))
    }

    pub fn dispatch(&mut self, action: Action) {
        let effects = self.app.dispatch(action);
        self.execute(effects);
    }

    /// Shows the conversation on its way once it's waited long enough for
    /// its pictures; how much longer it waits otherwise.
    pub fn show_opening(&mut self) -> Option<std::time::Duration> {
        let left = self.app.state.opening.as_ref()?.patience()?;
        if left.is_zero() {
            let effects = self.app.open_ready();
            self.execute(effects);
            return None;
        }
        Some(left)
    }

    pub fn apply(&mut self, event: Event) {
        let effects = self.app.apply(event);
        self.execute(effects);
    }

    /// The reading numbered `id` ended, or couldn't start.
    pub fn speech_ended(&mut self, id: u64, result: Result<(), SpeechError>) {
        self.app.speech_ended(id, result);
    }

    /// The backend's events ended: it stopped.
    pub fn stopped(&mut self) {
        self.app.stopped();
        self.backend = None;
    }

    fn execute(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Start(which) => {
                    self.backend = None;
                    let (backend, events) = Backend::start(
                        self.runtime.clone(),
                        self.root.clone(),
                        icebreak_core::chat::registered(),
                        which,
                    );
                    self.backend = Some(backend);
                    self.events = Some(events);
                    #[cfg(feature = "plugins")]
                    self.start_plugins();
                }
                Effect::Backend(icebreak_protocol::chat::Command::Room(
                    icebreak_protocol::chat::RoomCommand::Typing { .. },
                )) if !self.share_typing => {}
                Effect::Backend(command) => {
                    let result = match &self.backend {
                        Some(backend) => backend.send(command),
                        None => Err(command),
                    };
                    if let Err(command) = result {
                        // Tests lay the window out signed in with no
                        // backend, which isn't one that stopped.
                        #[cfg(feature = "testing")]
                        let told = self.app.state.notice.clone();
                        self.app.backend_failed(&command);
                        #[cfg(feature = "testing")]
                        if self.backend.is_none() {
                            self.app.state.notice = told;
                        }
                    }
                }
                // Dropped, the backend stops; its events end, and the
                // pump drops what it still sent.
                Effect::Stop => self.backend = None,
                Effect::OpenPage(page) => self.open_urls.push(page),
                Effect::AskToOpen(url) => self.ask_to_open = Some(url),
                Effect::Notify(alert) => self.for_desktop.alerts.push(alert),
                Effect::Sound(sound) => self.for_desktop.sounds.push((sound, 1.0)),
                Effect::SoundAt(sound, share) => self.for_desktop.sounds.push((sound, share)),
                Effect::CopyPicture(bytes) => self.for_desktop.picture = Some(bytes),
                Effect::Speak { id, text } => {
                    self.for_desktop.speech = Some(SpeechOrder::Speak { id, text });
                }
                Effect::StopSpeaking => self.for_desktop.speech = Some(SpeechOrder::Stop),
                Effect::ListDevices => self.list_devices = true,
                Effect::PreviewCamera(camera) => self.preview_camera = Some(camera),
                #[cfg(feature = "plugins")]
                Effect::CopyText(text) => self.plugin_copy_texts.push(text),
                #[cfg(feature = "plugins")]
                Effect::ConfirmOpen { url, plugin } => {
                    self.plugin_confirm_open = Some((url, plugin));
                }
                #[cfg(feature = "plugins")]
                Effect::Plugin(effect) => {
                    use icebreak_app_plugins::Effect as PluginEffect;
                    match effect {
                        PluginEffect::VoiceSettings(change) => {
                            self.plugin_voice_settings = Some(change);
                        }
                        PluginEffect::OpenSettings(section) => {
                            self.plugin_open_settings = Some(section);
                        }
                        PluginEffect::Status { .. } | PluginEffect::Page => {
                            self.plugin_page_dirty = true;
                        }
                        PluginEffect::Interface => self.plugin_interface = true,
                        PluginEffect::Consent(_)
                        | PluginEffect::Slots
                        | PluginEffect::Identity
                        | PluginEffect::Overlay
                        | PluginEffect::Recording
                        | PluginEffect::CodeBlocks => {}
                        PluginEffect::SaveFile(ask) => self.plugin_saves.push(ask),
                        PluginEffect::OpenFile(ask) => self.plugin_opens.push(ask),
                    }
                }
                #[cfg(not(feature = "plugins"))]
                #[allow(
                    unreachable_patterns,
                    reason = "icebreak-core/plugins adds Effect variants when unified with the root crate"
                )]
                _ => tracing::debug!("ignoring unported core effect in Rune window"),
            }
        }
    }
}
