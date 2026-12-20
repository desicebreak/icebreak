//! What the application holds while the plugin system is on, and nothing else.
//!
//! `AppState` carries one `Option<Box<PluginState>>`. With no plugin enabled it
//! is `None` and the taps in the send path, the event path and the menus cost
//! one `Option` check; the helper process doesn't exist and no thread or timer
//! runs on its behalf.
//!
//! The methods below are the whole interface between the application's actions
//! and the plugin bridge. Anything else the bridge needs — spawning the helper,
//! answering a guest's host call, evicting an idle instance — happens behind
//! them, in `bridge`, `spawn`, `registry` and `store`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, HostReturn, SettingsNews, WidgetInput};
use icebreak_plugin_api::event::{EventEnvelope, EventKind};
use icebreak_plugin_api::hook::{AttachmentPending, Draft};
use icebreak_plugin_api::manifest::CommandDecl;
use icebreak_plugin_api::message::PluginStatus;
use serde_json::Value;

use icebreak_plugins::bridge;
pub use icebreak_plugins::bridge::messages::{AppCall, MadeFile, Notice, PreSend};
use icebreak_plugins_ui::settings;

/// Everything the application knows about plugins.
pub struct PluginState {
    /// The bridge's half: the registry, the helper and its mailboxes.
    bridge: bridge::Bridge,
    /// Where the files a plugin made wait for the upload that sends them:
    /// `<data>/plugins-attach`.
    attach_dir: std::path::PathBuf,
    /// The deleted rows `messages.retain` kept, per conversation, written down
    /// so they come back after a restart.
    pub retained: crate::plugins::retention::Kept,
    /// The application's state as the wire carries it, which the bridge answers
    /// a guest's reads from. Held here rather than asked of the bridge, because
    /// publishing is the application's side of it.
    world: Arc<crate::plugins::world::World>,
    /// What the person has allowed, which the gate asks and a page answers.
    grants: Arc<icebreak_plugins_store::grants::Grants>,
    /// The plugins' settings, written on a thread of its own so the interface
    /// never waits on the disk. A change is also handed to the instance that
    /// asked to hear of one, which is how a setting takes effect with no
    /// restart.
    settings: settings::Store,
    /// What a plugin's form refused, by plugin and by field, until that field
    /// changes. A refused value is never stored, so the page's own copy of the
    /// form — read back from the store — would otherwise forget why it refused.
    refused: BTreeMap<PluginId, BTreeMap<String, settings::Refused>>,
    /// What plugins said about how people look, kept once per (person, server)
    /// so the twentieth message from one author costs nothing.
    identities: crate::plugins::identity::Identities,
    /// What plugins made of the code blocks on screen, kept by each block's own
    /// content hash so the same snippet twice is one answer.
    code_blocks: icebreak_plugins_store::code_block::CodeBlocks,
    /// The presences the open room\'s members were last said to have, so a
    /// member list that arrives again reports only who moved.
    presences: crate::plugins::presence::Presences,
    /// Who the open room's member list held, for `member_join` and
    /// `member_leave`.
    roster: crate::plugins::presence::Roster,
    /// Pictures from the web plugins' drawings show, by plugin and address.
    pub web_pictures: WebPictures,
    /// Notifications held while the plugins that gate them answer: the
    /// chain's id, the notification, and whether Do Not Disturb held it.
    pub held_alerts: Vec<(u64, icebreak_protocol::chat::Alert, bool)>,
    /// Plugins' own notifications (`notify.send`) held while the plugins
    /// that gate toasts answer: the chain's id and the notification.
    pub held_toasts: Vec<(u64, icebreak_protocol::chat::Alert)>,
    /// Activities held while `activity_pre_publish` answers: the chain's id,
    /// the session's, and the activities as they were.
    pub held_presence: Vec<(u64, u64, serde_json::Value)>,
    /// The person's leave of the call, held while `voice_pre_leave` answers:
    /// the chain's id.
    pub held_leave: Option<u64>,
    /// This run's safe-mode record (`crate::plugins::safe_mode`): which
    /// plugins are on and what changed, for the next start to read if this
    /// one doesn't close properly. None until the application begins it.
    session: Option<icebreak_plugins_store::safe_mode::Session>,
}

/// What a picture from the web is while a drawing shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebPictureState {
    /// Asked for; the cell shows its placeholder.
    Loading,
    Ready(Arc<icebreak_plugins_ui::web_picture::WebPicture>),
    /// It couldn't be fetched or read; the cell shows its words.
    Failed,
}

