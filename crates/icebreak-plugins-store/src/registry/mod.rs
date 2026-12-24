//! What is enabled, and what each plugin wants to be told about.
//!
//! The registry is the parent's memory of the plugin system: one entry per
//! installed plugin, holding its manifest, whether the person turned it on, the
//! events and hooks it asked for, its status and its log lines. It is built once
//! from the lock file and the manifests, and changed only when the person turns
//! something on or off.
//!
//! Two things it exists for are on hot paths, so they are compiled here once
//! rather than worked out per event: each plugin's subscriptions become a bitmask
//! of event kinds, and the union of those masks says whether an event has any
//! subscriber at all. An event nobody wants is one load of that number. The other
//! is [`Registry::chain`]: the plugins a hook runs through, in dependency order,
//! worked out when the enabled set changes rather than while a message waits to
//! be sent.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use icebreak_plugin_api::capability::{Capability, Permissions};

use icebreak_plugin_api::event::{EventEnvelope, EventKind, SubscriptionFilter};

use icebreak_plugin_api::graph::{self, GraphNode};

use icebreak_plugin_api::hook::HookKind;

use icebreak_plugin_api::manifest::Activation;

use icebreak_plugin_api::message::{LogRecord, PluginStatus};

use icebreak_plugin_api::{PluginId, PluginManifest, limits};

use crate::store::{Module, Store};

mod load;

/// How many log lines a plugin's ring keeps.
///
/// A plugin that logs in a loop must not grow the parent's memory: the page
/// shows the recent past, and the old lines are gone.
pub const LOG_RING: usize = 200;

/// The events and filters one plugin asked for, compiled.
#[derive(Clone, Debug, Default)]
pub struct Subscriptions {
    /// One bit per [`EventKind`], in the order [`EventKind::ALL`] lists them.
    mask: u64,
    /// What narrows the bitmask: a room, or leaving the account's own messages
    /// out. A manifest can't express either yet, so this is the default until a
    /// plugin subscribes at runtime.
    filter: SubscriptionFilter,
}

impl Subscriptions {
    /// The subscriptions a manifest declares, from its `event:` triggers.
    pub fn of(manifest: &PluginManifest) -> Subscriptions {
        let mut subscriptions = Subscriptions::default();
        if let Some(activation) = &manifest.activation {
            for name in activation.events() {
                if let Some(kind) = EventKind::ALL
                    .into_iter()
                    .find(|kind| kind.as_str() == name)
                {
                    subscriptions.mask |= Subscriptions::bit(kind);
                }
            }
        }
        subscriptions
    }

    /// The bit that stands for one event kind.
    ///
    /// A kind's discriminant is its place in [`EventKind::ALL`], because the enum
    /// is declared in wire order; a bitmask of twelve kinds fits one word, which
    /// is why the summary of every plugin's subscriptions is one atomic load.
    pub fn bit(kind: EventKind) -> u64 {
        1 << (kind as u64)
    }

    /// The kinds this plugin asked for, as one number.
    pub fn mask(&self) -> u64 {
        self.mask
    }

    /// Whether the plugin asked for this kind of event.
    pub fn wants(&self, kind: EventKind) -> bool {
        self.mask & Subscriptions::bit(kind) != 0
    }

    /// Whether an event of a wanted kind also passes the filters.
    pub fn allows(&self, event: &EventEnvelope) -> bool {
        self.filter.allows(event)
    }
}

/// One installed plugin, as the parent knows it without running anything.
pub struct Entry {
    pub manifest: PluginManifest,
    /// Whether the person has it on. Its [`PluginStatus`] says what it is doing
    /// about that, which is not the same thing: an enabled plugin whose module
    /// failed to verify is not running.
    pub enabled: bool,
    pub status: PluginStatus,
    pub subscriptions: Subscriptions,
    /// Its verified module, or nothing when it has no `.js` or the file didn't
    /// check out. An entry without one contributes no events and no hooks: there
    /// is nothing to hand them to.
    pub module: Option<Module>,
    /// The topics it subscribed to from its own code, by name. Empty for a
    /// plugin that only listens to events, which is most of them.
    pub topics: BTreeSet<String>,
    /// The recent lines it logged, oldest first.
    pub log: VecDeque<LogRecord>,
}

impl Entry {
    /// Whether this plugin can be woken at all.
    pub fn runs(&self) -> bool {
        self.enabled && self.module.is_some()
    }

    fn decorates(&self) -> bool {
        self.manifest
            .activation
            .as_ref()
            .is_some_and(Activation::decorates)
    }

    fn identifies(&self) -> bool {
        self.manifest.permissions.allows(Capability::PeopleRead)
            && self
                .manifest
                .activation
                .as_ref()
                .is_some_and(Activation::identities)
    }

    fn colours_code(&self) -> bool {
        self.manifest.permissions.allows(Capability::MessagesRead)
            && self
                .manifest
                .activation
                .as_ref()
                .is_some_and(Activation::colours_code)
    }

    fn decorates_members(&self) -> bool {
        self.manifest
            .activation
            .as_ref()
            .is_some_and(Activation::decorates_members)
    }
}

/// What the hot paths read about the whole registry, as one plain value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Whether any plugin is enabled.
    pub enabled: bool,
    /// The union of the enabled plugins' subscriptions.
    pub wanted: u64,
    /// Whether an enabled plugin changes or stops outgoing messages, which is
    /// the only reason the send path has to wait for anything.
    pub intercepts: bool,
    /// Whether an enabled plugin intercepts message edits.
    pub intercepts_edits: bool,
    /// Whether an enabled plugin intercepts typing indicators.
    pub intercepts_typing: bool,
    /// Whether an enabled plugin intercepts attachment uploads.
    pub intercepts_uploads: bool,
    /// Whether an enabled plugin ranks the quick switcher.
    pub ranks_switcher: bool,
    /// Whether an enabled plugin draws under messages, which is the only
    /// reason a row asks anyone anything when it comes on screen.
    pub decorates: bool,
    /// Whether an enabled plugin says how people look, which is the only reason
    /// a profile asks anyone anything at all.
    pub identifies: bool,
    /// Whether an enabled plugin colours code blocks, which is the only reason a
    /// row reads its markdown for fences.
    pub colours_code: bool,
    /// Whether an enabled plugin keeps deleted messages visible, which is the
    /// only reason the timeline merges what a backend dropped.
    pub retains: bool,
    /// Whether an enabled plugin badges people in the member list, which is the
    /// only reason a member row asks anyone anything.
    pub decorates_members: bool,
    /// How many enabled plugins with a module badge people in the member list.
    pub member_decorator_count: usize,
}

/// One installed plugin, copied out of the registry for the settings page
/// that lists them: the registry itself is read behind a lock, so the page
/// can't hold a borrow of it.
#[derive(Clone, Debug)]
pub struct Listed {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub status: PluginStatus,
    /// Its recent log lines, oldest first.
    pub log: Vec<LogRecord>,
    /// Where it runs: everywhere, unless the person chose otherwise.
    pub scope: crate::scopes::Scope,
}

/// Every installed plugin, and the order they run in.
#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<PluginId, Entry>,
    /// The enabled plugins, dependencies first and then by id: the order a hook
    /// chain runs in and the order events are delivered in.
    order: Vec<PluginId>,
    summary: Summary,
    network_limits: crate::networks::Limits,
    /// Where each plugin runs (`scopes.rs`), read from `scopes.json` with the
    /// lock file.
    scopes: crate::scopes::Scopes,
}

#[cfg(test)]
mod tests;
