//! The application and its backend: actions go to the application, its
//! effects to the backend, and the backend's events back to the
//! application. The same loop as icebreak-iced's `client.rs`, carrying the
//! effects the Rune window shows so far; the rest are dropped here until
//! the parts of the window that use them are ported (docs/client/rune.md).

use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_core::application::discord_account::traits::*;
use std::{path::PathBuf, sync::Arc};

use icebreak_app_state::{Action, AppState, Application, Effect};
use icebreak_audio::sounds::Sound;
use icebreak_core::{application::new_application, backend::Backend};
use icebreak_discord_text::discord_link::Progress;
use icebreak_protocol::{
    chat::{Alert, Event},
    runtime::{BackgroundRuntime, BackgroundTask},
};
use tokio::sync::mpsc::UnboundedReceiver;

pub struct Client {
    runtime: Arc<BackgroundRuntime>,
    root: PathBuf,
    pub app: Application,
    /// Whether others are told of typing (Settings' "Let others see when you're typing").
    pub share_typing: bool,
    backend: Option<Backend>,
    /// The backend's events, until the window's pump takes them.
    events: Option<UnboundedReceiver<Event>>,
    /// Linking a Discord account, while it runs: dropping it stops it.
    linking: Option<BackgroundTask<()>>,
    link_progress: Option<UnboundedReceiver<Progress>>,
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

/// Notifications, sounds and a copied picture, for the desktop around the
/// window (`desktop.rs`) to show, play and copy.
#[derive(Default)]
pub struct ForDesktop {
    pub alerts: Vec<Alert>,
    /// Each at a share of its loudness, from 0 to 1.
    pub sounds: Vec<(Sound, f32)>,
    pub picture: Option<Vec<u8>>,
}

impl ForDesktop {
    pub fn is_empty(&self) -> bool {
        self.alerts.is_empty() && self.sounds.is_empty() && self.picture.is_none()
    }
}

impl Client {
    pub fn new(runtime: Arc<BackgroundRuntime>, root: PathBuf) -> Self {
        Self {
            runtime,
            root,
            app: new_application(),
            share_typing: true,
            backend: None,
            events: None,
            linking: None,
            link_progress: None,
            ask_to_open: None,
            list_devices: false,
            preview_camera: None,
            open_urls: Vec::new(),
            for_desktop: ForDesktop::default(),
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

    /// Linking's progress once linking has started, for the pump.
    pub fn take_linking(&mut self) -> Option<UnboundedReceiver<Progress>> {
        self.link_progress.take()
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

    #[cfg(feature = "plugins")]
    pub fn plugins_page_request(&mut self, request: icebreak_plugins_ui::page::Request) {
        let effects = self.app.plugins_page_request(request);
        self.execute(effects);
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

    pub fn apply(&mut self, event: Event) {
        let effects = self.app.apply(event);
        self.execute(effects);
    }

    pub fn linking(&mut self, step: Progress) {
        let effects = self.app.linking(step);
        self.execute(effects);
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
                        self.app.backend_failed(&command);
                    }
                }
                Effect::LinkDiscord => self.link_discord(None),
                Effect::LinkDiscordToken(token) => self.link_discord(Some(token)),
                Effect::KeepDiscordLoginInFile => {
                    icebreak_discord_text::discord_link::keep_login_in_file();
                }
                Effect::StopDiscordLink => {
                    self.linking = None;
                    self.link_progress = None;
                }
                Effect::OpenPage(page) => self.open_urls.push(page),
                Effect::AskToOpen(url) => self.ask_to_open = Some(url),
                Effect::Notify(alert) => self.for_desktop.alerts.push(alert),
                Effect::Sound(sound) => self.for_desktop.sounds.push((sound, 1.0)),
                Effect::SoundAt(sound, share) => self.for_desktop.sounds.push((sound, share)),
                Effect::CopyPicture(bytes) => self.for_desktop.picture = Some(bytes),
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

    fn link_discord(&mut self, token: Option<String>) {
        let (task, progress) = icebreak_discord_text::discord_link::start(&self.runtime, token);
        self.linking = Some(task);
        self.link_progress = Some(progress);
    }
}
