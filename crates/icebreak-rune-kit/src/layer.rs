//! Where in the Escape chain an area's hook runs.

/// Where in the Escape chain a hook runs: dialogs before the core's
/// modals, overlays before Settings closes, menus before the composer's
/// states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Dialog,
    Overlay,
    Menu,
}
