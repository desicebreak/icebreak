//! State the window keeps between frames for `plugins`, `plugins/look`.

#[cfg(feature = "plugins")]
use icebreak_plugins_ui::page::View as PluginPageView;
#[cfg(feature = "plugins")]
use rune::TextEdit;
#[cfg(feature = "plugins")]
use std::collections::{BTreeMap, HashSet};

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
    /// The git address typed to install a plugin from.
    #[cfg(feature = "plugins")]
    pub address: TextEdit,
    /// The open review's powerful permissions are ticked as understood.
    #[cfg(feature = "plugins")]
    pub review_understood: bool,
}

/// What the plugins changed of the interface; nothing in a build without them.
#[derive(Default)]
pub struct Look {
    #[cfg(feature = "plugins")]
    pub overrides: Option<std::sync::Arc<icebreak_plugins_ui::ui::UiOverrides>>,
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

/// A size a plugin may set (`ui.sizes`), as the views name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sized {
    /// Messages' text.
    Text,
    SidebarWidth,
    MembersWidth,
    ChannelRow,
    MessageGap,
    GroupGap,
}

impl crate::window::Window {
    /// What a plugin sets of `size`, while one does.
    #[cfg(feature = "plugins")]
    pub fn plugin_size(&self, size: Sized) -> Option<f32> {
        use icebreak_plugins_ui::ui::Size;
        let size = match size {
            Sized::Text => Size::TextSize,
            Sized::SidebarWidth => Size::SidebarWidth,
            Sized::MembersWidth => Size::MembersWidth,
            Sized::ChannelRow => Size::ChannelRowHeight,
            Sized::MessageGap => Size::MessageGap,
            Sized::GroupGap => Size::MessageGroupGap,
        };
        self.plugins_ui
            .look
            .overrides
            .as_deref()
            .and_then(|overrides| overrides.size(size))
    }

    /// What a plugin sets of `size`: nothing in a build without plugins.
    #[cfg(not(feature = "plugins"))]
    pub fn plugin_size(&self, _: Sized) -> Option<f32> {
        None
    }

    /// Messages' type: a plugin's text size while one sets it (`text-size`),
    /// else what Accessibility chose.
    pub fn shown_chat(&self, chosen: crate::look::Chat) -> crate::look::Chat {
        match self.plugin_size(Sized::Text) {
            Some(px) => crate::look::Chat::new(px.round().clamp(1.0, 64.0) as u8),
            None => chosen,
        }
    }
}
