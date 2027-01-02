//! How a sound device is named wherever one is chosen: the device menus
//! (`icebreak-rune-calls`' `popups/device.rs`) and Settings' Voice & Video.

use icebreak_text::i18n::{self, tr};

/// How the system's sound service names what it uses itself.
const DEFAULT: &str = "default: ";

/// A device as its row names it, the system's own as Discord's "Default".
pub fn device_label(name: &str) -> String {
    match name.strip_prefix(DEFAULT) {
        Some(device) => i18n::fill(tr("Default ({})"), &[&device]),
        None => name.to_owned(),
    }
}
