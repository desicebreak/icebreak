//! Binary media cache directories beside `discord.db`:
//! - `discord-pictures/`: public CDN avatars, banners, icons, emoji, stickers.
//! - `discord-previews/`: encrypted media-proxy previews of attachments/links.
//! - `discord-gifs/`: favourite GIF thumbnails.
//! - `discord-gif-home/`: trending GIF home thumbnails.
//! - `discord-videos/`: active playback scratch files.

use std::{
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};

pub(crate) use super::media_io::open_in_folder;
pub(super) use super::media_io::{prune, prune_files, touch_if_stale, write_bytes, write_with};
use super::{current_key, current_login, dir, hash, sealed};

/// Where on Discord's CDN the pictures Icebreak keeps live.
const PICTURE_PATHS: [&str; 11] = [
    "/assets/",
    "/app-assets/",
    "/app-icons/",
    "/avatars/",
    "/banners/",
    "/embed/avatars/",
    "/guilds/",
    "/icons/",
    "/media/v1/collectibles-shop/",
    "/emojis/",
    "/stickers/",
];
/// The most the kept pictures take; the least lately shown go first. An
/// account in many servers has thousands of emoji and stickers, all kept for
/// the pickers beside every avatar seen.
pub(super) const PICTURES_SIZE: u64 = (if crate::media_policy::PHONE {
    128
} else {
    1024
}) * 1024
    * 1024;
/// The most the kept previews take; the least lately shown go first.
pub(super) const PREVIEWS_SIZE: u64 =
    (if crate::media_policy::PHONE { 256 } else { 768 }) * 1024 * 1024;
/// The most the favourite GIFs' thumbnails take; the least lately shown go
/// first. A desktop has room for every one. A start fetches ahead no further
/// than [`prune`] brings them down to, so it doesn't fetch again what pruning
/// just let go.
pub(super) const GIFS_SIZE: u64 = (if crate::media_policy::PHONE {
    256
} else {
    4096
}) * 1024
    * 1024;
/// Downloads larger than this aren't kept, such as a file being saved.
const LARGEST_PICTURE: usize = 8 * 1024 * 1024;

pub(super) fn pictures() -> Option<PathBuf> {
    Some(dir()?.join("discord-pictures"))
}

pub(super) fn previews() -> Option<PathBuf> {
    Some(dir()?.join("discord-previews"))
}

pub(super) fn gifs() -> Option<PathBuf> {
    Some(dir()?.join("discord-gifs"))
}

pub(super) fn gif_home() -> Option<PathBuf> {
    Some(dir()?.join("discord-gif-home"))
}

/// Where a video downloads while it plays, on disk rather than in memory,
/// as the temporary directory may be. The file goes when playing stops. The
/// folder is made here, readable only by its owner, as the player would
/// make it readable by all.
pub fn videos() -> Option<PathBuf> {
    let folder = dir()?.join("discord-videos");
    private_folder(&folder).ok()?;
    Some(folder)
}

/// Makes `folder` and those above it that are missing, each readable only
/// by its owner, as what they keep came from the account: a folder made
/// with the usual umask would let every user of the computer read it.
pub(super) fn private_folder(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// How many pictures this login has kept, for telling a start that has never
/// shown one from one whose cache was filled before.
pub fn pictures_kept() -> usize {
    pictures().map(|folder| kept_in(&folder)).unwrap_or(0)
}

fn kept_in(folder: &Path) -> usize {
    std::fs::read_dir(folder)
        .map(|entries| entries.filter_map(Result::ok).count())
        .unwrap_or(0)
}

fn gif_file(url: &str) -> Option<PathBuf> {
    Some(gifs()?.join(hash(url)))
}

/// The thumbnail kept of the favourite GIF whose picture is at `url`.
pub fn kept_gif(url: &str) -> Option<PathBuf> {
    let file = gif_file(url)?;
    let metadata = std::fs::metadata(&file)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    touch_if_stale(&file, Some(&metadata));
    Some(file)
}

/// Whether a thumbnail is kept of the favourite GIF whose picture is at `url`,
/// without counting as showing it.
pub fn has_gif(url: &str) -> bool {
    gif_file(url).is_some_and(|file| file.is_file())
}

/// Marks a favourite GIF that's gone. What earlier versions marked otherwise
/// was too large for them, and is asked for.
const GONE: u8 = 2;

/// Remembers that there's no favourite GIF at `url`, or nothing that shows.
pub fn gif_is_gone(url: &str) {
    if let Some(file) = gif_file(url) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        if let Ok(mut marker) = open_in_folder(&options, &file.with_extension("skip")) {
            let _ = marker.write_all(&[GONE]);
        }
    }
}

/// How long a favourite GIF that was gone isn't asked for.
const GONE_FOR: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 60 * 60);

