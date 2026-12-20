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
pub(crate) mod dress;
#[cfg(feature = "plugins")]
pub(crate) mod on;
#[cfg(feature = "plugins")]
mod rows;
#[cfg(feature = "plugins")]
pub(crate) mod surfaces;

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
use crate::view::menu::Row;
#[cfg(not(feature = "plugins"))]
use crate::window::Window;

#[cfg(not(feature = "plugins"))]
pub(crate) trait WindowPluginsLook {
    fn plugin_hides(&self, _: Part) -> bool;
    fn plugin_rail_buttons(&self, _: f32) -> Vec<rune::El>;
    fn plugin_header_buttons(&self) -> Vec<rune::El>;
    fn plugin_edit_place_rows(&self, _: PlaceKind, _: &str, _: &mut Vec<Row>);
    fn plugin_edit_person_rows(&self, _: &str, _: bool, _: &mut Vec<Row>);
    fn plugin_menu_row(&mut self, _: &str);
    fn sync_look(&mut self) -> bool;
    fn plugin_strip(&self, _: bool) -> Option<rune::El>;
    fn plugin_row_drag(&self, item: rune::El, _: &str) -> rune::El;
    fn plugin_row_zone(&self) -> Option<rune::El>;
    fn plugin_sidebar(&self) -> rune::El;
    fn plugin_members(&self) -> rune::El;
    fn plugin_fold_overlays(&self, root: rune::El) -> rune::El;
    fn plugin_has_fold_overlay(&self) -> bool;
    fn plugin_taken_folders(&self) -> &std::collections::BTreeSet<String>;
    fn follow_column(&mut self) -> bool;
    fn plugin_column_view(&self) -> Option<rune::El>;
    fn plugin_column_click(&mut self, _: &crate::rail::Item, _: bool);
    fn plugin_surface_rows(&self, _: Surface, _: &str) -> Vec<Row>;
    fn plugin_media_rows(&self, _: &str, _: usize) -> Vec<Row>;
    fn plugin_field_menu(&self, menu: rune::PopupMenu) -> rune::PopupMenu;
    fn plugin_field_picked(&mut self, _: &str);
    fn plugin_emoji_chip(&self, chip: rune::El, _: &str) -> rune::El;
    fn plugin_role_line(&self, line: rune::El, _: &str) -> rune::El;
    fn open_plugin_rows(&mut self, _: Surface, _: &str, _: (f32, f32));
    fn plugin_edit_message_rows<R: Editable>(
        &self,
        _: &icebreak_core::chat::ChatMessage,
        _: &mut Vec<R>,
    ) -> Vec<Row>;
}

#[cfg(not(feature = "plugins"))]
impl WindowPluginsLook for Window {
    fn plugin_hides(&self, _: Part) -> bool {
        false
    }

    fn plugin_rail_buttons(&self, _: f32) -> Vec<rune::El> {
        Vec::new()
    }

    fn plugin_header_buttons(&self) -> Vec<rune::El> {
        Vec::new()
    }

    fn plugin_edit_place_rows(&self, _: PlaceKind, _: &str, _: &mut Vec<Row>) {}

    fn plugin_edit_person_rows(&self, _: &str, _: bool, _: &mut Vec<Row>) {}

    fn plugin_menu_row(&mut self, _: &str) {}

    fn sync_look(&mut self) -> bool {
        false
    }

    fn plugin_strip(&self, _: bool) -> Option<rune::El> {
        None
    }

    fn plugin_row_drag(&self, item: rune::El, _: &str) -> rune::El {
        item
    }

    fn plugin_row_zone(&self) -> Option<rune::El> {
        None
    }

    fn plugin_sidebar(&self) -> rune::El {
        crate::view::channels::view(self)
    }

    fn plugin_members(&self) -> rune::El {
        crate::view::members::view(self)
    }

    fn plugin_fold_overlays(&self, root: rune::El) -> rune::El {
        root
    }

    fn plugin_has_fold_overlay(&self) -> bool {
        false
    }

    fn plugin_taken_folders(&self) -> &std::collections::BTreeSet<String> {
        static NONE: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        &NONE
    }

    fn follow_column(&mut self) -> bool {
        false
    }

    fn plugin_column_view(&self) -> Option<rune::El> {
        None
    }

    fn plugin_column_click(&mut self, _: &crate::rail::Item, _: bool) {}

    fn plugin_surface_rows(&self, _: Surface, _: &str) -> Vec<Row> {
        Vec::new()
    }

    fn plugin_media_rows(&self, _: &str, _: usize) -> Vec<Row> {
        Vec::new()
    }

    fn plugin_field_menu(&self, menu: rune::PopupMenu) -> rune::PopupMenu {
        menu
    }

    fn plugin_field_picked(&mut self, _: &str) {}

    fn plugin_emoji_chip(&self, chip: rune::El, _: &str) -> rune::El {
        chip
    }

    fn plugin_role_line(&self, line: rune::El, _: &str) -> rune::El {
        line
    }

    fn open_plugin_rows(&mut self, _: Surface, _: &str, _: (f32, f32)) {}

    fn plugin_edit_message_rows<R: Editable>(
        &self,
        _: &icebreak_core::chat::ChatMessage,
        _: &mut Vec<R>,
    ) -> Vec<Row> {
        Vec::new()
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

pub(crate) use crate::ui::plugins::Sized;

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
