//! The application's side of the plugin system: what the interface asks the
//! (the behaviour is in the plugins area; this file holds the types)

use super::{Action as AppAction, Application, Compose, Effect as AppEffect, prelude::*};
use crate::chat::Command;
use crate::chat::Event;
use crate::network::Network;
use crate::plugins::PluginState;
use crate::plugins::state::{Notice, PreSend};
pub use account::{ActivityShown, RecordingShown};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, HostReturn, ReactionCount};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network as PluginNetwork, RoomView};
use icebreak_plugin_api::hook::{AttachmentPending, Draft, LockedEmoji, LockedSticker};
use icebreak_plugin_api::manifest::{CommandDecl, OptionKind};
use icebreak_plugin_api::message::PluginStatus;
pub use safe::{CrashAnswer, SafeState};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub mod account;
pub mod calls;
pub mod compose;
pub mod events;
pub mod page;
pub mod safe;

/// Something a person or a plugin asks the plugin system to do.
pub enum Action {
    /// The open dialog a plugin's `files.open` opened was closed: the file the
    /// person picked, copied into the plugin's holding folder, nothing when
    /// they cancelled, or why it couldn't be copied.
    Opened {
        plugin: PluginId,
        call: u64,
        opened: Result<Option<OpenedFile>, String>,
    },
    /// What the person pasted into a plugin's sign-in dialog: the token a
    /// service's own server showed, its JSON, or the address it ended on.
    SignInPasted { plugin: PluginId, text: String },
    /// A plugin's sign-in dialog was closed before it finished.
    SignInClosed(PluginId),
    /// A `icebreak://plugin-oauth/<plugin>?…` link came back from a service's
    /// server with the token; its query carries the sign-in's state.
    SignInLink { plugin: String, query: String },
    /// The person pressed Stop on the red bar of a plugin's recording.
    StopRecording,
    /// Takes a kept deleted row off the timeline: the person's "Hide this
    /// deleted message".
    HideRetained(String),
    /// Where the composer's caret is, and what it selects, as byte offsets in
    /// the draft: what `composer.get_draft` with `detail` answers.
    Caret {
        caret: usize,
        selection: Option<(usize, usize)>,
    },
    /// Turns a plugin on, which reads its manifest, grants what it asks for
    /// and starts its instance, or off, which drops it; no restart either way.
    SetEnabled { plugin: PluginId, enabled: bool },
    /// Turns a plugin on or off in one place: a server's id or `dms`, from
    /// its page or a server's menu (`crate::plugins::scopes`).
    SetPlaceOn {
        plugin: PluginId,
        place: String,
        on: bool,
    },
    /// What a plugin does in the servers its scope doesn't name, a server
    /// joined later included: off with `only`. Every server listed now keeps
    /// what it does.
    SetScopeOnly { plugin: PluginId, only: bool },
    /// The person closed the warning about a plugin and Discord's limits.
    DismissRateWarning,
    /// The person answered "Icebreak didn't close properly"
    /// ([`super::AppState::plugin_crash`]).
    Crash(CrashAnswer),
    /// The person clicked Show Message on a message a plugin hid behind a
    /// placeholder: it draws as a message again.
    ShowBlocked { message: String },
    /// Answers a plugin's request to reach a site nobody has allowed: the
    /// dialog's two buttons and its "Don't ask again".
    AnswerConsent {
        plugin: PluginId,
        host: String,
        allow: bool,
        /// Written to `grants.json`, rather than kept for this run.
        remember: bool,
    },
    /// Runs a command a person typed in the composer, as the manifest
    /// declares it.
    ///
    /// The plugin system has no call that runs one yet, so this reaches the
    /// application and stops there: see `Application::plugins_run`.
    Command {
        plugin: PluginId,
        invocation: CommandInvocation,
    },
    /// The person answered a powerful capability's first-use dialog; `folder`
    /// is the one they picked for `fs.folder`.
    AnswerPowerful {
        plugin: PluginId,
        capability: icebreak_plugin_api::capability::Capability,
        allow: bool,
        folder: Option<std::path::PathBuf>,
    },
    /// The switch in Advanced that lets any plugin use a powerful capability.
    SetPowerful(bool),
    /// Stop that plugin sending as an agent: the indicator's own button, which
    /// takes `messages.send.agent` back.
    StopAgent(PluginId),
    /// A web link the person clicked: the plugins that offer to open links on
    /// its host are asked, and while any is, [`AppState::plugin_link`] says so
    /// and the leaving dialog shows what they offer.
    AskLink(String),
    /// The leaving dialog closed, and what was offered for its link goes.
    LinkClosed,
    /// Pictures from the web that plugins' drawings on screen show, by plugin
    /// id and address: each is fetched once, through its plugin's gate.
    WantPictures(Vec<(String, String)>),
    /// The save dialog a plugin's `files.save` opened was closed: the file name
    /// the person saved under, nothing when they cancelled, or why writing it
    /// failed. The folder never travels back to the plugin.
    Saved {
        plugin: PluginId,
        call: u64,
        saved: Result<Option<String>, String>,
    },
}

