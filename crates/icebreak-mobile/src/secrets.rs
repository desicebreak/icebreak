//! The Discord logins on a phone: Rune's credential store, which is the
//! Android Keystore (an AES key that never leaves it, with the encrypted
//! values in the app's private preferences) or the iOS Keychain. Desktop
//! keeps them with `keyring`; see `icebreak_discord_api::token`.

use anyhow::{Result, anyhow};
use icebreak_discord_api::token_store::Secrets;
use rune::credentials::{CredentialError, Credentials};

/// The service every credential is kept under, as `keyring` gets it on desktop.
const SERVICE: &str = "io.github.desicebreak.Icebreak";

/// What this platform calls the store, for what the person reads.
const STORE: &str = if cfg!(target_os = "ios") {
    "iOS Keychain"
} else {
    "Android Keystore"
};

/// Rune's store, as `icebreak_discord_api::token` keeps logins in one.
pub struct Keystore(Credentials);

impl Keystore {
    /// The platform's store.
    pub fn system() -> Self {
        Self(Credentials::system())
    }
}

/// What the store refused to do, said without a secret: Rune's errors name
/// none.
fn refused(error: CredentialError, what: &str) -> anyhow::Error {
    tracing::warn!(%error, "the {STORE} refused to {what} the login");
    anyhow!("could not {what} the login in the {STORE}")
}

impl Secrets for Keystore {
    fn read(&self, name: &str) -> Result<Option<String>> {
        let found = self
            .0
            .read_account(SERVICE, name)
            .map_err(|error| refused(error, "read"))?;
        found
            .map(|credential| {
                String::from_utf8(credential.secret().to_vec())
                    .map_err(|_| anyhow!("the stored login is not text"))
            })
            .transpose()
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.0
            .write_account(SERVICE, name, value.as_bytes())
            .map_err(|error| refused(error, "save"))
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.0
            .delete_account(SERVICE, name)
            .map(drop)
            .map_err(|error| refused(error, "remove"))
    }
}
