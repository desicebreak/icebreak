//! The Fluxer login kept on this device: which account on which instance, in
//! `fluxer.json` in Icebreak's folder, and its token in the credential store,
//! the one the app brought on a phone and `keyring`'s on a desktop. The file
//! holds no secret.

use std::{
    io::{ErrorKind, Write as _},
    path::Path,
};

use anyhow::{Context as _, Result, anyhow};
use icebreak_model::secrets::{self, Secrets};
use serde::{Deserialize, Serialize};

use crate::{
    auth::SessionRecord,
    error::Secret,
    id::{FluxerAccountId, FluxerInstanceKey, FluxerUserId},
};

const FILE: &str = "fluxer.json";
/// The service every one of Icebreak's credentials is kept under.
const SERVICE: &str = "io.github.desicebreak.Icebreak";

/// Who is signed in here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    /// Icebreak's name for the account, which its rooms' ids carry.
    pub account: String,
    /// The instance's origin.
    pub instance: String,
    /// The account's user id there.
    pub user: String,
    /// Its name as it was last reached, which it shows under while the
    /// instance can't be; empty until then.
    #[serde(default)]
    pub name: String,
}

impl Record {
    pub(super) fn id(&self) -> Result<FluxerAccountId> {
        self.account
            .parse()
            .map_err(|_| anyhow!("the saved Fluxer account is damaged"))
    }

    /// The credential store's name for this account's token.
    fn entry(&self) -> Result<String> {
        let damaged = || anyhow!("the saved Fluxer account is damaged");
        Ok(SessionRecord {
            account: self.id()?,
            instance: FluxerInstanceKey::parse(&self.instance).map_err(|_| damaged())?,
            user: FluxerUserId::parse(&self.user).map_err(|_| damaged())?,
            sudo_until_ms: None,
        }
        .keyring_entry())
    }
}

/// The credential store logins go to: the app's, or the system's.
pub(super) fn store() -> &'static dyn Secrets {
    secrets::installed().unwrap_or(&Keyring)
}

struct Keyring;

impl Keyring {
    fn entry(name: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, name)
            .map_err(|_| anyhow!("could not access the OS credential store"))
    }
}

impl Secrets for Keyring {
    fn read(&self, name: &str) -> Result<Option<String>> {
        match Self::entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(anyhow!(
                "could not read the login in the OS credential store"
            )),
        }
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        Self::entry(name)?
            .set_password(value)
            .map_err(|_| anyhow!("could not save the login in the OS credential store"))
    }

    fn delete(&self, name: &str) -> Result<()> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(anyhow!(
                "could not remove the login from the OS credential store"
            )),
        }
    }
}

/// Whether a login is saved here, without reading the credential store.
pub(super) fn present(root: &Path) -> bool {
    root.join(FILE).exists()
}

fn record(root: &Path) -> Result<Option<Record>> {
    let text = match std::fs::read(root.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(anyhow!("could not read the saved Fluxer account")),
    };
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|_| anyhow!("the saved Fluxer account is damaged"))
}

/// The saved login and its token, or none saved.
pub(super) fn load(store: &dyn Secrets, root: &Path) -> Result<Option<(Record, Secret)>> {
    let Some(record) = record(root)? else {
        return Ok(None);
    };
    let token = store
        .read(&record.entry()?)?
        .context("the Fluxer login is no longer in the credential store; sign in again")?;
    Ok(Some((record, Secret::new(token))))
}

/// Keeps `record` and its token, in place of any login kept before. The token
/// goes first, so a failure never leaves a record without one.
pub(super) fn save(
    store: &dyn Secrets,
    root: &Path,
    record: &Record,
    token: &Secret,
) -> Result<()> {
    let old = self::record(root).ok().flatten();
    let name = record.entry()?;
    store.write(&name, token.expose())?;
    if let Err(error) = write(root, record) {
        let _ = store.delete(&name);
        return Err(error);
    }
    // The token of the login this one replaced.
    if let Some(old) = old.and_then(|old| old.entry().ok())
        && old != name
    {
        let _ = store.delete(&old);
    }
    Ok(())
}

/// Writes `record` to the file in one step.
pub(super) fn write(root: &Path, record: &Record) -> Result<()> {
    let bytes = serde_json::to_vec(record)?;
    tempfile::NamedTempFile::new_in(root)
        .and_then(|mut file| {
            file.write_all(&bytes)?;
            file.as_file().sync_all()?;
            file.persist(root.join(FILE)).map_err(|error| error.error)
        })
        .context("could not save the Fluxer account")?;
    Ok(())
}

/// Forgets the saved login and its token.
pub(super) fn forget(store: &dyn Secrets, root: &Path) -> Result<()> {
    // The token first, so a failure can be retried from the record.
    if let Ok(Some(record)) = record(root) {
        store.delete(&record.entry()?)?;
    }
    match std::fs::remove_file(root.join(FILE)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(anyhow!("could not forget the saved Fluxer account")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Mutex};

    #[derive(Default)]
    struct Memory(Mutex<HashMap<String, String>>);

    impl Secrets for Memory {
        fn read(&self, name: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(name).cloned())
        }
        fn write(&self, name: &str, value: &str) -> Result<()> {
            self.0.lock().unwrap().insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<()> {
            self.0.lock().unwrap().remove(name);
            Ok(())
        }
    }

    fn kept(user: &str) -> Record {
        Record {
            account: FluxerAccountId::new().to_string(),
            instance: "https://fluxer.example".into(),
            user: user.into(),
            name: String::new(),
        }
    }

    #[test]
    fn the_token_is_kept_in_the_store_and_never_in_the_file() {
        let store = Memory::default();
        let dir = tempfile::tempdir().unwrap();
        assert!(!present(dir.path()));
        assert!(load(&store, dir.path()).unwrap().is_none());

        let first = kept("7");
        save(&store, dir.path(), &first, &Secret::new("first-token")).unwrap();
        assert!(present(dir.path()));
        let file = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(!file.contains("first-token"), "{file}");
        let (record, token) = load(&store, dir.path()).unwrap().unwrap();
        assert_eq!(record, first);
        assert_eq!(token.expose(), "first-token");

        // Another login takes its place, and its token goes.
        let second = kept("8");
        save(&store, dir.path(), &second, &Secret::new("second-token")).unwrap();
        assert_eq!(store.0.lock().unwrap().len(), 1);
        assert_eq!(load(&store, dir.path()).unwrap().unwrap().0, second);

        forget(&store, dir.path()).unwrap();
        assert!(store.0.lock().unwrap().is_empty());
        assert!(!present(dir.path()));
        forget(&store, dir.path()).unwrap();
    }

    #[test]
    fn a_record_without_its_token_says_to_sign_in_again() {
        let store = Memory::default();
        let dir = tempfile::tempdir().unwrap();
        save(&store, dir.path(), &kept("7"), &Secret::new("token")).unwrap();
        store.0.lock().unwrap().clear();
        let error = load(&store, dir.path()).unwrap_err().to_string();
        assert!(error.contains("sign in again"), "{error}");
        // The record stays until the person signs out or in.
        assert!(present(dir.path()));
    }
}
