//! keep-yapfast-file
//!
//! What Yapfast's Windows install left in the person's registry, behind a
//! trait so what the window does with it is plain code that the tests run
//! on any system (`links`, `run_key`) and only the reading and deleting is
//! Windows'. On the other systems there is nothing to find.

/// What the iced window kept of who had `discord:` links before it took them,
/// at `Software\<name>\DiscordProtocol`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Backup {
    /// `HadCommand`: whether the scheme had a command.
    pub had_command: bool,
    /// `PreviousCommand`, with its registry type: `REG_SZ` or
    /// `REG_EXPAND_SZ`.
    pub command: Option<(u32, String)>,
    /// `HadUrlProtocol`: whether the scheme had its `URL Protocol` value.
    pub had_url_protocol: bool,
}

/// The note the old window kept, in the registry.
pub(super) trait Backups {
    /// The note at `key`, when there is one that says whether the scheme had
    /// a command.
    fn backup(&self, key: &str) -> Option<Backup>;
    /// Deletes the note at `key`.
    fn forget(&self, key: &str);
}

/// The system's registry, where it has one.
pub(super) fn system() -> impl Backups + super::run_key::Run {
    #[cfg(windows)]
    return hkcu::Hkcu;
    #[cfg(not(windows))]
    return Absent;
}

/// A system with no registry: nothing the old install left is there.
#[cfg(not(windows))]
struct Absent;

#[cfg(not(windows))]
impl Backups for Absent {
    fn backup(&self, _: &str) -> Option<Backup> {
        None
    }
    fn forget(&self, _: &str) {}
}

#[cfg(not(windows))]
impl super::run_key::Run for Absent {
    fn value(&self, _: &str) -> Option<String> {
        None
    }
    fn approval(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn remove(&self, _: &str) {}
}

#[cfg(windows)]
mod hkcu {
    use windows_registry::{CURRENT_USER, Type};

    use super::{Backup, Backups};
    use crate::legacy::run_key::Run;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    /// The current user's registry.
    pub(super) struct Hkcu;

    impl Backups for Hkcu {
        fn backup(&self, key: &str) -> Option<Backup> {
            let key = CURRENT_USER.open(key).ok()?;
            let had = |name: &str| key.get_string(name).ok().map(|text| text == "1");
            let command = key
                .get_type("PreviousCommand")
                .ok()
                .zip(key.get_string("PreviousCommand").ok())
                .map(|(kind, command)| (u32::from(kind), command));
            Some(Backup {
                had_command: had("HadCommand")?,
                command: command.filter(|(kind, _)| {
                    matches!(Type::from(*kind), Type::String | Type::ExpandString)
                }),
                had_url_protocol: had("HadUrlProtocol").unwrap_or(false),
            })
        }

        fn forget(&self, key: &str) {
            if let Err(error) = CURRENT_USER.remove_tree(key) {
                tracing::debug!(%error, key, "could not delete the old link handlers' note");
            }
        }
    }

    impl Run for Hkcu {
        fn value(&self, name: &str) -> Option<String> {
            CURRENT_USER.open(RUN).ok()?.get_string(name).ok()
        }

        fn approval(&self, name: &str) -> Option<Vec<u8>> {
            CURRENT_USER.open(APPROVED).ok()?.get_bytes(name).ok()
        }

        fn remove(&self, name: &str) {
            for key in [RUN, APPROVED] {
                let removed = CURRENT_USER
                    .options()
                    .read()
                    .write()
                    .open(key)
                    .and_then(|key| key.remove_value(name));
                // A value that was never there needs no removing.
                if let Err(error) = removed
                    && error.code().0 != 0x8007_0002_u32 as i32
                {
                    tracing::debug!(%error, "could not remove the old start at sign-in entry");
                }
            }
        }
    }
}
