//! State the window keeps between frames for `plugins`, `plugins/look`.

use icebreak_core::plugins::page::View as PluginPageView;
use rune::TextEdit;
use std::collections::BTreeMap;
use std::collections::HashSet;

/// Window-local state for the plugin UI.
#[derive(Default)]
pub struct PluginsUi {
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "a build without plugins changes nothing")
    )]
    pub look: Look,
    #[cfg(feature = "plugins")]
    pub crash_later: bool,
    #[cfg(feature = "plugins")]
    pub consent_remember: bool,
    #[cfg(feature = "plugins")]
    pub sign_in_input: TextEdit,
    #[cfg(feature = "plugins")]
    pub sign_in_plugin: Option<String>,
    #[cfg(feature = "plugins")]
    pub confirm_open: Option<(String, String)>,
    #[cfg(feature = "plugins")]
    pub dismissed_toasts: HashSet<String>,
    #[cfg(feature = "plugins")]
    pub toasts_expanded: bool,
    #[cfg(feature = "plugins")]
    pub strip: crate::ui::plugins_parts::Strip,
    #[cfg(feature = "plugins")]
    pub column: crate::ui::plugins_parts::Column,
    #[cfg(feature = "plugins")]
    pub folds: crate::ui::plugins_parts::Folds,
    #[cfg(feature = "plugins")]
    pub rows: crate::ui::plugins_parts::Rows,
    #[cfg(feature = "plugins")]
    pub tabs: BTreeMap<String, usize>,
    #[cfg(feature = "plugins")]
    pub collapsed: BTreeMap<String, bool>,
    #[cfg(feature = "plugins")]
    pub page: Option<PluginPageView>,
    #[cfg(feature = "plugins")]
    pub selected: Option<String>,
    #[cfg(feature = "plugins")]
    pub search: TextEdit,
    #[cfg(feature = "plugins")]
    pub inputs: BTreeMap<String, TextEdit>,
    #[cfg(feature = "plugins")]
    pub empty_input: TextEdit,
    #[cfg(feature = "plugins")]
    pub delete_confirm: Option<String>,
}

/// What the plugins changed of the interface; nothing in a build without them.
#[derive(Default)]
pub struct Look {
    #[cfg(feature = "plugins")]
    pub overrides: Option<std::sync::Arc<icebreak_core::plugins::ui::UiOverrides>>,
    /// The development folders' stand-in slots, shown once.
    #[cfg(feature = "plugins")]
    pub previewed: bool,
    /// The person's own look while the plugins' colours are over it.
    #[cfg(feature = "plugins")]
    pub worn: Option<Worn>,
    /// How many times the plugins' asks were taken, to tell a look made from
    /// the last ones.
    #[cfg(feature = "plugins")]
    pub version: u64,
    /// The person's own look as the core last heard it.
    #[cfg(feature = "plugins")]
    pub told: Option<crate::look::Look>,
}

/// The look as the person chose it, and as it was shown with the plugins'
/// colours over it.
#[derive(Clone)]
pub struct Worn {
    pub stock: crate::look::Look,
    pub shown: crate::look::Look,
    /// Which asks of the plugins `shown` was made from.
    pub version: u64,
}
