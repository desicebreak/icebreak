//! keep-yapfast-file
//!
//! The data folder Yapfast kept, adopted by Icebreak.
//!
//! Icebreak keeps its sessions and settings in a folder named for it. An install
//! from before the rename has them in the folder Yapfast named. The first start
//! moves that folder to the new place when nothing is there yet, which is one
//! rename on the same disk, so it keeps everything: the settings, the caches,
//! the encrypted files, the plugins and their data. If the move can't be made,
//! the old folder is used where it is, so nothing is lost either way.

use std::path::{Path, PathBuf};

/// Where Yapfast kept its data on this system.
pub fn old_directory() -> Option<PathBuf> {
    directories::ProjectDirs::from("io.github", "yapfast", "Yapfast")
        .map(|dirs| dirs.data_local_dir().to_owned())
}

/// The folder to use when none is given: `new`, after the folder Yapfast kept
/// is moved to it if `new` isn't there yet, or the old folder itself when it
/// can't be moved.
pub fn adopt_directory(new: PathBuf) -> PathBuf {
    match old_directory() {
        Some(old) => adopt_from(&old, new),
        None => new,
    }
}

pub(crate) fn adopt_from(old: &Path, new: PathBuf) -> PathBuf {
    if new.exists() || !old.is_dir() || old == new {
        return new;
    }
    if let Some(parent) = new.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(%error, "could not make the data folder's parent; using Yapfast's folder");
        return old.to_owned();
    }
    match std::fs::rename(old, &new) {
        Ok(()) => {
            tracing::info!(from = %old.display(), to = %new.display(), "moved Yapfast's data folder");
            remove_empty_parents(old);
            new
        }
        Err(error) => {
            tracing::warn!(%error, from = %old.display(), "could not move Yapfast's data folder; using it where it is");
            old.to_owned()
        }
    }
}

/// On Windows the old folder sat in `yapfast\Yapfast\data`: the folders around
/// it go once empty. Only ones named for Yapfast, and only if nothing is in them.
fn remove_empty_parents(old: &Path) {
    for folder in old.ancestors().skip(1) {
        let named = folder
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("yapfast"));
        if !named || std::fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_made_under_the_old_name_is_picked_up() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("yapfast");
        std::fs::create_dir_all(old.join("plugins")).unwrap();
        std::fs::write(old.join("layout.json"), "{\"theme\":\"mine\"}").unwrap();
        let new = root.path().join("icebreak");

        assert_eq!(adopt_from(&old, new.clone()), new);
        assert!(!old.exists());
        assert_eq!(
            std::fs::read_to_string(new.join("layout.json")).unwrap(),
            "{\"theme\":\"mine\"}"
        );
        assert!(new.join("plugins").is_dir());
        // The next start finds the new folder and leaves it be.
        assert_eq!(adopt_from(&old, new.clone()), new);
    }

    #[test]
    fn a_folder_that_exists_already_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let (old, new) = (root.path().join("yapfast"), root.path().join("icebreak"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("a"), "old").unwrap();
        std::fs::create_dir_all(&new).unwrap();
        assert_eq!(adopt_from(&old, new.clone()), new);
        assert!(
            old.join("a").is_file(),
            "the old folder is left where it is"
        );
        assert!(!new.join("a").exists());
    }

    #[test]
    fn with_nothing_old_the_new_folder_is_used_and_not_made() {
        let root = tempfile::tempdir().unwrap();
        let new = root.path().join("icebreak");
        assert_eq!(adopt_from(&root.path().join("yapfast"), new.clone()), new);
        assert!(!new.exists());
    }

    #[test]
    fn a_folder_that_can_t_move_is_used_where_it_is() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("yapfast");
        std::fs::create_dir_all(&old).unwrap();
        // A file where the new folder's parent would be makes the move impossible.
        let block = root.path().join("block");
        std::fs::write(&block, "").unwrap();
        assert_eq!(adopt_from(&old, block.join("icebreak")), old);
        assert!(old.is_dir());
    }

    #[test]
    fn the_windows_layout_leaves_no_empty_folders_behind() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("yapfast/Yapfast/data");
        std::fs::create_dir_all(&old).unwrap();
        let new = root.path().join("icebreak/Icebreak/data");
        assert_eq!(adopt_from(&old, new.clone()), new);
        assert!(!root.path().join("yapfast").exists());
        assert!(new.is_dir());
    }
}
