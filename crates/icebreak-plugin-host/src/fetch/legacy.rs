//! keep-yapfast-file
//!
//! A plugin's repository written for Yapfast names its manifest with the old
//! product name. Until its author renames the file, it is read as the new one.
//! See `docs/legacy.md`; delete this file and its three callers to end that.

use std::path::Path;

use super::{MANIFEST_CAP, MANIFEST_FILE, git::Snapshot};

/// The manifest of the plugin in `folder` of `snapshot`: its current file, or
/// the old name's.
pub(super) fn manifest(snapshot: &Snapshot, folder: &Path) -> anyhow::Result<Option<Vec<u8>>> {
    match snapshot.file(&folder.join(MANIFEST_FILE), MANIFEST_CAP)? {
        Some(text) => Ok(Some(text)),
        None => snapshot.file(
            &folder.join(icebreak_plugin_api::legacy::MANIFEST_FILE),
            MANIFEST_CAP,
        ),
    }
}