/// Whether [`gif_is_gone`] said so of the favourite GIF at `url` lately: a
/// host that was down answers as if it were gone.
pub fn gif_was_gone(url: &str) -> bool {
    gif_file(url).is_some_and(|file| gone_marker(&file.with_extension("skip")))
}

pub(super) fn gone_marker(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|marker| marker.first() == Some(&GONE))
        && path
            .metadata()
            .and_then(|marker| marker.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age < GONE_FOR))
}

/// Lets go of the thumbnail of the favourite GIF at `url`, which doesn't show.
pub fn forget_gif(url: &str) {
    if let Some(file) = gif_file(url) {
        let _ = std::fs::remove_file(file);
    }
}

/// How many more bytes a start may fetch ahead into `discord-gifs/`.
pub fn gif_room() -> u64 {
    let Some(directory) = gifs() else { return 0 };
    let mut used = 0;
    for_each_file(&directory, |file| {
        used += std::fs::metadata(file).map_or(0, |metadata| metadata.len());
    });
    (GIFS_SIZE / 4 * 3).saturating_sub(used)
}

pub(super) fn for_each_file(directory: &Path, mut each: impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        each(&entry.path());
    }
}

pub(super) fn is_gif_download(file: &Path) -> bool {
    file.extension()
        .is_some_and(|extension| extension == "download")
}

/// The home's picture kept for the GIF at `url`, which a tile reads.
pub fn kept_gif_home(url: &str) -> Option<PathBuf> {
    let file = gif_home()?.join(hash(url));
    file.is_file().then_some(file)
}

/// Keeps the home's picture at `url`, downloaded to `from`, as it came, for
/// its tile to animate from.
pub fn keep_gif_home(url: &str, from: &Path) -> Option<PathBuf> {
    let file = gif_home()?.join(hash(url));
    if let Some(parent) = file.parent() {
        private_folder(parent).ok()?;
    }
    match std::fs::rename(from, &file) {
        Ok(()) => Some(file),
        Err(error) => {
            tracing::warn!(%error, "could not keep one of the home's GIFs");
            None
        }
    }
}

/// Keeps the home's pictures of exactly the GIFs at `urls`.
pub fn retain_gif_home(urls: &[String]) {
    if let Some(directory) = gif_home() {
        retain_gifs_in(&directory, urls);
    }
}

/// Keeps thumbnails of no GIFs but the favourites at `urls`.
pub fn retain_gif_thumbnails(urls: &[String]) {
    if let Some(directory) = gifs() {
        retain_gifs_in(&directory, urls);
    }
}

pub(super) fn retain_gifs_in(directory: &Path, urls: &[String]) {
    let keep: std::collections::HashSet<PathBuf> =
        urls.iter().map(|url| directory.join(hash(url))).collect();
    for_each_file(directory, |file| {
        if !keep.contains(&file.with_extension("")) && !is_gif_download(file) {
            let _ = std::fs::remove_file(file);
        }
    });
}

/// A new file to download the picture at `url` into, before it becomes the
/// favourite's thumbnail or makes one.
pub fn gif_download(url: &str) -> Option<(PathBuf, std::fs::File)> {
    static DOWNLOADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let number = DOWNLOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file = gif_file(url)?.with_extension(format!("{number}.download"));
    private_folder(file.parent()?).ok()?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let opened = options.open(&file).ok()?;
    Some((file, opened))
}

/// Keeps `thumbnail` as the favourite's at `url`.
pub fn keep_gif(url: &str, thumbnail: KeptGif<'_>) -> Option<PathBuf> {
    let file = gif_file(url)?;
    let kept = match thumbnail {
        KeptGif::File(from) => std::fs::rename(from, &file).map_err(anyhow::Error::from),
        KeptGif::Bytes(data) => write_bytes(&file, data),
    };
    match kept {
        Ok(()) => {
            let _ = std::fs::remove_file(file.with_extension("skip"));
            Some(file)
        }
        Err(error) => {
            tracing::warn!(%error, "could not keep a favourite GIF's thumbnail");
            None
        }
    }
}

/// A favourite GIF's thumbnail to keep.
pub enum KeptGif<'a> {
    File(&'a Path),
    Bytes(&'a [u8]),
}

pub(crate) fn picture_file(url: &str) -> Option<KeptPicture> {
    let (host, path) = url.split_once("://")?.1.split_once('/')?;
    let proxied = host == "media.discordapp.net"
        || host.starts_with("images-ext-") && host.ends_with(".discordapp.net")
        || icebreak_discord_proto::client::test_server()
            .is_some_and(|server| url.starts_with(server));
    let public = PICTURE_PATHS
        .iter()
        .any(|kept| path.starts_with(&kept[1..]));
    let name = hash(&unsigned(url));
    if public {
        Some(KeptPicture::Plain(pictures()?.join(name)))
    } else if proxied {
        Some(KeptPicture::Sealed(previews()?.join(name)))
    } else {
        None
    }
}

/// Whether the picture at `url` is kept on disk, without reading it.
pub fn picture_is_kept(url: &str) -> bool {
    picture_file(url).is_some_and(|kept| kept.file().is_file())
}

/// A picture kept on disk: plain, or encrypted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeptPicture {
    Plain(PathBuf),
    Sealed(PathBuf),
}