/// Something the plugin system did, for the interface to show.
pub enum Effect {
    /// A plugin's state changed: installed, enabled, active, faulted or
    /// suspended. The page that lists them redraws its row.
    Status {
        plugin: PluginId,
        status: PluginStatus,
    },
    /// The page's own state moved — a fetch finished, a review opened, an
    /// install wrote something — so it draws itself again. Nothing a plugin did.
    Page,
    /// A plugin asks to reach a site: the dialog to draw, or `None` once it has
    /// its answer. It is the application's own state, so the question outlives
    /// Settings, and it is asked wherever the person is.
    Consent(Option<ConsentAsk>),
    /// A plugin drew something in a slot or under a message, or what it drew
    /// was taken away: the interface shows the slots that moved, and no others.
    Slots,
    /// How the person on the profile card looks changed, so the card is drawn
    /// again from what the application now holds.
    Identity,
    /// What a plugin's overlay shows changed: the window draws the layer
    /// again, and its pictures are read once each.
    Overlay,
    /// A plugin's recording began or ended: the red bar shows or goes.
    Recording,
    /// A plugin coloured a code block, or stopped colouring it: a row that shows
    /// the block lays its text out again, and draws the block in the tones the
    /// application keeps for it.
    CodeBlocks,
    /// The enabled plugins changed — one was turned on or off, installed,
    /// updated or removed — so the interface builds its plugins' colours,
    /// parts and names again from [`Application::plugin_interfaces`].
    Interface,
    /// A plugin asks the person to save a file: the window opens the system's
    /// save dialog, titled with the plugin's name, writes the bytes where the
    /// person chose, and answers with [`Action::Saved`].
    SaveFile(SaveAsk),
    /// A plugin asks the person to pick a file: the window opens the system's
    /// open dialog, titled with the plugin's name and the largest size, copies
    /// the file into [`OpenAsk::hold`], and answers with [`Action::Opened`].
    OpenFile(OpenAsk),
    /// A plugin changed the person's volumes or noise suppression
    /// (`voice.set`): the window keeps and plays them as its Voice & video
    /// page does.
    VoiceSettings(VoiceChange),
    /// A plugin opens Settings on a section, by the names `ui.open_page`
    /// takes (`account`, `voice`, ... `about`): the window opens it as its
    /// own button does.
    OpenSettings(String),
}

/// What `voice.set` changed that the window keeps: each named one, the rest
/// as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceChange {
    pub input_volume: Option<u8>,
    pub output_volume: Option<u8>,
    pub suppressor: Option<crate::noise::Suppressor>,
}

/// The warning that a plugin came close to Discord's rate limits, reached
/// them or went over, as the window's corner shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateShown {
    pub plugin: PluginId,
    pub name: String,
    /// The whole sentence, with the route by name.
    pub words: String,
    pub level: crate::plugins::rates::Level,
    /// When it came, in milliseconds since the Unix epoch.
    pub at: u64,
}

/// A plugin's sign-in through a service's own server, waiting for the token to
/// come back by a link or be pasted into its dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInAsk {
    pub plugin: PluginId,
    /// The manifest's name, which the dialog shows.
    pub name: String,
    pub provider: String,
}

/// A powerful capability's first use, waiting for the person's answer in a red
/// dialog of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerfulAsk {
    pub plugin: PluginId,
    /// The manifest's name, which the dialog shows.
    pub name: String,
    pub capability: icebreak_plugin_api::capability::Capability,
    /// What it would be able to do, in plain words.
    pub sentence: String,
}

/// The open conversation's composer caret as the window last said it: the
/// room, the caret and the selection, as byte offsets in the draft.
pub type Caret = (String, usize, Option<(usize, usize)>);

/// The timeline and the member list as Icebreak made them, and as plugins'
/// identities dressed them, with the count of identity changes they were
/// dressed at: a sync that changed none of the three dresses nothing.
#[derive(Default)]
pub struct Dressed {
    pub changes: u64,
    pub messages_made: Arc<Vec<Arc<crate::chat::ChatMessage>>>,
    pub messages_shown: Arc<Vec<Arc<crate::chat::ChatMessage>>>,
    pub members_made: Option<Arc<Vec<crate::chat::ChatMember>>>,
    pub members_shown: Option<Arc<Vec<crate::chat::ChatMember>>>,
}

/// A plugin sending as an agent, for the indicator the window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentShown {
    pub plugin: PluginId,
    pub name: String,
    /// When it last sent, in milliseconds since the Unix epoch.
    pub at: u64,
}

