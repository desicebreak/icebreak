//! The window's areas, one folder each (docs/client/structure.md): a group
//! imports only the kit and the groups below it, in this order: plugins_ui,
//! people, calls, server_admin, settings, composer, nav, timeline.

pub(crate) mod calls;
pub(crate) mod composer;
pub(crate) mod nav;
pub(crate) mod people;
pub(crate) mod plugins_ui;
pub(crate) mod server_admin;
pub(crate) mod settings;
pub(crate) mod timeline;
