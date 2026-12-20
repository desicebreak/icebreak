//! Where Icebreak keeps its data, and the folders it offers to save pictures in.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::Context;

/// Whether this is a phone's operating system, where a program's folders are
/// its sandbox's and the desktop's usual ones don't exist.
const MOBILE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// The folder the platform's shell gave the app, which wins over the usual
/// one: [`set_default_directory`].
static CHOSEN: OnceLock<PathBuf> = OnceLock::new();

/// Makes `directory` where [`default_directory`] says the data goes, before
/// anything asks for it. Android and iOS have no folder `directories` knows:
/// the app's entry point passes the one its platform gives it, such as
/// Android's `filesDir`. Fails with `directory` back when one is set.
pub fn set_default_directory(directory: PathBuf) -> Result<(), PathBuf> {
    CHOSEN.set(directory)
}

/// Where Icebreak keeps its sessions and local settings unless given --data-dir.
/// An install from before the rename has them in the folder the old name gave,
/// which the first start takes over ([`crate::legacy`]).
pub fn default_directory() -> anyhow::Result<PathBuf> {
    data_directory(CHOSEN.get().map(PathBuf::as_path), || {
        directories::ProjectDirs::from("io.github", "icebreak", "Icebreak")
            .map(|dirs| crate::legacy::adopt_directory(dirs.data_local_dir().to_owned()))
    })
}

/// The `chosen` folder, or else the one `usual` finds.
fn data_directory(
    chosen: Option<&Path>,
    usual: impl FnOnce() -> Option<PathBuf>,
) -> anyhow::Result<PathBuf> {
    chosen
        .map(Path::to_owned)
        .or_else(usual)
        .context("could not find an application data directory; pass --data-dir")
}

/// The person's Pictures folder, as the desktop names it: the XDG user
/// directory on Linux, and the known folder on Windows and macOS, which
/// follows a Pictures folder moved to OneDrive. There is none on a phone,
/// where the app can't read it: people pick files through the system.
pub fn pictures_directory() -> Option<PathBuf> {
    pictures(MOBILE, || {
        directories::UserDirs::new()?
            .picture_dir()
            .map(Path::to_path_buf)
    })
}

/// What `usual` finds, unless `mobile`.
fn pictures(mobile: bool, usual: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    if mobile { None } else { usual() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_folder_wins_over_the_usual_one() {
        let usual = || Some(PathBuf::from("/usual"));
        assert_eq!(
            data_directory(Some(Path::new("/files")), usual).unwrap(),
            Path::new("/files")
        );
        assert_eq!(data_directory(None, usual).unwrap(), Path::new("/usual"));
    }

    #[test]
    fn no_folder_at_all_asks_for_data_dir() {
        let error = data_directory(None, || None).unwrap_err();
        assert!(error.to_string().contains("--data-dir"), "{error}");
    }

    #[test]
    fn a_phone_has_no_pictures_folder() {
        let desktop = || Some(PathBuf::from("/home/someone/Pictures"));
        assert_eq!(pictures(true, desktop), None);
        assert_eq!(
            pictures(false, desktop),
            Some(PathBuf::from("/home/someone/Pictures"))
        );
    }
}
