//! Themes from GitHub, and the marketplace's catalog of them.
//!
//! A theme is installed from one commit of a public GitHub repository: the
//! address a person pastes is read into a [`Repository`], the commit its
//! branch or tag is at is asked for once and becomes the pin, and the archive
//! GitHub serves for that commit is read into the theme's files by
//! [`unpack`], under the same limits a local folder is read with and more of
//! its own. The marketplace lists what [`CATALOG_URL`] names: each theme at a
//! commit, with the [`super::install::digest`] of its files, so what installs
//! is what was listed.
//!
//! Nothing here touches the network. The desktop app fetches the addresses
//! these name, hands the bytes back, and runs the same checks an install from
//! a folder runs before anything is kept.

use std::collections::BTreeMap;

use std::io::Read as _;

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use super::MANIFEST;

use super::check::{self, Files, LICENCE_FILES, MAX_FONT_BYTES, MAX_IMAGE_BYTES, MAX_THEME_BYTES};

use super::install::digest;

mod listing;

pub use listing::*;

/// Where the marketplace's catalog is read from: `catalog.toml` in the
/// marketplace repository (<https://github.com/desicebreak/marketplace>), which a theme's author asks to be
/// listed in with a pull request (its CONTRIBUTING.md says how).
pub const CATALOG_URL: &str =
    "https://raw.githubusercontent.com/desicebreak/marketplace/main/catalog.toml";

/// The catalog version this Icebreak reads. A later one is refused whole, as
/// its entries may mean something this build doesn't know.
pub const CATALOG_VERSION: u64 = 1;

/// The largest catalog.
pub const MAX_CATALOG_BYTES: u64 = 1 << 20;

/// The largest archive downloaded for a theme, compressed.
pub const MAX_ARCHIVE_BYTES: u64 = 64 << 20;

/// The most an archive may unpack to, all of it read, so a small download
/// can't unpack without end.
pub const MAX_UNPACKED_BYTES: u64 = 128 << 20;

/// The most entries an archive may hold.
pub const MAX_ARCHIVE_ENTRIES: usize = 4096;

/// The most files a theme from GitHub may name.
pub const MAX_THEME_FILES: usize = 256;

/// The largest preview picture the marketplace downloads.
pub const MAX_PREVIEW_BYTES: u64 = MAX_IMAGE_BYTES;

/// A public GitHub repository, and the folder and branch, tag or commit of it
/// a theme is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub owner: String,
    pub name: String,
    /// A branch, tag or commit; `None` for the repository's default branch.
    pub reference: Option<String>,
    /// The folder `theme.toml` is in, `/`-separated; empty for the root.
    pub path: String,
}

impl Repository {
    /// Reads `https://github.com/<owner>/<name>`, perhaps with `.git` or a
    /// trailing `/`, or `.../tree/<ref>/<folder>` as GitHub's own links to a
    /// folder are. A ref with a `/` in it can't be told from its folder in
    /// such a link, so the first part is the ref.
    pub fn parse(address: &str) -> Result<Self, String> {
        let not_one = || {
            "Themes come from public GitHub repositories, as https://github.com/<owner>/<repository>; that address isn't one".to_owned()
        };
        let rest = address
            .trim()
            .strip_prefix("https://github.com/")
            .ok_or_else(not_one)?;
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let mut parts = rest.trim_end_matches('/').split('/');
        let owner = parts
            .next()
            .filter(|part| name_part(part))
            .ok_or_else(not_one)?;
        let name = parts
            .next()
            .map(|part| part.strip_suffix(".git").unwrap_or(part))
            .filter(|part| name_part(part))
            .ok_or_else(not_one)?;
        let (mut reference, mut path) = (None, Vec::new());
        match parts.next() {
            None => {}
            Some("tree") => {
                let named = parts
                    .next()
                    .filter(|part| ref_part(part))
                    .ok_or_else(not_one)?;
                reference = Some(named.to_owned());
                for part in parts {
                    if !folder_part(part) {
                        return Err(not_one());
                    }
                    path.push(part);
                }
            }
            Some(_) => return Err(not_one()),
        }
        Ok(Repository {
            owner: owner.to_owned(),
            name: name.to_owned(),
            reference,
            path: path.join("/"),
        })
    }