/// The pictures from the web, least recently arrived going first past
/// [`WebPictures::KEPT`], so a plugin that cycles through addresses can't
/// fill Icebreak's memory.
#[derive(Default)]
pub struct WebPictures {
    kept: BTreeMap<(String, String), WebPictureState>,
    order: std::collections::VecDeque<(String, String)>,
    /// When each failed picture failed, and how many times it has: a failure
    /// (the network not up yet, a slow lookup) is asked again after a wait,
    /// not shown as a placeholder for the whole run.
    failures: BTreeMap<(String, String), (std::time::Instant, u32)>,
    /// Counts arrivals, so the window knows to read them again.
    pub changes: u64,
}

impl WebPictures {
    /// How many are kept: each is at most 512 px a side, a megabyte.
    pub const KEPT: usize = 48;

    /// How long a failed picture waits before it is asked for again, doubled
    /// by each failure, and how many times it is asked again at most.
    pub const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(10);
    pub const RETRIES: u32 = 4;

    pub fn get(&self, plugin: &str, url: &str) -> Option<&WebPictureState> {
        self.kept.get(&(plugin.to_owned(), url.to_owned()))
    }

    /// Notes one asked for; false when it already was.
    pub fn ask(&mut self, plugin: &str, url: &str) -> bool {
        let key = (plugin.to_owned(), url.to_owned());
        if self.kept.contains_key(&key) {
            return false;
        }
        self.keep(key, WebPictureState::Loading);
        true
    }

    /// Whether a failed picture is due to be asked for again at `now`.
    pub fn retry_due(&self, plugin: &str, url: &str, now: std::time::Instant) -> bool {
        let key = (plugin.to_owned(), url.to_owned());
        matches!(self.kept.get(&key), Some(WebPictureState::Failed))
            && self.failures.get(&key).is_some_and(|(at, failed)| {
                *failed <= Self::RETRIES
                    && now.saturating_duration_since(*at) >= Self::RETRY_AFTER * (1 << (failed - 1))
            })
    }

    /// Asks for a failed picture again: it is loading once more. False when
    /// it isn't failed.
    pub fn retry(&mut self, plugin: &str, url: &str) -> bool {
        let key = (plugin.to_owned(), url.to_owned());
        if !matches!(self.kept.get(&key), Some(WebPictureState::Failed)) {
            return false;
        }
        self.kept.insert(key, WebPictureState::Loading);
        true
    }

    /// One arrived, or failed.
    pub fn arrived(&mut self, plugin: &str, url: &str, state: WebPictureState) {
        let key = (plugin.to_owned(), url.to_owned());
        if !self.kept.contains_key(&key) {
            return;
        }
        if state == WebPictureState::Failed {
            let failed = self.failures.get(&key).map_or(0, |(_, failed)| *failed);
            self.failures
                .insert(key.clone(), (std::time::Instant::now(), failed + 1));
        } else {
            self.failures.remove(&key);
        }
        self.kept.insert(key, state);
        self.changes = self.changes.wrapping_add(1);
    }

    /// Forgets one plugin's, as it stops drawing.
    pub fn forget(&mut self, plugin: &str) {
        self.kept.retain(|(owner, _), _| owner != plugin);
        self.order.retain(|(owner, _)| owner != plugin);
        self.failures.retain(|(owner, _), _| owner != plugin);
        self.changes = self.changes.wrapping_add(1);
    }

    fn keep(&mut self, key: (String, String), state: WebPictureState) {
        while self.order.len() >= Self::KEPT {
            if let Some(old) = self.order.pop_front() {
                self.kept.remove(&old);
                self.failures.remove(&old);
            }
        }
        self.order.push_back(key.clone());
        self.kept.insert(key, state);
    }
}

