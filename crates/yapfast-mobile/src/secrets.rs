//! The Discord logins on a phone: Rune's credential store, which is the
//! Android Keystore (an AES key that never leaves it, with the encrypted
//! values in the app's private preferences) or the iOS Keychain. Desktop
//! keeps them with `keyring`; see `yapfast_discord::token`.

use anyhow::{Result, anyhow};
use rune::credentials::{CredentialError, Credentials};
use yapfast_core::yapfast_discord::token_store::Secrets;

/// The service every credential is kept under, as `keyring` gets it on desktop.
const SERVICE: &str = "io.github.yapfast.Yapfast";

/// Rune's store, as `yapfast_discord::token` keeps logins in one.
pub struct Keystore(Credentials);

impl Keystore {
    /// The platform's store.
    pub fn system() -> Self {
        Self(Credentials::system())
    }
}

/// What the store refused, said without a secret: Rune's errors name none.
fn refused(error: CredentialError, what: &'static str) -> anyhow::Error {
    tracing::warn!(%error, "the credential store refused: {what}");
    anyhow!(what)
}

impl Secrets for Keystore {
    fn read(&self, name: &str) -> Result<Option<String>> {
        let found = self.0.read_account(SERVICE, name).map_err(|error| {
            refused(error, "could not read the login from the Android Keystore")
        })?;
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
            .map_err(|error| refused(error, "could not save the login in the Android Keystore"))
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.0
            .delete_account(SERVICE, name)
            .map(drop)
            .map_err(|error| {
                refused(
                    error,
                    "could not remove the login from the Android Keystore",
                )
            })
    }
}
