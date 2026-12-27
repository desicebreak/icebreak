//! Where packed pictures wait to be drawn: a file of Icebreak's own that has no
//! name, so it goes with the process, mapped into memory. The system keeps what
//! fits in its file cache and drops the rest as it needs the room, where memory
//! of the process's own would have to be swapped out.

use std::{
    fs::File,
    io,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

/// How much one file holds. A file goes once every picture in it has.
const LENGTH: usize = 8 * 1024 * 1024;

static SHELF: Mutex<Option<Shelf>> = Mutex::new(None);

struct Shelf {
    folder: PathBuf,
    filling: Option<Filling>,
}

struct Filling {
    file: File,
    map: Arc<memmap2::Mmap>,
    used: usize,
}

/// Some bytes on the shelf.
pub(super) struct Shelved {
    map: Arc<memmap2::Mmap>,
    start: usize,
    length: usize,
}

impl AsRef<[u8]> for Shelved {
    fn as_ref(&self) -> &[u8] {
        &self.map[self.start..self.start + self.length]
    }
}

/// Keeps packed pictures in files under `folder` from now on.
pub fn shelve_in(folder: &Path) {
    *SHELF.lock().unwrap_or_else(PoisonError::into_inner) = Some(Shelf {
        folder: folder.to_owned(),
        filling: None,
    });
}

/// Puts `data` on the shelf; none without one, or when the disk is full.
pub(super) fn put(data: &[u8]) -> Option<Shelved> {
    let mut shelf = SHELF.lock().unwrap_or_else(PoisonError::into_inner);
    let shelved = shelf.as_mut()?.put(data);
    shelved
        .inspect_err(|error| tracing::debug!(%error, "a packed picture stays in memory"))
        .ok()
}

impl Shelf {
    fn put(&mut self, data: &[u8]) -> io::Result<Shelved> {
        if data.len() > LENGTH {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
        let filling = match self.filling.take() {
            Some(filling) if filling.used + data.len() <= LENGTH => self.filling.insert(filling),
            _ => self.filling.insert(Filling::new(&self.folder)?),
        };
        let start = filling.used;
        // Written, not copied into the mapping: a full disk is an error here,
        // and would end the process there.
        filling.file.write_all_at(data, start as u64)?;
        filling.used += data.len();
        Ok(Shelved {
            map: filling.map.clone(),
            start,
            length: data.len(),
        })
    }
}

impl Filling {
    fn new(folder: &Path) -> io::Result<Self> {
        let file = tempfile::tempfile_in(folder)?;
        file.set_len(LENGTH as u64)?;
        // SAFETY: the file has no name, so only this process has it. It never
        // gets shorter, and what a `Shelved` covers is never written again.
        let map = Arc::new(unsafe { memmap2::Mmap::map(&file) }?);
        Ok(Self { file, map, used: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_shelved_reads_the_same_and_its_file_goes_with_it() {
        let folder = tempfile::tempdir().unwrap();
        let mut shelf = Shelf {
            folder: folder.path().to_owned(),
            filling: None,
        };
        let data = |n: u8| vec![n; LENGTH / 3];
        let shelved: Vec<Shelved> = (0..7).map(|n| shelf.put(&data(n)).unwrap()).collect();
        for (n, shelved) in (0..).zip(&shelved) {
            assert!(shelved.as_ref() == data(n));
        }
        // Three to a file.
        assert!(Arc::ptr_eq(&shelved[0].map, &shelved[2].map));
        assert!(!Arc::ptr_eq(&shelved[2].map, &shelved[3].map));
        let first = Arc::downgrade(&shelved[0].map);
        drop(shelved);
        assert!(first.upgrade().is_none());
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        assert!(shelf.put(&vec![0; LENGTH + 1]).is_err());
    }
}
