//! The Discord logins live in the OS credential store, next to Icebreak's Matrix
//! session, and never in Matrix. So does the key [`crate::cache`] encrypts
//! its files with.
//!
//! As in Discord's own apps, several accounts are linked on one device, and
//! one of them is the active account, which Icebreak connects.
//! Each account is one credential, `discord-account-<id>`: its login, and the
//! little the account switcher shows of it before it connects (its username,
//! name, and its avatar's address) and how it was linked ([`Origin`]), which
//! decides whether logging it out ends its session on Discord. Another,
//! `discord-accounts`, lists their ids and says which is active. A login
//! linked before there could be several, under `discord-token`, becomes an
//! account of its own the first time they're read, linked as the marker
//! beside it, `discord-token-origin`, says.
//!
//! A Linux desktop without a keyring can keep them in a file only the
//! person's user reads instead ([`keep_in_file`]), once they choose it where
//! linking says none is running.

use std::{
    collections::HashMap,
    fmt::Write as _,
    io::Write as _,
    path::PathBuf,
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context as _, Result, anyhow, bail};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};

use keyring::Entry;

use serde::{Deserialize, Serialize};

use sha2::{Digest, Sha256};

mod not_linked;

pub use not_linked::*;

const SERVICE: &str = "io.github.desicebreak.Icebreak";

/// The linked accounts' ids, and which one is active.
const INDEX: &str = "discord-accounts";

/// The start of each account's credential, which its id ends.
const ACCOUNT_PREFIX: &str = "discord-account-";

/// Where the login linked before accounts were several was kept, by QR code
/// or by the developer probe's store-token command; moved to an account when
/// read.
const ACCOUNT: &str = "discord-token";

/// Where the first probe kept the token; moved the same way.
const EARLIER_ACCOUNT: &str = "discord-probe-token";

/// How the login under `ACCOUNT` was linked, as [`marker`] writes it, kept
/// beside it before there could be several; moved into its account with it.
const ORIGIN: &str = "discord-token-origin";

/// The key of the files [`crate::cache`] keeps, in hex.
const CACHE_KEY: &str = "discord-cache-key";

/// How a login came to Icebreak, which decides whether logging it out ends its
/// session on Discord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Icebreak's own login, by QR code: a session of its own.
    Qr,
    /// Icebreak's own login, by password: a session of its own.
    Password,
    /// A token the person pasted: the session of the app or browser it was
    /// copied from.
    Pasted,
    /// Linked before Icebreak kept how, or by the developer probe.
    Unknown,
}

impl Origin {
    /// Whether logging out ends the session on Discord: only for Icebreak's
    /// own login. Ending a pasted token's session signs out the app it came
    /// from, so an unknown one is left as a pasted one is.
    pub fn ends_session(self) -> bool {
        matches!(self, Self::Qr | Self::Password)
    }

    /// As an account's credential keeps it: empty for [`Origin::Unknown`].
    fn name(self) -> &'static str {
        match self {
            Self::Qr => "qr",
            Self::Password => "password",
            Self::Pasted => "pasted",
            Self::Unknown => "",
        }
    }

    /// What [`Origin::name`] wrote; unknown for anything else.
    fn named(name: &str) -> Self {
        match name {
            "qr" => Self::Qr,
            "password" => Self::Password,
            "pasted" => Self::Pasted,
            _ => Self::Unknown,
        }
    }
}

/// What [`ORIGIN`] kept for `token` linked as `origin`: how, and a hash of
/// the login it's for, so one left beside another login, by an earlier
/// version say, doesn't count. Nothing for [`Origin::Unknown`].
#[cfg(test)]
fn marker(origin: Origin, token: &str) -> Option<String> {
    match origin {
        Origin::Unknown => None,
        origin => Some(format!("{} {}", origin.name(), fingerprint(token))),
    }
}

fn fingerprint(token: &str) -> String {
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(token.as_bytes()) {
        let _ = write!(hash, "{byte:02x}");
    }
    hash
}

