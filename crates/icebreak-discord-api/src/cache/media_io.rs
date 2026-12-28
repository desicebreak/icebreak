use std::{
    io::Write,
    path::Path,
    time::{Duration, SystemTime},
};

use super::media::private_folder;

/// Only update a cached file's modification time once it's at least an hour
/// old, so cache hits don't pay an extra write-open + `futimens` syscall.
const TOUCH_AFTER: Duration = Duration::from_secs(60 * 60);

pub(super) fn touch(file: &Path) {
    if let Ok(kept) = std::fs::File::options().write(true).open(file) {
        let _ = kept.set_modified(SystemTime::now());
    }
}

pub(super) fn touch_if_stale(file: &Path, metadata: Option<&std::fs::Metadata>) {
    let stale = metadata
        .and_then(|meta| meta.modified().ok())
        .is_none_or(|modified| modified.elapsed().is_ok_and(|age| age >= TOUCH_AFTER));
    if stale {
        touch(file);
    }
}

/// Deletes the least lately used files until those left take under three
/// quarters of `size` and number under three quarters of `count`, once
/// they pass either.
pub(in crate::cache) fn prune(directory: &Path, size: u64, count: usize) {
    prune_files(directory, size, count, false);
}

pub(in crate::cache) fn prune_files(directory: &Path, size: u64, count: usize, writing: bool) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut kept: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if writing && path.extension().is_some_and(|ext| ext == "partial") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            Some((metadata.modified().ok()?, metadata.len(), path))
        })
        .collect();
    let mut total: u64 = kept.iter().map(|(_, length, _)| length).sum();
    let mut left = kept.len();
    if total <= size && left <= count {
        return;
    }
    kept.sort();
    for (_, length, path) in kept {
        if total <= size / 4 * 3 && left <= count.saturating_mul(3) / 4 {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= length;
            left -= 1;
        }
    }
}

pub(in crate::cache) fn write_bytes(file: &Path, data: &[u8]) -> anyhow::Result<()> {
    write_with(file, |writer| Ok(writer.write_all(data)?))
}

/// Writes `file` whole or not at all: `fill` writes a file of its own beside
/// it, which then takes its name. Two writers of the same picture at once
/// each have theirs, and the later one's stays.
pub(super) fn write_with(
    file: &Path,
    fill: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let folder = file
        .parent()
        .ok_or_else(|| std::io::Error::other("a kept file has no folder"))?;
    let mut builder = tempfile::Builder::new();
    // Pruning while writing leaves files that end this way.
    builder.suffix(".partial");
    let partial = match builder.tempfile_in(folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            private_folder(folder)?;
            builder.tempfile_in(folder)
        }
        made => made,
    }?;
    let (partial, path) = partial.into_parts();
    let mut writer = std::io::BufWriter::new(partial);
    fill(&mut writer)?;
    writer.flush()?;
    drop(writer);
    let path = path.keep()?;
    if let Err(error) = std::fs::rename(&path, file) {
        let _ = std::fs::remove_file(path);
        return Err(error.into());
    }
    Ok(())
}

/// Opens `file` with `options`, making its folder first if it's gone.
pub(crate) fn open_in_folder(
    options: &std::fs::OpenOptions,
    file: &Path,
) -> std::io::Result<std::fs::File> {
    match options.open(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(folder) = file.parent() {
                private_folder(folder)?;
            }
            options.open(file)
        }
        opened => opened,
    }
}