impl AgentShown {
    /// How long the indicator stays after the last send.
    pub const SHOWN_MS: u64 = 2 * 60 * 1000;

    /// Whether it sent recently enough to show.
    pub fn recent(&self, now: u64) -> bool {
        now.saturating_sub(self.at) < Self::SHOWN_MS
    }
}

/// A link on its way to the leaving dialog, the plugins asked about it, and
/// what they offered: each a button beside Visit site, named as theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkAsk {
    pub url: String,
    /// The questions still out, by the ids the bridge answered.
    pub ids: Vec<u64>,
    pub offers: Vec<LinkOfferShown>,
}

/// One app a plugin offers to open a link in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkOfferShown {
    pub plugin: PluginId,
    /// The manifest's name, which the dialog shows under the button.
    pub name: String,
    pub label: String,
    pub uri: String,
}

impl LinkAsk {
    /// The most offers the dialog shows, so no crowd of plugins pushes its
    /// own buttons away.
    pub const MOST_OFFERS: usize = 3;
}

/// The quick switcher's places in one plugin's order, for one search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitcherRanking {
    pub plugin: PluginId,
    /// The manifest's name, which the switcher's foot shows.
    pub name: String,
    pub query: String,
    /// The places it kept, by id, in its order.
    pub order: Vec<String>,
}

/// The words a plugin adds after the window's title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleShown {
    pub plugin: PluginId,
    pub name: String,
    pub suffix: String,
}

/// A plugin's sound playing, for the small line that says whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayingShown {
    pub plugin: PluginId,
    pub name: String,
    /// When it started, in milliseconds since the Unix epoch.
    pub at: u64,
}

impl PlayingShown {
    /// A plugin's sound lasts at most ten seconds; the line stays as long.
    pub const SHOWN_MS: u64 = 10 * 1000;

    pub fn recent(&self, now: u64) -> bool {
        now.saturating_sub(self.at) < Self::SHOWN_MS
    }
}

/// A file a plugin hands the person, waiting for the save dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveAsk {
    /// The plugin that asked, for the answer to go back to.
    pub plugin: PluginId,
    /// The guest's own number for the call, which the answer goes back under.
    pub call: u64,
    /// The name the dialog's title shows, which is the manifest's and not the
    /// id: the person sees whose file they are saving.
    pub plugin_name: String,
    /// The file name the dialog suggests, already checked to be no path.
    pub name: String,
    pub bytes: Arc<[u8]>,
}

/// A file a plugin asks the person to pick, waiting for the open dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenAsk {
    pub plugin: PluginId,
    pub call: u64,
    /// The manifest's name, which the dialog's title shows.
    pub plugin_name: String,
    /// What the plugin says the file is for, checked to be one short line.
    pub title: Option<String>,
    pub extensions: Vec<String>,
    /// Where the copy goes, in the plugin's holding folder.
    pub hold: std::path::PathBuf,
    /// The largest file it may be, which the title says.
    pub max_bytes: u64,
}

impl OpenAsk {
    /// The dialog's title: whose file, what for, and how large it may be.
    pub fn dialog_title(&self) -> String {
        let size = size_text(self.max_bytes);
        match &self.title {
            Some(title) => format!("{}: {title} (up to {size})", self.plugin_name),
            None => format!("Choose a file for {} (up to {size})", self.plugin_name),
        }
    }
}

/// The file the person picked for a plugin, as copied for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenedFile {
    /// Its name, never its folder.
    pub name: String,
    pub bytes: u64,
    /// Its media type, from its first bytes or its name.
    pub kind: String,
    /// The copy, in the plugin's holding folder.
    pub path: std::path::PathBuf,
}

/// A size in plain words: `64 MB`, `512 KB`, `900 bytes`.
pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => {
            let mb = bytes as f64 / 1_048_576.0;
            if mb.fract() == 0.0 || mb >= 10.0 {
                format!("{} MB", mb.round() as u64)
            } else {
                format!("{mb:.1} MB")
            }
        }
    }
}

/// A plugin waiting for the person to say whether it may reach a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentAsk {
    /// The plugin that asked, for the answer to go back to.
    pub plugin: PluginId,
    /// The name the dialog shows, which is the manifest's and not the id.
    pub name: String,
    /// The host, as the request named it and the grant would be written.
    pub host: String,
}

/// What the plugin system tells the application, arriving as
/// [`crate::chat::Event::Plugin`] by the same path as every other event.
#[allow(
    clippy::large_enum_variant,
    reason = "nearly every one is a notice, so boxing it would only add an allocation each"
)]
pub enum News {
    /// From the bridge: a hook's answer, or a plugin's state.
    Notice(Notice),
    /// From a tap: something the plugins subscribed to saw.
    Observed(EventEnvelope),
}
