//! Where files that have no path of their own wait to be uploaded: a picked
//! document the platform gives as a handle (Android's Storage Access
//! Framework has no paths), and a picture pasted from the clipboard. The
//! core stages and sends files by path, so each is copied here once, as a
//! stream, and goes on by the copy's path. A file the picker did give a path
//! is never copied. The folder is the window's: it goes with the window.

use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use rune::FileHandle;

#[derive(Default)]
pub struct Staging {
    folder: OnceLock<Result<tempfile::TempDir, String>>,
    count: AtomicU64,
}

impl Staging {
    /// The local path of `handle`: its own when it has one, else a copy in
    /// the folder, named as the handle is. Blocks while the copy is made.
    pub fn path_of(&self, handle: &FileHandle) -> io::Result<PathBuf> {
        if let Some(path) = handle.path() {
            return Ok(path.to_owned());
        }
        let target = self.target(handle.name())?;
        let mut reader = handle.reader()?;
        let mut file = std::fs::File::create(&target)?;
        io::copy(&mut reader, &mut file)?;
        Ok(target)
    }

    /// A copy of what `handle` holds, of at most `limit` bytes, with the
    /// bytes it took. What another app shared is copied even when it names a
    /// path, so a path it chose is never read as ours.
    pub fn copy_within(&self, handle: &FileHandle, limit: u64) -> io::Result<(PathBuf, u64)> {
        let target = self.target(handle.name())?;
        let mut reader = handle.reader()?.take(limit.saturating_add(1));
        let mut file = std::fs::File::create(&target)?;
        let copied = io::copy(&mut reader, &mut file);
        match copied {
            Ok(bytes) if bytes <= limit => Ok((target, bytes)),
            other => {
                drop(file);
                if let Err(error) = std::fs::remove_file(&target) {
                    tracing::debug!(%error, "could not remove a file that was left out");
                }
                Err(other.err().unwrap_or_else(|| {
                    io::Error::new(io::ErrorKind::FileTooLarge, "the file is too big")
                }))
            }
        }
    }

    /// `bytes` saved as `name` in the folder, which a pasted picture is.
    pub fn save(&self, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        let target = self.target(name)?;
        std::fs::write(&target, bytes)?;
        Ok(target)
    }

    /// Where to write a file named `name` before it goes to its handle.
    pub fn hold(&self, name: &str) -> io::Result<PathBuf> {
        self.target(name)
    }

    /// A file name no other in the folder has.
    pub fn unique_name(&self) -> String {
        format!("save-{}", self.count.fetch_add(1, Ordering::Relaxed))
    }

    /// A new file's path: a folder of its own for each, so two files of one
    /// name don't meet.
    fn target(&self, name: &str) -> io::Result<PathBuf> {
        let root = self.root()?;
        let folder = root.join(self.count.fetch_add(1, Ordering::Relaxed).to_string());
        std::fs::create_dir_all(&folder)?;
        Ok(folder.join(safe_name(name)))
    }

    fn root(&self) -> io::Result<&Path> {
        self.folder
            .get_or_init(|| {
                tempfile::Builder::new()
                    .prefix("icebreak-staged-")
                    .tempdir()
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .map(tempfile::TempDir::path)
            .map_err(|error| io::Error::other(error.clone()))
    }
}

/// The most bytes a file's name keeps, under what file systems take.
const NAME_BYTES: usize = 180;

/// A file name that stays in its folder: a document provider's name, or one
/// another app shared, may hold separators, control characters or ones that
/// turn its text around, and may be empty or longer than a file system takes.
pub fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." {
        return "file".to_owned();
    }
    if name.len() <= NAME_BYTES {
        return name.to_owned();
    }
    // Cut before the extension, which says what the file is.
    let extension = name
        .rfind('.')
        .map(|at| &name[at..])
        .filter(|extension| extension.len() <= 16)
        .unwrap_or_default();
    let mut end = NAME_BYTES - extension.len();
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", &name[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_with_a_path_is_not_copied() {
        let staging = Staging::default();
        let handle = FileHandle::from_path("/some/where/photo.png");
        assert_eq!(
            staging.path_of(&handle).unwrap(),
            Path::new("/some/where/photo.png")
        );
        assert!(staging.folder.get().is_none(), "no folder was made");
    }

    #[test]
    fn a_handle_without_a_path_is_copied_under_its_name() {
        let staging = Staging::default();
        let first = FileHandle::from_bytes("notes.txt", b"one".to_vec());
        let second = FileHandle::from_bytes("notes.txt", b"two".to_vec());
        let one = staging.path_of(&first).unwrap();
        let two = staging.path_of(&second).unwrap();
        assert_ne!(one, two);
        assert_eq!(one.file_name().unwrap(), "notes.txt");
        assert_eq!(std::fs::read(one).unwrap(), b"one");
        assert_eq!(std::fs::read(two).unwrap(), b"two");
    }

    #[test]
    fn a_name_cannot_leave_the_folder() {
        let staging = Staging::default();
        let handle = FileHandle::from_bytes("../../etc/passwd", b"x".to_vec());
        let path = staging.path_of(&handle).unwrap();
        assert_eq!(path.file_name().unwrap(), "passwd");
        assert!(path.starts_with(staging.root().unwrap()));
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name(".."), "file");
    }

    #[test]
    fn a_name_is_cut_and_cleaned() {
        assert_eq!(safe_name("a\u{202e}gpj.exe\n"), "agpj.exe");
        let long = format!("{}.png", "é".repeat(400));
        let cut = safe_name(&long);
        assert!(cut.len() <= NAME_BYTES && cut.ends_with(".png"), "{cut}");
    }

    #[test]
    fn a_file_over_the_limit_is_not_kept() {
        let staging = Staging::default();
        let handle = FileHandle::from_bytes("big.bin", vec![0; 11]);
        assert!(staging.copy_within(&handle, 10).is_err());
        let (path, bytes) = staging.copy_within(&handle, 11).unwrap();
        assert_eq!((std::fs::metadata(path).unwrap().len(), bytes), (11, 11));
    }

    #[test]
    fn saved_bytes_keep_their_name() {
        let staging = Staging::default();
        let path = staging.save("image.gif", b"GIF89a").unwrap();
        assert_eq!(path.file_name().unwrap(), "image.gif");
        assert_eq!(std::fs::read(path).unwrap(), b"GIF89a");
    }
}
