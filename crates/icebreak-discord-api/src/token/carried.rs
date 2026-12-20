//! keep-yapfast-file
//!
//! Logins kept under the name Yapfast used, carried over to Icebreak's.
//!
//! A login saved before the rename is in the OS credential store under the old
//! service name. [`Carried`] reads the new name first and, finding nothing,
//! the old: the login found is written under the new name and removed from the
//! old one, so it moves the first time it is read and the old entry is gone.
//! See `docs/legacy.md`; delete this file when the compatibility ends.

use anyhow::Result;

use super::Vault;

/// A vault that falls back to an older one for what it lacks.
pub(super) struct Carried<New, Old> {
    new: New,
    old: Old,
}

impl<New: Vault, Old: Vault> Carried<New, Old> {
    pub(super) fn new(new: New, old: Old) -> Self {
        Self { new, old }
    }
}

impl<New: Vault, Old: Vault> Vault for Carried<New, Old> {
    fn read(&self, name: &str) -> Result<Option<String>> {
        if let Some(value) = self.new.read(name)? {
            return Ok(Some(value));
        }
        // What the old name can't say, a locked store or a refusal, is no
        // reason to fail: the new name has said there is nothing under it.
        let Ok(Some(value)) = self.old.read(name) else {
            return Ok(None);
        };
        // The old entry goes only once the new one is saved.
        match self.new.write(name, &value) {
            Ok(()) => {
                let _ = self.old.delete(name);
            }
            Err(error) => tracing::warn!(%error, "could not move a login to Icebreak's own entry"),
        }
        Ok(Some(value))
    }

    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.new.write(name, value)
    }

    fn delete(&self, name: &str) -> Result<()> {
        self.new.delete(name)?;
        let _ = self.old.delete(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::Memory;

    fn kept(vault: &Memory, name: &str) -> Option<String> {
        vault.read(name).unwrap()
    }

    #[test]
    fn a_login_under_the_old_name_moves_when_read() {
        let (new, old) = (Memory::default(), Memory::default());
        old.write("discord-accounts", "{\"ids\":[]}").unwrap();
        let carried = Carried::new(new, old);
        assert_eq!(
            carried.read("discord-accounts").unwrap().as_deref(),
            Some("{\"ids\":[]}")
        );
        assert_eq!(
            kept(&carried.new, "discord-accounts").as_deref(),
            Some("{\"ids\":[]}")
        );
        assert_eq!(kept(&carried.old, "discord-accounts"), None);
        assert_eq!(carried.read("discord-cache-key").unwrap(), None);
    }

    #[test]
    fn the_new_name_wins_and_leaves_the_old_alone() {
        let (new, old) = (Memory::default(), Memory::default());
        new.write("a", "new").unwrap();
        old.write("a", "old").unwrap();
        let carried = Carried::new(new, old);
        assert_eq!(carried.read("a").unwrap().as_deref(), Some("new"));
        assert_eq!(kept(&carried.old, "a").as_deref(), Some("old"));
    }

    #[test]
    fn writing_and_forgetting_cover_both_names() {
        let (new, old) = (Memory::default(), Memory::default());
        old.write("a", "old").unwrap();
        let carried = Carried::new(new, old);
        carried.write("a", "fresh").unwrap();
        assert_eq!(kept(&carried.new, "a").as_deref(), Some("fresh"));
        carried.delete("a").unwrap();
        assert_eq!(kept(&carried.new, "a"), None);
        assert_eq!(kept(&carried.old, "a"), None);
    }
}