/// How `token` was linked, by the [`ORIGIN`] marker kept beside it: unknown
/// without one, or with one for another login or that can't be read.
fn origin_in(marker: Option<&str>, token: &str) -> Origin {
    let Some((how, hash)) = marker.and_then(|marker| marker.split_once(' ')) else {
        return Origin::Unknown;
    };
    if hash != fingerprint(token) {
        return Origin::Unknown;
    }
    Origin::named(how)
}

/// Why Linux's keyring can't take or give a login, said so the person can
/// act on it. Linking offers the guide to setting one up beside it; see
/// `icebreak_core::application::KEYRING_GUIDE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyringTrouble {
    /// No Secret Service answers on the session bus, as on a window manager
    /// set up without GNOME Keyring or KWallet. The store is looked for once,
    /// so one installed since is found by the next start.
    Missing,
    /// One answers but won't open: locked with the prompt dismissed, or
    /// without a default keyring yet.
    Locked,
}

impl std::fmt::Display for KeyringTrouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Missing => {
                "Icebreak keeps your login in the system keyring, and none is running. \
                 Link your account again to keep it in a file, or install a keyring \
                 and restart Icebreak."
            }
            Self::Locked => {
                "The system keyring is locked, so Icebreak can't reach your login. \
                 Unlock it and try again."
            }
        })
    }
}

impl std::error::Error for KeyringTrouble {}

/// What the credential store refused: on Linux a [`KeyringTrouble`] when
/// that's why, otherwise `what`. The store's own words go to the log; they
/// name no secret.
fn refused(error: &keyring::Error, what: &'static str) -> anyhow::Error {
    let trouble = match error {
        keyring::Error::NoDefaultStore => Some(KeyringTrouble::Missing),
        keyring::Error::NoStorageAccess(_) => Some(KeyringTrouble::Locked),
        _ => None,
    };
    match error {
        keyring::Error::NoDefaultStore => match Entry::store_status() {
            Err(why) => tracing::warn!(error = %why, "no OS credential store"),
            Ok(()) => tracing::warn!(%error, "no OS credential store"),
        },
        _ => tracing::warn!(%error, "the OS credential store refused: {what}"),
    }
    match trouble {
        Some(trouble) if cfg!(target_os = "linux") => trouble.into(),
        _ => anyhow!(what),
    }
}

fn named(service: &str, account: &str) -> Result<Entry> {
    Entry::new(service, account)
        .map_err(|error| refused(&error, "could not access the OS credential store"))
}

/// Whether a login could be saved, asked before linking shows a code: one
/// scanned and confirmed starts a session on Discord, which is lost if its
/// login can't be kept. With the test server, `ICEBREAK_DISCORD_TEST_NO_KEYRING`
/// answers as a Linux desktop without a keyring does, until [`keep_in_file`].
pub fn check() -> Result<()> {
    if icebreak_discord_proto::client::test_server().is_some() {
        return match std::env::var_os("ICEBREAK_DISCORD_TEST_NO_KEYRING") {
            Some(set) if !set.is_empty() && !TEST_IN_FILE.load(Ordering::Relaxed) => {
                Err(KeyringTrouble::Missing.into())
            }
            _ => Ok(()),
        };
    }
    if icebreak_model::secrets::installed().is_some() {
        return Ok(());
    }
    match InFile::chosen() {
        Some(file) => file.items().map(drop),
        None => named(SERVICE, INDEX).map(drop),
    }
}

/// [`keep_in_file`] was chosen in a run with the test server, whose logins
/// stay in memory.
static TEST_IN_FILE: AtomicBool = AtomicBool::new(false);

/// Keeps the logins in a file from now on, as the person chose where linking
/// said no keyring is running: `discord-logins.toml` in Icebreak's data
/// folder, which only their user reads. The file being there is the choice,
/// so it holds across restarts, and through a keyring installed since.
pub fn keep_in_file() -> Result<()> {
    if icebreak_discord_proto::client::test_server().is_some() {
        TEST_IN_FILE.store(true, Ordering::Relaxed);
        return Ok(());
    }
    if !cfg!(target_os = "linux") {
        bail!("logins are kept in a file only on Linux");
    }
    let _guard = GUARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let file = InFile(crate::cache::logins_file().context("Icebreak has no data folder")?);
    if file.0.exists() {
        return Ok(());
    }
    file.replace(&HashMap::new())
}

