//! Which networks a plugin works on.
//!
//! A manifest may list network ids (`networks = ["discord", "matrix"]`), the
//! ids `NetworkInfo::id` gives. A plugin that lists none works on every
//! network. The parent applies the list before anything is serialized or
//! woken, like a scope: an event, a hook or a call about a room of another
//! network never reaches the plugin.

use std::{collections::BTreeMap, sync::Arc};

use icebreak_model::network::Network;
use icebreak_plugin_api::PluginId;

/// The network a room or server id belongs to, as its id (`discord`,
/// `matrix`).
pub fn id_of(room: &str) -> &'static str {
    Network::of(room).info().id
}

/// The plugins that list networks, and which. A plugin that lists none is not
/// here: the common case holds nothing, and a check on it is one comparison.
#[derive(Clone, Debug, Default)]
pub struct Limits(Arc<BTreeMap<PluginId, Vec<String>>>);

impl Limits {
    pub fn new(limits: BTreeMap<PluginId, Vec<String>>) -> Self {
        Self(Arc::new(limits))
    }

    /// Whether any plugin lists networks.
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }

    /// Whether `plugin` works on the network `id` names.
    pub fn allows_network(&self, plugin: &PluginId, network: &str) -> bool {
        self.0
            .get(plugin)
            .is_none_or(|listed| listed.iter().any(|listed| listed == network))
    }

    /// Whether `plugin` works on the network a room or server id belongs to.
    pub fn allows(&self, plugin: &PluginId, room: &str) -> bool {
        !self.any() || self.allows_network(plugin, id_of(room))
    }

    /// [`Self::allows`] for the server a member list or a profile names, which
    /// Discord writes bare (`123`) or prefixed. No server at all is a DM or an
    /// unknown place: nothing says it is another network, so it passes.
    pub fn allows_server(&self, plugin: &PluginId, server: Option<&str>) -> bool {
        let Some(server) = server.map(str::trim).filter(|server| !server.is_empty()) else {
            return true;
        };
        if server.bytes().all(|byte| byte.is_ascii_digit()) {
            return !self.any() || self.allows_network(plugin, Network::Discord.info().id);
        }
        self.allows(plugin, server)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: &str) -> PluginId {
        PluginId::parse(id).expect("a valid id")
    }

    #[test]
    fn a_plugin_that_lists_nothing_works_everywhere() {
        let limits = Limits::default();
        assert!(!limits.any());
        assert!(limits.allows(&plugin("a.b"), "discord:1:2"));
        assert!(limits.allows(&plugin("a.b"), "!room:matrix.org"));
    }

    #[test]
    fn a_listed_plugin_works_only_on_its_networks() {
        let limits = Limits::new(BTreeMap::from([(
            plugin("a.b"),
            vec!["discord".to_owned()],
        )]));
        assert!(limits.allows(&plugin("a.b"), "discord:1:2"));
        assert!(!limits.allows(&plugin("a.b"), "!room:matrix.org"));
        assert!(!limits.allows(&plugin("a.b"), "f:account.1:2"));
        assert_eq!(id_of("f:@me:account.2"), "fluxer");
        assert!(limits.allows(&plugin("c.d"), "!room:matrix.org"));
    }
}
