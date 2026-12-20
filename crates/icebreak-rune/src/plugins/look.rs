//! The changes enabled plugins make to the window's own interface: buttons
//! at the foot of the server rail and in a conversation's header, rows added
//! to a menu and the built-in rows they hide, relabel or move, and the parts
//! of the window they hide.
//!
//! What they ask for is their manifests' `ui` sections, checked and merged by
//! `icebreak_core::plugins::ui`; this holds the result for the views to read,
//! taken again whenever the core says the plugins changed
//! (`Effect::Interface`). Without the `plugins` feature nothing changes.

#[cfg(feature = "plugins")]
mod dress;
#[cfg(feature = "plugins")]
mod on;
#[cfg(feature = "plugins")]
mod rows;
#[cfg(feature = "plugins")]
mod surfaces;

/// A part of the window a plugin may hide (`ui.hide_parts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    TimelineTyping,
    MessageReply,
    MessageReact,
    MessageMore,
    AccountIdentity,
    TimelineIntro,
    ComposerGif,
    ComposerSticker,
    ComposerEmoji,
    ComposerPlus,
    Rail,
    Sidebar,
    Header,
    AccountPanel,
    Members,
}

/// What the plugins changed of the interface; nothing in a build without them.
#[derive(Default)]
pub(crate) struct Look {
    #[cfg(feature = "plugins")]
    pub(super) overrides: Option<std::sync::Arc<icebreak_core::plugins::ui::UiOverrides>>,
    /// The development folders' stand-in slots, shown once.
    #[cfg(feature = "plugins")]
    pub(super) previewed: bool,
    /// The person's own look while the plugins' colours are over it.
    #[cfg(feature = "plugins")]
    worn: Option<dress::Worn>,
    /// How many times the plugins' asks were taken, to tell a look made from
    /// the last ones.
    #[cfg(feature = "plugins")]
    version: u64,
    /// The person's own look as the core last heard it.
    #[cfg(feature = "plugins")]
    told: Option<crate::look::Look>,
}

/// A surface whose menu plugins add rows to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "plugins"),
    allow(dead_code, reason = "a build without plugins adds no row")
)]
pub(crate) enum Surface {
    Composer,
    Attach,
    Image,
    Sticker,
    Emoji,
    Role,
    Tab,
}

#[cfg(not(feature = "plugins"))]
mod off {
    use super::Part;
    use crate::view::menu::Row;
    use crate::window::Window;

    impl Window {
        pub(crate) fn plugin_hides(&self, _: Part) -> bool {
            false
        }
        pub(crate) fn plugin_rail_buttons(&self, _: f32) -> Vec<rune::El> {
            Vec::new()
        }
        pub(crate) fn plugin_header_buttons(&self) -> Vec<rune::El> {
            Vec::new()
        }
        pub(crate) fn plugin_edit_place_rows(
            &self,
            _: super::PlaceKind,
            _: &str,
            _: &mut Vec<Row>,
        ) {
        }
        pub(crate) fn plugin_edit_person_rows(&self, _: &str, _: bool, _: &mut Vec<Row>) {}
        pub(crate) fn plugin_menu_row(&mut self, _: &str) {}
        pub(crate) fn plugin_size(&self, _: super::Sized) -> Option<f32> {
            None
        }
        pub(crate) fn shown_chat(&self, chosen: crate::look::Chat) -> crate::look::Chat {
            chosen
        }
        pub(crate) fn sync_look(&mut self) -> bool {
            false
        }
        pub(crate) fn plugin_strip(&self, _: bool) -> Option<rune::El> {
            None
        }
        pub(crate) fn plugin_row_drag(&self, item: rune::El, _: &str) -> rune::El {
            item
        }
        pub(crate) fn plugin_row_zone(&self) -> Option<rune::El> {
            None
        }
        pub(crate) fn plugin_sidebar(&self) -> rune::El {
            crate::view::channels::view(self)
        }
        pub(crate) fn plugin_members(&self) -> rune::El {
            crate::view::members::view(self)
        }
        pub(crate) fn plugin_fold_overlays(&self, root: rune::El) -> rune::El {
            root
        }
        pub(crate) fn plugin_has_fold_overlay(&self) -> bool {
            false
        }
        pub(crate) fn plugin_taken_folders(&self) -> &std::collections::BTreeSet<String> {
            static NONE: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            &NONE
        }
        pub(crate) fn follow_column(&mut self) -> bool {
            false
        }
        pub(crate) fn plugin_column_view(&self) -> Option<rune::El> {
            None
        }
        pub(crate) fn plugin_column_click(&mut self, _: &crate::rail::Item, _: bool) {}
        pub(crate) fn plugin_surface_rows(&self, _: super::Surface, _: &str) -> Vec<Row> {
            Vec::new()
        }
        pub(crate) fn plugin_media_rows(&self, _: &str, _: usize) -> Vec<Row> {
            Vec::new()
        }
        pub(crate) fn plugin_field_menu(&self, menu: rune::PopupMenu) -> rune::PopupMenu {
            menu
        }
        pub(crate) fn plugin_field_picked(&mut self, _: &str) {}
        pub(crate) fn plugin_emoji_chip(&self, chip: rune::El, _: &str) -> rune::El {
            chip
        }
        pub(crate) fn plugin_role_line(&self, line: rune::El, _: &str) -> rune::El {
            line
        }
        pub(crate) fn open_plugin_rows(&mut self, _: super::Surface, _: &str, _: (f32, f32)) {}
        pub(crate) fn plugin_edit_message_rows<R: super::Editable>(
            &self,
            _: &icebreak_core::chat::ChatMessage,
            _: &mut Vec<R>,
        ) -> Vec<Row> {
            Vec::new()
        }
    }
}

/// Which of the menus plugins name a place's menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    Folder,
    Category,
    Server,
    ServerHeader,
    Dm,
    GroupDm,
    Thread,
    Channel,
}

/// A size a plugin may set (`ui.sizes`), as the views name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sized {
    /// Messages' text.
    Text,
    SidebarWidth,
    MembersWidth,
    ChannelRow,
    MessageGap,
    GroupGap,
}

/// What a menu's row lets a plugin do to it, so the place, person and
/// message menus, each with a row type of its own, share one pass over their
/// rows (`rows::edit_rows`).
pub(crate) trait Editable {
    /// The name a manifest gives this built-in row (`ui::EDITABLE_ROWS`), when
    /// it is one a plugin may change.
    fn name(&self) -> Option<&'static str>;
    /// Shows `label` in its place, naming the `credit` under it unless it
    /// already has a subtitle.
    fn relabel(&mut self, label: &str, credit: String);
}
