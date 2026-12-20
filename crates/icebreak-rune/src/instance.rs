//! One Icebreak for each data folder, through Rune's `single_instance`
//! (docs/client/rune.md): a later start hands its arguments to the first,
//! whose window `links` shows, and ends. Not on mobile, where the system
//! keeps one app and hands it links itself.

use std::path::Path;

/// The URL schemes Icebreak opens: `icebreak:` is its own, `discord:` is
/// Discord's, which Settings may claim. Only an argument on one of them is a
/// link, so a flag's URL isn't taken for one.
const SCHEMES: [&str; 2] = ["icebreak", "discord"];

/// The name a data folder's Icebreak claims: the app's id for the usual
/// folder, which is also the name a `DBusActivatable` desktop entry
/// reaches, and that id with a hash of the folder for another, so they run
/// side by side as they always have. A letter first, as a bus name's last
/// element can't start with a digit.
pub fn instance_id(app_id: &str, root: &Path) -> String {
    let root = std::path::absolute(root).unwrap_or_else(|_| root.to_owned());
    let usual = icebreak_core::default_directory()
        .ok()
        .map(|usual| std::path::absolute(&usual).unwrap_or(usual));
    if usual.as_deref() == Some(root.as_path()) {
        return app_id.to_owned();
    }
    // FNV-1a, which doesn't change between Rust versions.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let bytes = root.as_os_str().as_encoded_bytes();
    for byte in bytes {
        // Windows compares paths without case.
        let byte = if cfg!(windows) {
            byte.to_ascii_lowercase()
        } else {
            *byte
        };
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{app_id}.d{hash:016x}")
}

/// Makes this start the folder's only Icebreak before any window opens:
/// false when another runs there, which got this start's arguments and
/// shows its window (or stays in the tray for `--background`), so `main`
/// ends. `alone` is false where Settings allows more windows. Also names
/// the schemes that count as links.
pub fn claim_instance(app_id: &str, root: &Path, alone: bool) -> bool {
    rune::url_schemes(SCHEMES);
    if !alone {
        tracing::info!("Settings allows more windows; not claiming the folder");
        return true;
    }
    let id = instance_id(app_id, root);
    let first = rune::single_instance(&id);
    if first {
        tracing::debug!(%id, "this Icebreak is the folder's first");
    } else {
        tracing::info!("Icebreak already runs on this folder; handed this start to it");
    }
    first
}

/// Lets the folder go before this process starts Icebreak again or an update
/// replaces it, so the next start claims it at once rather than finding this
/// one still holding it.
pub fn release_instance() {
    rune::release_instance();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_has_its_own_name_of_a_letter_first_element() {
        let first = instance_id("io.example.App", Path::new("/data/one"));
        let second = instance_id("io.example.App", Path::new("/data/two"));
        assert_ne!(first, second);
        assert_eq!(first, instance_id("io.example.App", Path::new("/data/one")));
        let last = first.rsplit('.').next().unwrap();
        assert!(last.starts_with('d') && last.len() == 17);
    }

    #[test]
    fn the_usual_folder_has_the_apps_own_name() {
        let usual = icebreak_core::default_directory().expect("a home folder");
        assert_eq!(instance_id("io.example.App", &usual), "io.example.App");
    }
}
