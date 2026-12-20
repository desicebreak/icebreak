//! What the window's areas share: the window's state, the client and pump
//! under it, the preferences and the look, the small widgets every screen is
//! built from, and the state each area keeps between frames
//! (`docs/client/structure.md`). Nothing here names an area's view code; an
//! area reaches another through this module.
//!
//! This is the contents of the `icebreak-rune-kit` crate (plans/crate-split.md,
//! R2): paths inside it are written as `crate::name`, where `name` is a
//! module below, so they hold once it is a crate of its own.

pub mod activation;
pub mod appearance;
pub mod apply;
pub mod chrome;
pub mod client;
pub mod clipboard;
pub mod code;
pub mod control_file;
pub mod custom_sounds;
pub mod device_menu;
pub mod dialogs;
pub mod fonts;
pub mod form;
pub mod hooks;
pub mod idle;
pub mod info_cards;
pub mod layer;
pub mod leave_ask;
pub mod link_tip;
pub mod links;
pub mod lists;
pub mod look;
pub mod markdown;
pub mod message_table;
pub mod mobile;
pub mod native;
pub mod notify;
pub mod permissions;
pub mod pictures;
pub mod placement;
#[cfg(feature = "plugins")]
pub mod plugin_files;
pub mod poll;
pub mod prefs;
pub mod profile_kit;
pub mod profile_look;
pub mod pump;
pub mod qr;
pub mod rail;
pub mod rail_folders;
pub mod rich_text;
pub mod see_through;
pub mod sheet;
pub mod sidebar_rows;
pub mod staging;
pub mod system_clock;
pub mod theme_art;
pub mod threads;
pub mod times;
pub mod titlebar;
pub mod ui;
pub mod uploads;
pub mod voice_prefs;
pub mod widgets;
pub mod window;
pub mod window_mobile;
pub mod zoom;