impl KeptPicture {
    pub(super) fn file(&self) -> &Path {
        match self {
            Self::Plain(file) | Self::Sealed(file) => file,
        }
    }

    /// How long the picture is, without its encryption.
    pub fn length(&self) -> Option<u64> {
        let size = std::fs::metadata(self.file()).ok()?.len();
        match self {
            Self::Plain(_) => Some(size),
            Self::Sealed(_) => sealed::length(size),
        }
    }

    /// The picture, read as it's needed, from wherever it seeks.
    pub fn open(&self) -> std::io::Result<KeptReader> {
        Ok(match self {
            Self::Plain(file) => KeptReader::Plain(std::fs::File::open(file)?),
            Self::Sealed(file) => KeptReader::Sealed(open_sealed_file(file)?),
        })
    }

    fn read(&self, limit: Option<usize>) -> std::io::Result<(Vec<u8>, Option<std::fs::Metadata>)> {
        let too_large = || std::io::Error::from(std::io::ErrorKind::InvalidData);
        match self {
            Self::Plain(file) => {
                let mut opened = std::fs::File::open(file)?;
                let metadata = opened.metadata().ok();
                let len = metadata.as_ref().map(|meta| meta.len());
                if let (Some(limit), Some(len)) = (limit, len)
                    && len > limit as u64
                {
                    return Err(too_large());
                }
                let mut data = Vec::with_capacity(len.unwrap_or(0) as usize);
                #[expect(
                    clippy::verbose_file_reads,
                    reason = "reuses the opened handle to read metadata and enforce the size limit in one open"
                )]
                opened.read_to_end(&mut data)?;
                Ok((data, metadata))
            }
            Self::Sealed(file) => {
                let mut opening = open_sealed_file(file)?;
                let len = opening.length();
                if limit.is_some_and(|limit| len > limit as u64) {
                    return Err(too_large());
                }
                let metadata = opening.inner().metadata().ok();
                let mut data = Vec::with_capacity(len as usize);
                opening.read_to_end(&mut data)?;
                Ok((data, metadata))
            }
        }
    }

    fn write(&self, data: &[u8]) -> anyhow::Result<()> {
        match self {
            Self::Plain(file) => {
                let folder = file
                    .parent()
                    .ok_or_else(|| std::io::Error::other("missing picture directory"))?;
                private_folder(folder)?;
                let mut partial = tempfile::NamedTempFile::new_in(folder)?;
                partial.write_all(data)?;
                #[cfg(not(windows))]
                partial.persist(file)?;
                #[cfg(windows)]
                {
                    let path = partial.into_temp_path().keep()?;
                    if let Err(error) = std::fs::rename(&path, file) {
                        let _ = std::fs::remove_file(path);
                        return Err(error.into());
                    }
                }
                Ok(())
            }
            Self::Sealed(file) => write_sealed_file(file, data),
        }
    }
}

fn open_sealed_file(file: &Path) -> std::io::Result<sealed::Opening<std::fs::File>> {
    let denied = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    let (Some(key), Some(login)) = (current_key(), current_login()) else {
        return Err(denied());
    };
    let (owner, opening) = sealed::open(file, &key)?;
    if owner != login {
        return Err(denied());
    }
    Ok(opening)
}

fn write_sealed_file(file: &Path, data: &[u8]) -> anyhow::Result<()> {
    let (Some(key), Some(login)) = (current_key(), current_login()) else {
        return Ok(());
    };
    write_with(file, |writer| {
        let mut sealing = sealed::seal(writer, &key, &login)?;
        sealing.write_all(data)?;
        sealing.finish()?;
        Ok(())
    })
}

/// A kept picture as it's read.
pub enum KeptReader {
    Plain(std::fs::File),
    Sealed(sealed::Opening<std::fs::File>),
}

impl KeptReader {
    /// How long the picture is, without its encryption.
    pub fn length(&self) -> Option<u64> {
        match self {
            Self::Plain(file) => file.metadata().ok().map(|kept| kept.len()),
            Self::Sealed(opening) => Some(opening.length()),
        }
    }

    fn metadata(&self) -> Option<std::fs::Metadata> {
        match self {
            Self::Plain(file) => file.metadata().ok(),
            Self::Sealed(opening) => opening.inner().metadata().ok(),
        }
    }
}

impl Read for KeptReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(file) => file.read(out),
            Self::Sealed(opening) => opening.read(out),
        }
    }
}

