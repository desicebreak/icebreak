//! Which favourite GIFs aren't asked for, as they can't be had: a `.skip` file
//! beside where each would be kept says why, and since when.

use std::{io::Write, path::Path, time::Duration};

use super::media::{gif_file, open_in_folder};

/// Marks a favourite GIF that's gone. What earlier versions marked otherwise
/// was too large for them, and is asked for.
const GONE: u8 = 2;
/// Marks one whose host answers with an error each time.
const REFUSED: u8 = 3;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Remembers for a week that there's no favourite GIF at `url`, or nothing
/// that shows.
pub fn gif_is_gone(url: &str) {
    mark(url, GONE);
}

/// Remembers for a day that the host refuses the favourite GIF at `url`.
pub fn gif_is_refused(url: &str) {
    mark(url, REFUSED);
}

fn mark(url: &str, why: u8) {
    if let Some(file) = gif_file(url) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        if let Ok(mut marker) = open_in_folder(&options, &file.with_extension("skip")) {
            let _ = marker.write_all(&[why]);
        }
    }
}

/// Whether the favourite GIF at `url` couldn't be had lately. It's asked for
/// again after a while: a host that was down answers as if it were gone.
pub fn gif_is_left_out(url: &str) -> bool {
    gif_file(url).is_some_and(|file| left_out(&file.with_extension("skip")))
}

/// Whether the favourite GIF at `url` couldn't be had when it was last asked
/// for, however long ago.
pub fn gif_was_missing(url: &str) -> bool {
    gif_file(url).is_some_and(|file| lasts(&file.with_extension("skip")).is_some())
}

/// How long what `marker` says holds.
pub(super) fn lasts(marker: &Path) -> Option<Duration> {
    match std::fs::read(marker).ok()?.as_slice() {
        [GONE, ..] => Some(7 * DAY),
        [REFUSED, ..] => Some(DAY),
        _ => None,
    }
}

pub(super) fn left_out(marker: &Path) -> bool {
    let Some(lasts) = lasts(marker) else {
        return false;
    };
    marker
        .metadata()
        .and_then(|marker| marker.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < lasts))
}
