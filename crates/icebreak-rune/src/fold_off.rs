//! Without the plugin system the sidebar and the member list are never
//! folded away: their panes are drawn as they are, and nothing unrolls over
//! the chat. The same four calls as `plugins/fold.rs`, which a build with
//! plugins draws them with.

use rune::El;

use crate::window::Window;
use icebreak_rune_nav::channels;
use icebreak_rune_people::members;

pub(crate) trait WindowPluginsFold {
    fn plugin_sidebar(&self) -> El;
    fn plugin_members(&self) -> El;
    fn plugin_fold_overlays(&self, root: El) -> El;
    fn plugin_has_fold_overlay(&self) -> bool;
}

impl WindowPluginsFold for Window {
    fn plugin_sidebar(&self) -> El {
        channels::view(self)
    }

    fn plugin_members(&self) -> El {
        members::view(self)
    }

    fn plugin_fold_overlays(&self, root: El) -> El {
        root
    }

    fn plugin_has_fold_overlay(&self) -> bool {
        false
    }
}