    /// The repository's address, as the lock file and the review name it.
    pub fn source(&self) -> String {
        format!("https://github.com/{}/{}", self.owner, self.name)
    }

    /// The address that answers with the commit the ref is at, as 40 hex
    /// digits (GitHub's API, asked with `Accept: application/vnd.github.sha`).
    pub fn commit_url(&self) -> String {
        format!(
            "https://api.github.com/repos/{}/{}/commits/{}",
            self.owner,
            self.name,
            self.reference.as_deref().unwrap_or("HEAD")
        )
    }

    /// The archive of the repository at a commit.
    pub fn archive_url(&self, commit: &str) -> String {
        format!(
            "https://codeload.github.com/{}/{}/tar.gz/{commit}",
            self.owner, self.name
        )
    }
}

fn name_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn ref_part(part: &str) -> bool {
    name_part(part) && !part.starts_with('-')
}

fn folder_part(part: &str) -> bool {
    name_part(part)
}

/// Whether text is a full commit hash: 40 lowercase hex digits.
pub fn is_commit(text: &str) -> bool {
    is_hex(text, 40)
}

/// Whether text is a SHA-256 digest: 64 lowercase hex digits.
pub fn is_digest(text: &str) -> bool {
    is_hex(text, 64)
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The commit GitHub's API answered with, checked.
pub fn read_commit(body: &[u8]) -> Result<String, String> {
    let text = String::from_utf8_lossy(body).trim().to_ascii_lowercase();
    if is_commit(&text) {
        Ok(text)
    } else {
        Err("GitHub didn't say which commit that is".into())
    }
}

/// Reads the theme in `folder` of a repository's `.tar.gz` archive, as GitHub
/// serves one: every entry under one top folder, named after the repository
/// and commit, which is left out.
///
/// An entry whose path is absolute or climbs out with `..` refuses the whole
/// archive. Links and anything else that isn't a file or a folder are left
/// out, as a theme's files are its own. Of what's in `folder`, the same
/// files a local folder's reading keeps are kept, `theme.toml`, the files it
/// names and a licence, under the same size limits.
pub fn unpack(archive: &[u8], folder: &str) -> Result<Files, String> {
    let folder: PathBuf = folder.split('/').filter(|part| !part.is_empty()).collect();
    // First `theme.toml` alone, for what it names; then only those files and
    // a licence are kept, so the rest of a repository is never held.
    let mut manifest = BTreeMap::new();
    let mut too_large: Vec<PathBuf> = Vec::new();
    walk(
        archive,
        &folder,
        |relative| relative == Path::new(MANIFEST),
        &mut manifest,
        &mut too_large,
    )?;
    let named: std::collections::HashSet<PathBuf> = manifest
        .get(Path::new(MANIFEST))
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|text| super::Package::parse(text).ok())
        .map(|package| {
            package
                .files()
                .into_iter()
                .take(MAX_THEME_FILES + 1)
                .map(|relative| relative.components().collect())
                .collect()
        })
        .unwrap_or_default();
    let mut kept = BTreeMap::new();
    too_large.clear();
    walk(
        archive,
        &folder,
        |relative| {
            relative == Path::new(MANIFEST)
                || named.contains(relative)
                || LICENCE_FILES.iter().any(|name| relative == Path::new(name))
        },
        &mut kept,
        &mut too_large,
    )?;
    files_of(kept, &too_large)
}

