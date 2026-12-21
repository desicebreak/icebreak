//! Values saved but not written yet, by settings file. The write waits so a
//! slider's drag is one write, and in that time the file is out of date: an
//! edit read from it lost the one before it. The settings form writes here
//! (`icebreak-plugins-ui`), and the store reads a plugin's settings through it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use serde_json::Value as Json;

static PENDING: LazyLock<Mutex<BTreeMap<PathBuf, Json>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

/// Keeps `json` as the values of the settings file at `path` until they are
/// written.
pub fn hold(path: &Path, json: Json) {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(path.to_owned(), json);
}

/// What was saved for the settings file at `path` and isn't in it yet: the
/// values that win over the file's.
pub fn pending(path: &Path) -> Option<Json> {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(path)
        .cloned()
}

/// The file at `path` now holds `json`: readers go back to the file, unless a
/// newer save came.
pub fn written(path: &Path, json: &Json) {
    let mut held = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    if held.get(path) == Some(json) {
        held.remove(path);
    }
}
