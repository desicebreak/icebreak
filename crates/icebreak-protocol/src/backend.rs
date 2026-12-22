//! What a network is to the rest of Icebreak: a [`Network`] the program
//! registers at start-up, the sessions it starts on the backend's runtime,
//! and the calls those sessions let the voice thread join (`calls`).
//!
//! Each session is a task of its own, which keeps its wakes and its
//! `select!` private: the backend's router hands it the commands for its
//! network, and it sends its events straight to the window. See
//! docs/architecture.md, "Networks".

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use tokio::sync::mpsc::UnboundedSender;

use icebreak_model::network::NetworkInfo;

#[cfg(feature = "plugins")]
use crate::chat::PickedPicture;

use crate::{
    chat::{Command, Event},
    runtime::{BackgroundRuntime, BackgroundTask},
};

mod calls;
mod link;
mod settings;
mod sign_in;

pub use calls::{CallContext, CallOffer, CallProvider, CallRegistry, LocalBoxFuture, VoiceHandle};
pub use link::{LinkTarget, Linked};
pub use settings::{SettingKind, SettingSpec, SettingValue};
pub use sign_in::{
    CODE, FACTOR, Factor, FieldKind, IN_FILE, QR, SignInAnswers, SignInChallenge, SignInField,
    SignInFlow, SignInLink, SignInProgress, SignInStep,
};

/// One per network a build carries, registered as the program starts and
/// kept for its life.
pub trait Network: Send + Sync + 'static {
    /// The network's static facts: its id, name, prefix and capabilities.
    fn info(&self) -> &'static NetworkInfo;
    /// The accounts saved on this device, from files alone: whether
    /// Icebreak can start without the sign-in screen, and which is active.
    fn saved(&self, root: &Path) -> Vec<SavedAccount>;
    /// How to add an account, as data the window draws.
    fn sign_in(&self) -> &'static SignInFlow;
    /// What the person can set for this network, as data the window draws
    /// under Settings → Networks.
    fn settings(&self) -> &'static [SettingSpec] {
        &[]
    }
    /// Applies a setting's value, as Icebreak starts and as the person
    /// changes it; the reason, in English, when it can't be used.
    fn apply(&self, key: &str, value: &SettingValue) -> Result<(), String> {
        let _ = (key, value);
        Ok(())
    }
    /// The URL schemes the desktop hands to Icebreak for this network's
    /// links, without the colon.
    fn schemes(&self) -> &'static [&'static str] {
        &[]
    }
    /// What one of this network's links names, when Icebreak can open it
    /// itself; none for any other, which the browser opens.
    fn link(&self, link: &str) -> Option<Linked> {
        let _ = link;
        None
    }
    /// Starts a session for the saved account or the one signing in, on
    /// `context.runtime`. It runs until its commands end or it signs out.
    fn start(&self, context: SessionContext, which: Which) -> anyhow::Result<Session>;
    /// Readies what the network keeps in `root`, before any session starts.
    fn prepare(&self, root: &Path) {
        let _ = root;
    }
    /// Checks the network's native libraries link and work, with no
    /// session, request or device; panics if they don't.
    fn check_build(&self) {}
    /// Where the network keeps a sign-in on this device, as Settings says:
    /// English, translated where it shows.
    fn login_storage(&self) -> &'static str {
        ""
    }
    /// Whether the network keeps the picture at `url` on disk, so it needn't
    /// be fetched ahead.
    fn picture_is_kept(&self, url: &str) -> bool {
        let _ = url;
        false
    }
    /// The invite code in what someone typed or pasted into Join a Server,
    /// if it is one of this network's.
    fn invite_code<'a>(&self, typed: &'a str) -> Option<&'a str> {
        let _ = typed;
        None
    }
    /// Whether an invite lookup's `error` says the invite is to a friend or
    /// a group, rather than a server.
    fn not_a_server(&self, error: &str) -> bool {
        let _ = error;
        false
    }
    /// Whether `url` is a page on the network's own web hosts, such as where
    /// it sends someone after authorizing an app.
    fn on_own_site(&self, url: &str) -> bool {
        let _ = url;
        false
    }
    /// Says whether a plugin watches the network's messages, and which
    /// kinds, as the plugin bridge's one-bit-per-kind mask.
    #[cfg(feature = "plugins")]
    fn watch_messages(&self, watching: bool, kinds: u64) {
        let _ = (watching, kinds);
    }
    /// What reads a picture as an emoji the network takes, if it takes any.
    #[cfg(feature = "plugins")]
    fn emoji_reader(&self) -> Option<ReadPicture> {
        None
    }
    /// What reads a picture as a sticker the network takes, if it takes any.
    #[cfg(feature = "plugins")]
    fn sticker_reader(&self) -> Option<ReadPicture> {
        None
    }
}

/// Reads the file at a path as a picture to upload; why it can't be, if it
/// can't.
#[cfg(feature = "plugins")]
pub type ReadPicture = fn(&Path) -> Result<PickedPicture, String>;

/// An account saved on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedAccount {
    pub id: String,
    /// Its name as last seen, if the network keeps one.
    pub name: String,
    /// The one a session starts with.
    pub active: bool,
}

/// Which account a session starts with.
#[derive(Clone)]
pub enum Which {
    /// The one saved as active on this device.
    Saved,
    /// One the person signs in to now.
    SignIn(SignInAnswers),
}

/// What a session is started with.
pub struct SessionContext {
    /// The folder Icebreak keeps its data in.
    pub root: PathBuf,
    /// Where the session's events go: the window's, shared by every
    /// session.
    pub events: UnboundedSender<Event>,
    /// The voice thread, for a session to leave its calls and follow them.
    pub voice: VoiceHandle,
    /// Where a session offers the calls its account can join.
    pub calls: CallRegistry,
    pub runtime: Arc<BackgroundRuntime>,
    /// Whether the window signs in with this account: then a session that
    /// can't run one says why and ends, and once it ends, signing out or
    /// failing, the backend ends with it. Another network's session runs
    /// beside it, and idles without an account of its own.
    pub signs_in_window: bool,
}

/// A running session: its own, ordered queue of commands, and the task
/// that carries them out, which dropping the session cancels.
pub struct Session {
    pub commands: UnboundedSender<Command>,
    pub task: BackgroundTask<()>,
}