/// Reads the archive's files under the theme's folder that `wanted` takes,
/// by their path there, under the archive's limits; the names of those too
/// large to keep go in `too_large`, so naming one says so.
fn walk(
    archive: &[u8],
    folder: &Path,
    wanted: impl Fn(&Path) -> bool,
    kept: &mut BTreeMap<PathBuf, Vec<u8>>,
    too_large: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let broken = |error: std::io::Error| format!("The theme's archive couldn't be read: {error}");
    let decoder = flate2::read::GzDecoder::new(archive).take(MAX_UNPACKED_BYTES + 1);
    let mut tar = tar::Archive::new(decoder);
    let (mut entries, mut unpacked) = (0usize, 0u64);
    for entry in tar.entries().map_err(broken)? {
        let mut entry = entry.map_err(broken)?;
        entries += 1;
        if entries > MAX_ARCHIVE_ENTRIES {
            return Err(format!(
                "The repository holds more than {MAX_ARCHIVE_ENTRIES} files; a theme's should hold only the theme"
            ));
        }
        // The entry's size, as a PAX record may give it, not the header's.
        let size = entry.size();
        unpacked = unpacked.saturating_add(size);
        if unpacked > MAX_UNPACKED_BYTES {
            return Err(
                "The repository is too large to be a theme's: it unpacks to more than 128 MiB"
                    .into(),
            );
        }
        let raw = entry.path().map_err(broken)?.into_owned();
        let inside = inside_path(&raw)?;
        let kind = entry.header().entry_type();
        if !kind.is_file() {
            continue;
        }
        // GitHub's top folder, then the theme's own.
        let Some(relative) = inside
            .components()
            .skip(1)
            .collect::<PathBuf>()
            .strip_prefix(folder)
            .ok()
            .map(Path::to_path_buf)
        else {
            continue;
        };
        if relative.as_os_str().is_empty() || !wanted(&relative) {
            continue;
        }
        let limit = if relative == Path::new(MANIFEST) {
            check::MAX_MANIFEST_BYTES
        } else {
            MAX_FONT_BYTES.max(MAX_IMAGE_BYTES).max(1 << 20)
        };
        if size > limit {
            too_large.push(relative);
            continue;
        }
        let mut bytes = Vec::with_capacity(size as usize);
        (&mut entry)
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(broken)?;
        if bytes.len() as u64 > limit {
            too_large.push(relative);
            continue;
        }
        kept.insert(relative, bytes);
    }
    Ok(())
}

/// A path in an archive, as the folders and name under its root; refused if
/// it's absolute or climbs out.
fn inside_path(raw: &Path) -> Result<PathBuf, String> {
    let mut inside = PathBuf::new();
    for part in raw.components() {
        match part {
            Component::Normal(name) => inside.push(name),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "The theme's archive names {}, outside itself, so nothing in it was kept",
                    raw.display()
                ));
            }
        }
    }
    Ok(inside)
}

/// The theme's files from what its folder holds, as [`Files::read`] keeps
/// them from a folder on disk.
fn files_of(mut kept: BTreeMap<PathBuf, Vec<u8>>, too_large: &[PathBuf]) -> Result<Files, String> {
    if too_large.iter().any(|path| path == Path::new(MANIFEST)) {
        return Err(format!("{MANIFEST} is at most 256 KiB"));
    }
    let manifest = kept
        .remove(Path::new(MANIFEST))
        .ok_or_else(|| format!("That repository has no {MANIFEST} where the theme should be"))?;
    let manifest = String::from_utf8(manifest).map_err(|_| format!("{MANIFEST} isn't text"))?;
    let mut files = BTreeMap::new();
    if let Ok(package) = super::Package::parse(&manifest) {
        let mut total = manifest.len() as u64;
        let named = package.files();
        if named.len() > MAX_THEME_FILES {
            return Err(format!(
                "The theme names {} files; a theme from GitHub holds at most {MAX_THEME_FILES}",
                named.len()
            ));
        }
        for relative in named {
            let relative: PathBuf = relative.components().collect();
            if too_large.contains(&relative) {
                return Err(format!(
                    "{} is too large: a theme holds at most 24 MiB, a font 4 MiB and a picture 2 MiB",
                    super::theme_path(&relative)
                ));
            }
            let Some(bytes) = kept.remove(&relative) else {
                continue;
            };
            total += bytes.len() as u64;
            if total > MAX_THEME_BYTES {
                return Err("The theme is too large: a theme holds at most 24 MiB".into());
            }
            files.insert(relative, bytes);
        }
    }
    let licence = LICENCE_FILES.iter().map(PathBuf::from).find_map(|name| {
        let bytes = kept.remove(&name)?;
        (bytes.len() <= 1 << 20).then_some((name, bytes))
    });
    Ok(Files {
        manifest,
        files,
        licence,
    })
}

/// Whether the files are the ones a listing pinned.
pub fn verify(files: &Files, sha256: &str) -> Result<(), String> {
    if digest(files) == sha256 {
        Ok(())
    } else {
        Err(
            "The theme's files aren't the ones the marketplace listed, so it wasn't installed"
                .into(),
        )
    }
}

/// The marketplace's catalog: what it lists, and what it left out and why.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub themes: Vec<Listing>,
    /// Entries left out, each as a sentence naming it.
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests;