/// Whether the logins are kept in a file, for the settings to say where they
/// are.
pub fn kept_in_file() -> bool {
    if icebreak_discord_proto::client::test_server().is_some() {
        return TEST_IN_FILE.load(Ordering::Relaxed);
    }
    InFile::chosen().is_some()
}

/// The credentials in one TOML file, by name, that only the person's user
/// reads: what a Linux desktop without a keyring keeps them in, once chosen.
struct InFile(PathBuf);

impl InFile {
    /// The file, when the person chose it: it's there.
    fn chosen() -> Option<Self> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let path = crate::cache::logins_file()?;
        path.symlink_metadata().is_ok().then_some(Self(path))
    }

    /// What it holds. A link in its place, or a file others can read, is
    /// refused: something else put it there, or opened it up.
    fn items(&self) -> Result<HashMap<String, String>> {
        let metadata = self
            .0
            .symlink_metadata()
            .context("could not read the file your login is kept in")?;
        if !metadata.is_file() {
            bail!("the file your login is kept in isn't a file");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                bail!(
                    "the file your login is kept in can be read by other users; \
                     make it readable only by you, with chmod 600"
                );
            }
        }
        let text = std::fs::read_to_string(&self.0)
            .context("could not read the file your login is kept in")?;
        if text.trim().is_empty() {
            return Ok(HashMap::new());
        }
        toml::from_str(&text).context("the file your login is kept in is damaged")
    }

    /// Writes `items` in its place whole: a new file, readable by its owner
    /// only as a temporary file is made, moved over the old one.
    fn replace(&self, items: &HashMap<String, String>) -> Result<()> {
        let folder = self.0.parent().context("Icebreak has no data folder")?;
        let mut file = tempfile::NamedTempFile::new_in(folder)
            .context("could not make the file your login is kept in")?;
        let text = toml::to_string_pretty(items)?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.as_file().sync_all())
            .context("could not write the file your login is kept in")?;
        file.persist(&self.0)
            .map_err(|_| anyhow!("could not save the file your login is kept in"))?;
        Ok(())
    }
}

impl Vault for InFile {
    fn read(&self, name: &str) -> Result<Option<String>> {
        Ok(self.items()?.remove(name))
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        let mut items = self.items()?;
        items.insert(name.to_owned(), value.to_owned());
        self.replace(&items)
    }

    fn delete(&self, name: &str) -> Result<()> {
        let mut items = self.items()?;
        match items.remove(name) {
            Some(_) => self.replace(&items),
            None => Ok(()),
        }
    }
}

/// Where the credentials are kept: the OS credential store, or, with the test
/// server, memory, so what a run links lasts while Icebreak runs.
trait Vault {
    fn read(&self, name: &str) -> Result<Option<String>>;
    fn write(&self, name: &str, value: &str) -> Result<()>;
    fn delete(&self, name: &str) -> Result<()>;
}

/// The store the app installed, where the OS has none `keyring` reaches.
struct Installed(&'static dyn icebreak_model::secrets::Secrets);

impl Vault for Installed {
    fn read(&self, name: &str) -> Result<Option<String>> {
        self.0.read(name)
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.0.write(name, value)
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.0.delete(name)
    }
}

mod carried;

/// The OS credential store, under one service name.
struct Os(&'static str);

impl Vault for Os {
    fn read(&self, name: &str) -> Result<Option<String>> {
        match named(self.0, name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(refused(
                &error,
                "could not read the login from the OS credential store",
            )),
        }
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        named(self.0, name)?.set_password(value).map_err(|error| {
            refused(
                &error,
                "could not save the login in the OS credential store",
            )
        })
    }

    fn delete(&self, name: &str) -> Result<()> {
        match named(self.0, name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(refused(
                &error,
                "could not remove the login from the OS credential store",
            )),
        }
    }
}

/// Credentials in memory, for the test server and for tests.
#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl Memory {
    fn items(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Vault for Memory {
    fn read(&self, name: &str) -> Result<Option<String>> {
        Ok(self.items().get(name).cloned())
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.items().insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.items().remove(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
