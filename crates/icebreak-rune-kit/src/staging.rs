//! Where files that have no path of their own wait to be uploaded: a picked
//! document the platform gives as a handle (Android's Storage Access
//! Framework has no paths), and a picture pasted from the clipboard. The
//! core stages and sends files by path, so each is copied here once, as a
//! stream, and goes on by the copy's path. A file the picker did give a path
//! is never copied. The folder is the window's: it goes with the window.

use std::{
    io,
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

/// A file name that stays in its folder: a document provider's name may hold
/// separators, and may be empty.
fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    if name.is_empty() || name == "." || name == ".." {
        "file".to_owned()
    } else {
        name.to_owned()
    }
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
    fn saved_bytes_keep_their_name() {
        let staging = Staging::default();
        let path = staging.save("image.gif", b"GIF89a").unwrap();
        assert_eq!(path.file_name().unwrap(), "image.gif");
        assert_eq!(std::fs::read(path).unwrap(), b"GIF89a");
    }
}
