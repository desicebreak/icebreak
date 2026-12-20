//! keep-yapfast-file
//!
//! Matrix logins kept under Yapfast's name in the OS credential store, moved to
//! Icebreak's when the session is loaded, as the Discord ones are
//! (`icebreak_discord_proto::legacy`).

use keyring::Entry;

/// The service name the logins were kept under.
const OLD_SERVICE: &str = "io.github.yapfast.Yapfast";

/// Which kind of value an entry holds, which decides how it is read and written.
#[derive(Clone, Copy)]
pub enum Kind {
    Secret,
    Password,
}

/// Moves `account`'s entry from the old service name to `service`, unless one
/// is there already. What can't be read or written is left where it is.
pub fn carry(service: &str, account: &str, kind: Kind) {
    let (Ok(new), Ok(old)) = (
        Entry::new(service, account),
        Entry::new(OLD_SERVICE, account),
    ) else {
        return;
    };
    let moved = match kind {
        Kind::Secret => match (new.get_secret(), old.get_secret()) {
            (Err(keyring::Error::NoEntry), Ok(secret)) => new.set_secret(&secret).is_ok(),
            _ => false,
        },
        Kind::Password => match (new.get_password(), old.get_password()) {
            (Err(keyring::Error::NoEntry), Ok(password)) => new.set_password(&password).is_ok(),
            _ => false,
        },
    };
    if moved {
        let _ = old.delete_credential();
    }
}