impl Seek for KeptReader {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Plain(file) => file.seek(to),
            Self::Sealed(opening) => opening.seek(to),
        }
    }
}

fn unsigned(url: &str) -> String {
    let Some((address, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            !["ex=", "is=", "hm="]
                .iter()
                .any(|signed| pair.starts_with(signed))
        })
        .collect();
    if kept.is_empty() {
        address.to_owned()
    } else {
        format!("{address}?{}", kept.join("&"))
    }
}

/// Opens a picture for decoding on a blocking worker, checking the
/// length on the open file before allocating or mapping anything.
pub fn open_picture(url: &str, limit: usize) -> Option<KeptReader> {
    let kept = picture_file(url)?;
    let reader = kept.open().ok()?;
    let metadata = reader.metadata();
    let length = match &reader {
        KeptReader::Plain(_) => metadata.as_ref().map(std::fs::Metadata::len),
        KeptReader::Sealed(opening) => Some(opening.length()),
    }?;
    if length > limit as u64 {
        return None;
    }
    touch_if_stale(kept.file(), metadata.as_ref());
    Some(reader)
}

/// Reads a previously resolved [`KeptPicture`] up to `limit` bytes, touching
/// its modification time only if stale.
pub(crate) async fn read_kept(kept: KeptPicture, limit: usize) -> Option<Vec<u8>> {
    tokio::task::spawn_blocking(move || {
        let (data, metadata) = kept.read(Some(limit)).ok()?;
        touch_if_stale(kept.file(), metadata.as_ref());
        Some(data)
    })
    .await
    .ok()?
}

/// The picture at `url`, if it was kept.
#[cfg(test)]
pub(crate) async fn picture(url: &str) -> Option<Vec<u8>> {
    let kept = picture_file(url)?;
    tokio::task::spawn_blocking(move || {
        let (data, metadata) = kept.read(None).ok()?;
        touch_if_stale(kept.file(), metadata.as_ref());
        Some(data)
    })
    .await
    .ok()?
}

/// The picture at `url` as it's kept, if it is.
pub fn kept_picture(url: &str) -> Option<KeptPicture> {
    picture_file(url).filter(|kept| kept.file().is_file())
}

fn write_kept(kept: &KeptPicture, data: &[u8]) -> anyhow::Result<()> {
    let written = kept.write(data);
    if written.is_ok() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static PUBLIC: AtomicU64 = AtomicU64::new(0);
        static PRIVATE: AtomicU64 = AtomicU64::new(0);
        let (counter, limit) = match kept {
            KeptPicture::Plain(_) => (&PUBLIC, PICTURES_SIZE),
            KeptPicture::Sealed(_) => (&PRIVATE, PREVIEWS_SIZE),
        };
        // Avoid a directory walk per write during a long session.
        let step = limit / 8;
        let bytes = data.len() as u64;
        let before = counter.fetch_add(bytes, Ordering::Relaxed);
        if before % step + bytes >= step
            && let Some(folder) = kept.file().parent()
        {
            prune_files(folder, limit, usize::MAX, true);
        }
    }
    written
}

/// Keeps `data` at a previously resolved [`KeptPicture`] on a detached
/// blocking worker so callers don't wait on temp-file write, rename, or prune.
pub(crate) fn keep_at_detached(kept: KeptPicture, data: &[u8]) {
    if data.len() > LARGEST_PICTURE {
        return;
    }
    let data = data.to_vec();
    tokio::task::spawn_blocking(move || {
        if let Err(error) = write_kept(&kept, &data) {
            tracing::warn!(%error, "could not keep a Discord picture");
        }
    });
}

/// Keeps the picture downloaded from `url`, if it's one Icebreak keeps, and
/// gives it back; none only when keeping it panicked.
#[cfg(test)]
pub(crate) async fn keep_picture(url: &str, data: Vec<u8>) -> Option<Vec<u8>> {
    let kept = picture_file(url).filter(|_| data.len() <= LARGEST_PICTURE);
    let Some(kept) = kept else {
        return Some(data);
    };
    let (data, written) = tokio::task::spawn_blocking(move || {
        let written = write_kept(&kept, &data);
        (data, written)
    })
    .await
    .ok()?;
    if let Err(error) = written {
        tracing::warn!(%error, "could not keep a Discord picture");
    }
    Some(data)
}

impl icebreak_model::kept::KeptFile for KeptPicture {
    fn file(&self) -> &Path {
        Self::file(self)
    }

    fn length(&self) -> Option<u64> {
        Self::length(self)
    }

    fn open(&self) -> std::io::Result<Box<dyn icebreak_model::kept::KeptRead>> {
        Ok(Box::new(Self::open(self)?))
    }
}

impl icebreak_model::kept::KeptRead for KeptReader {
    fn length(&self) -> Option<u64> {
        Self::length(self)
    }
}
