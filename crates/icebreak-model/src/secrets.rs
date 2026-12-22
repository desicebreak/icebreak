//! A credential store the app brings, for a platform `keyring` has none for:
//! Android's Keystore, through Rune. The app [`install`]s it once, before
//! anything reads a login, and each network keeps its secrets there instead of
//! in the OS credential store: Discord's logins and the key its cache is
//! encrypted with, and Matrix's sessions.

use std::sync::OnceLock;

use anyhow::Result;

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
