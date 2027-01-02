//! What the window's areas share: the window's state, the client and pump
//! under it, the preferences and the look, the small widgets every screen is
//! built from, and the state each area keeps between frames
//! (`docs/client/structure.md`). Nothing here names an area's view code; an
//! area reaches another through this module.

pub mod activation;
pub mod appearance;
pub mod apply;
pub mod banners;
pub mod call_watch;
pub mod category_folds;
pub mod chrome;
pub mod client;
pub mod clipboard;
pub mod code;
pub mod contrast;
pub mod control_file;
pub mod custom_sounds;
pub mod device_menu;
pub mod emoji_card;
pub mod emoji_fonts;
/// Discord's lists, ids and links, as `icebreak-discord-text` has them, for the
/// window crates that show Discord's own.
pub use icebreak_discord_text::discord;
pub mod dialogs;
pub mod fonts;
pub mod form;
pub mod found;
pub mod hooks;
pub mod icons;
pub mod idle;
mod in_view;
pub mod incoming;
pub mod info_cards;
pub mod ink;
pub(crate) mod jumbo;
pub mod layer;
pub mod leave_ask;
pub mod link_tip;
pub mod links;
pub mod lists;
pub mod look;
pub mod markdown;
pub mod message_shift;
pub mod message_table;
pub mod mobile;
pub mod motion;
pub mod native;
pub mod notify;
pub mod outgoing;
pub mod permissions;
pub mod person_name;
pub mod pictures;
pub mod placement;
pub mod places;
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
pub mod saving;
pub mod see_through;
pub mod segments;
pub mod services;
pub mod sheet;
pub mod sidebar_rows;
pub mod staging;
pub mod status_text;
pub mod submenu;
pub mod suggested;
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
