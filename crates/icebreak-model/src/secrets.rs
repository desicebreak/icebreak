//! A credential store the app brings, for a platform `keyring` has none for:
//! Android's Keystore, through Rune. The app [`install`]s it once, before
//! anything reads a login, and each network keeps its secrets there instead of
//! in the OS credential store: Discord's logins and the key its cache is
//! encrypted with, and Matrix's sessions.

use std::sync::OnceLock;

use anyhow::Result;
use icebreak_text::i18n::later;

/// What this platform calls its credential store, for what the person reads.
pub const PLACE: &str = if cfg!(target_os = "android") {
    "Android Keystore"
} else if cfg!(target_os = "ios") {
    "iOS Keychain"
} else {
    "OS credential store"
};

/// The line saying where a login is kept, to be translated where it shows.
pub fn notice() -> &'static str {
    if cfg!(target_os = "android") {
        later("Credentials are stored in the Android Keystore.")
    } else if cfg!(target_os = "ios") {
        later("Credentials are stored in the iOS Keychain.")
    } else {
        later("Credentials are stored in the OS credential store.")
    }
}

/// Named secrets, as the OS credential store keeps them: by the name each
/// network gives each, under the app's own service. Blocking, like the store
/// itself.
pub trait Secrets: Send + Sync {
    /// The secret kept under `name`, or none.
    fn read(&self, name: &str) -> Result<Option<String>>;
    /// Keeps `value` under `name`, replacing what was there.
    fn write(&self, name: &str, value: &str) -> Result<()>;
    /// Forgets `name`; nothing there is not an error.
    fn delete(&self, name: &str) -> Result<()>;
}

static INSTALLED: OnceLock<Box<dyn Secrets>> = OnceLock::new();

/// Keeps secrets in `store` from now on. The first one installed stays.
pub fn install(store: Box<dyn Secrets>) {
    let _ = INSTALLED.set(store);
}

/// The store [`install`]ed, if the app brought one.
pub fn installed() -> Option<&'static dyn Secrets> {
    INSTALLED.get().map(Box::as_ref)
}