impl PluginState {
    /// Reads the store, the lock file and the enabled manifests, and starts
    /// nothing: the helper runs from the first activation onward.
    ///
    /// `wake` is called with every [`Notice`]; the application turns it into an
    /// event, so a hook's answer arrives without a poll.
    pub fn open(
        data_dir: &Path,
        version: &str,
        wake: Arc<dyn Fn(Notice) + Send + Sync>,
    ) -> anyhow::Result<Self> {
        let world = Arc::new(crate::plugins::world::World::new(version));
        // The bridge reads the same value through its own trait, so a guest's
        // answers come from what this side published.
        let as_wire: Arc<dyn icebreak_plugins::bridge::world::World> = world.clone();
        let mut bridge = bridge::Bridge::open(
            data_dir,
            wake,
            bridge::Host {
                tasks: Arc::new(crate::plugins::tasks::Tasks::default()),
                // The helper's own words are the application's log.
                stderr: || icebreak_plugins_spawn::Stderr::from_log(crate::plugins::log_file()),
            },
            as_wire,
        )?;
        // The gate is this side's to build. It holds the grants and opens the
        // socket, because the helper has neither a person to ask nor a client
        // to open one with; until it is installed here, every `http.fetch`
        // answers `unsupported` and no plugin can reach the network at all.
        let grants = Arc::new(icebreak_plugins_store::grants::Grants::load(
            data_dir.join("grants.toml"),
        )?);
        let gate = Arc::new(
            icebreak_plugins_store::network::NetworkGate::new(
                Arc::clone(&grants),
                Arc::new(icebreak_plugins_store::transport::PinnedTransport),
                data_dir.join("plugins-http"),
            )
            .with_resolver(Arc::new(icebreak_plugins_store::network::SystemResolver)),
        );
        bridge.install_network(gate);
        // `media.get` reads the picture store and nothing else, so a build with
        // no Discord client has no store and answers `unsupported`.
        #[cfg(feature = "discord")]
        bridge.install_pictures(Arc::new(crate::plugins::world::Disk));
        Ok(PluginState {
            bridge,
            attach_dir: data_dir.join("plugins-attach"),
            retained: crate::plugins::retention::Kept::new(data_dir.join("plugins-retained.db")),
            world,
            grants,
            settings: settings::Store::new(data_dir.join("plugins")),
            refused: BTreeMap::new(),
            identities: crate::plugins::identity::Identities::default(),
            code_blocks: icebreak_plugins_store::code_block::CodeBlocks::default(),
            presences: crate::plugins::presence::Presences::default(),
            roster: crate::plugins::presence::Roster::default(),
            web_pictures: WebPictures::default(),
            held_alerts: Vec::new(),
            held_toasts: Vec::new(),
            held_leave: None,
            held_presence: Vec::new(),
            session: None,
        })
    }
}

mod access;
mod editing;
mod events;
mod hooks;
mod lifecycle;

#[cfg(test)]
mod web_picture_tests {
    use super::*;
    use std::time::{Duration, Instant};

    const PLUGIN: &str = "io.example.player";
    const COVER: &str = "https://i.scdn.co/image/ab67616d0000b273abc";

    /// A cover that failed to come (the network not up yet at launch, a slow
    /// lookup) is asked for again after a wait instead of staying a
    /// placeholder for the whole run, a few times and then no more.
    #[test]
    fn a_failed_picture_is_asked_for_again_after_a_wait() {
        let mut pictures = WebPictures::default();
        assert!(pictures.ask(PLUGIN, COVER));
        assert!(!pictures.ask(PLUGIN, COVER), "asked once while it loads");
        pictures.arrived(PLUGIN, COVER, WebPictureState::Failed);
        let failed = Instant::now();
        assert!(!pictures.retry_due(PLUGIN, COVER, failed), "not at once");
        assert!(
            !pictures.retry(PLUGIN, "https://i.scdn.co/other"),
            "only a failed one"
        );

        let mut attempts = 1;
        let mut failed = failed;
        loop {
            // Each failure doubles the wait.
            let wait = WebPictures::RETRY_AFTER * (1 << (attempts - 1));
            assert!(!pictures.retry_due(PLUGIN, COVER, failed + wait - Duration::from_secs(1)));
            if !pictures.retry_due(PLUGIN, COVER, failed + wait + Duration::from_secs(1)) {
                break;
            }
            assert!(pictures.retry(PLUGIN, COVER));
            assert_eq!(pictures.get(PLUGIN, COVER), Some(&WebPictureState::Loading));
            pictures.arrived(PLUGIN, COVER, WebPictureState::Failed);
            failed = Instant::now();
            attempts += 1;
        }
        assert_eq!(
            attempts,
            1 + WebPictures::RETRIES,
            "the first ask and its retries"
        );
        assert!(!pictures.retry_due(PLUGIN, COVER, failed + Duration::from_secs(3600)));
    }

    /// One that comes after a failure is the picture, with no more retries.
    #[test]
    fn a_picture_that_comes_after_a_failure_stays() {
        let mut pictures = WebPictures::default();
        pictures.ask(PLUGIN, COVER);
        pictures.arrived(PLUGIN, COVER, WebPictureState::Failed);
        assert!(pictures.retry(PLUGIN, COVER));
        let picture = std::sync::Arc::new(icebreak_plugins_ui::web_picture::WebPicture {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        });
        pictures.arrived(PLUGIN, COVER, WebPictureState::Ready(picture));
        assert!(matches!(
            pictures.get(PLUGIN, COVER),
            Some(WebPictureState::Ready(_))
        ));
        assert!(!pictures.retry_due(PLUGIN, COVER, Instant::now() + Duration::from_secs(3600)));
        pictures.forget(PLUGIN);
        assert!(pictures.get(PLUGIN, COVER).is_none());
    }
}
