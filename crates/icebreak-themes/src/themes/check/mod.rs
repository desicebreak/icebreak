//! Whether a theme may be applied, installed or listed, and what it costs.
//!
//! The same checks run everywhere a theme comes in: `icebreak theme check
//! <folder>`, `--theme-dev`, an install from a repository and the
//! marketplace's CI, so an author sees at home what review would refuse.
//! Nothing here decodes more than it has to to know a file is what it says:
//! a font's tables are parsed, a picture's header is read and its pixels
//! decoded under limits, an SVG is read as XML and refused if it could run or
//! reach anything.

use std::collections::BTreeMap;

use std::fmt::Write as _;

use std::path::{Path, PathBuf};

pub mod art;

pub mod budget;

pub mod plain;

use super::layout::BUBBLE_PADDING;

use super::package::{Mode, Package, Paint, READABLE, Resolved, TEXT_ON, follows};

use super::{MANIFEST, media};

mod check_more;
mod crowded;
mod unreadable_layout;

pub use check_more::*;
pub use crowded::*;
pub use unreadable_layout::*;

/// The largest font file.
pub const MAX_FONT_BYTES: u64 = 4 << 20;

/// The largest picture: previews and icons.
pub const MAX_IMAGE_BYTES: u64 = 2 << 20;

/// The largest picture, in pixels on either side.
pub const MAX_IMAGE_SIDE: u32 = 3840;

/// The most a whole theme may hold, `theme.toml` and licence included.
pub const MAX_THEME_BYTES: u64 = 24 << 20;

/// The largest `theme.toml`.
pub const MAX_MANIFEST_BYTES: u64 = 256 << 10;

/// Licence files a theme's folder may hold, one of which a listed theme
/// needs.
pub const LICENCE_FILES: [&str; 6] = [
    "LICENSE",
    "LICENSE.txt",
    "LICENSE.md",
    "LICENCE",
    "LICENCE.txt",
    "OFL.txt",
];

/// A built-in theme's colour as ARGB, by the theme's id and the colour's
/// name in [`COLOURS`](super::package::COLOURS): what a theme's own colours
/// are checked over.
pub fn base_colour(base: &str, token: &str) -> Option<u32> {
    crate::theme::find(base)?
        .theme
        .by_token(token)
        .map(crate::theme::Colour::argb)
}

/// How strict to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strictness {
    /// Applying or installing: what would break the window or reach outside
    /// the theme.
    Install,
    /// Listing in the marketplace: also a licence, a GitHub source, a
    /// description and a preview, which review reads.
    Marketplace,
}

/// A theme's files, read: `theme.toml` and every file it names, by their
/// path inside the folder.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub manifest: String,
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    /// The licence file the folder holds, if any, and its text.
    pub licence: Option<(PathBuf, Vec<u8>)>,
}

impl Files {
    /// Reads a theme's folder: `theme.toml`, the files it names and a licence
    /// file, refusing anything too large before reading it.
    pub fn read(folder: &Path) -> Result<Self, String> {
        let manifest_path = folder.join(MANIFEST);
        let size = std::fs::metadata(&manifest_path)
            .map_err(|_| format!("{} has no {MANIFEST}", folder.display()))?
            .len();
        if size > MAX_MANIFEST_BYTES {
            return Err(format!("{MANIFEST} is at most 256 KiB"));
        }
        let manifest = std::fs::read_to_string(&manifest_path)
            .map_err(|error| format!("{MANIFEST} couldn't be read: {error}"))?;
        let mut files = BTreeMap::new();
        if let Ok(package) = Package::parse(&manifest) {
            let mut total = size;
            let root = std::fs::canonicalize(folder).ok();
            for relative in package.files() {
                let path = folder.join(&relative);
                // A link could name a file outside the folder, as the file
                // itself or as a folder on the way to it; a theme's files are
                // its own.
                let metadata = match std::fs::symlink_metadata(&path) {
                    Ok(metadata) => metadata,
                    Err(_) => continue,
                };
                if !metadata.is_file() || !within(root.as_deref(), &path) {
                    continue;
                }
                total += metadata.len();
                if metadata.len() > MAX_FONT_BYTES.max(MAX_IMAGE_BYTES) || total > MAX_THEME_BYTES {
                    return Err(format!(
                        "{} is too large: a theme holds at most 24 MiB, a font 4 MiB and a picture 2 MiB",
                        super::theme_path(&relative)
                    ));
                }
                let bytes = std::fs::read(&path).map_err(|error| {
                    format!("{} couldn't be read: {error}", super::theme_path(&relative))
                })?;
                files.insert(relative, bytes);
            }
        }
        let licence = LICENCE_FILES
            .iter()
            .map(PathBuf::from)
            .find(|name| {
                std::fs::symlink_metadata(folder.join(name))
                    .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 1 << 20)
            })
            .and_then(|name| Some((name.clone(), std::fs::read(folder.join(&name)).ok()?)));
        Ok(Files {
            manifest,
            files,
            licence,
        })
    }

    /// Bytes on disk the theme takes.
    pub fn bytes(&self) -> u64 {
        self.manifest.len() as u64
            + self
                .files
                .values()
                .map(|bytes| bytes.len() as u64)
                .sum::<u64>()
    }
}

/// Whether `path` is inside `root` (already canonical) once every link on
/// the way is followed.
pub(crate) fn within(root: Option<&Path>, path: &Path) -> bool {
    match (root, std::fs::canonicalize(path)) {
        (Some(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

/// What a check found.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Why the theme can't be used; empty when it can.
    pub errors: Vec<String>,
    /// What review would ask about, or what a person should know.
    pub warnings: Vec<String>,
    /// What this Icebreak ignored.
    pub notes: Vec<String>,
    pub package: Option<Package>,
    pub cost: Cost,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.errors.is_empty()
    }

    /// The first reason it can't be used, as one [`super::sentence`]: an
    /// error can quote the theme's own words, which must not reach a screen
    /// as more lines, turned around or as long as the theme likes.
    pub fn reason(&self) -> Option<String> {
        self.errors.first().map(|error| super::sentence(error))
    }

    /// What `icebreak theme check` prints.
    pub fn text(&self) -> String {
        let mut out = String::new();
        if let Some(package) = &self.package {
            let _ = writeln!(
                out,
                "{} {} ({}), {}",
                package.name,
                package.version,
                package.id,
                package
                    .modes()
                    .iter()
                    .map(|mode| mode.name())
                    .collect::<Vec<_>>()
                    .join(" and ")
            );
        }
        for error in &self.errors {
            let _ = writeln!(out, "error: {}", super::sentence(error));
        }
        for warning in &self.warnings {
            let _ = writeln!(out, "warning: {}", super::shown(warning));
        }
        for note in &self.notes {
            let _ = writeln!(out, "note: {}", super::shown(note));
        }
        let _ = writeln!(out, "cost: {}", self.cost.text());
        out.push_str(if self.passed() {
            "passed\n"
        } else {
            "failed\n"
        });
        out
    }
}

/// What a theme costs to run, measured from what it holds: shown before it's
/// installed, and against the Performance setting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cost {
    /// Bytes its fonts keep in memory once applied.
    pub memory: u64,
    /// Declared animations, and how many of them stay still in Balanced.
    pub animations: usize,
    pub heavy: usize,
    /// The most redraws a second its animations ask for in Full.
    pub redraws: u32,
    pub effects: usize,
    pub fonts: usize,
    /// Pictures and textures on surfaces, overlays over the window, and
    /// particle sets.
    pub layers: usize,
    pub overlays: usize,
    pub particles: usize,
    /// Sound files and replaced icons.
    pub sounds: usize,
    pub icons: usize,
    /// What its layout changes, as a short phrase such as `layout: irc, rail
    /// top`; it costs no more than the stock window.
    pub looks: Vec<String>,
    /// About how much of a processor core its always-on motion keeps busy
    /// while nobody touches the window, in Full and in Balanced, at most in
    /// one variant: see [`budget`].
    pub idle: f32,
    pub idle_balanced: f32,
}

impl Cost {
    /// As the marketplace and the review show it: `~1.2 MB memory · 2
    /// animations (1 heavy) · up to 60 redraws a second`.
    pub fn text(&self) -> String {
        let mut parts = vec![if self.memory == 0 {
            "no extra memory".to_owned()
        } else {
            format!("~{:.1} MB memory", self.memory as f64 / 1_000_000.0)
        }];
        if self.fonts > 0 {
            parts.push(format!(
                "{} font{}",
                self.fonts,
                if self.fonts == 1 { "" } else { "s" }
            ));
        }
        match (self.animations, self.heavy) {
            (0, _) => parts.push("still".to_owned()),
            (count, 0) => parts.push(format!(
                "{count} animation{}",
                if count == 1 { "" } else { "s" }
            )),
            (count, heavy) => parts.push(format!(
                "{count} animation{} ({heavy} heavy)",
                if count == 1 { "" } else { "s" }
            )),
        }
        let plural = |count: usize, one: &str, many: &str| {
            format!("{count} {}", if count == 1 { one } else { many })
        };
        if self.layers > 0 {
            parts.push(plural(self.layers, "art layer", "art layers"));
        }
        if self.overlays > 0 {
            parts.push(plural(self.overlays, "overlay", "overlays"));
        }
        if self.particles > 0 {
            parts.push(plural(self.particles, "particle set", "particle sets"));
        }
        if self.redraws > 0 {
            parts.push(format!("up to {} redraws a second", self.redraws));
        }
        if self.idle >= 0.01 {
            parts.push(format!(
                "~{:.2} {} idle ({:.2} in Balanced){}",
                self.idle,
                if self.idle < 1.005 { "core" } else { "cores" },
                self.idle_balanced,
                if self.idle > 1.0 {
                    ", more than the window can draw"
                } else {
                    ""
                }
            ));
        }
        if self.effects > 0 {
            parts.push(format!(
                "{} text effect{}",
                self.effects,
                if self.effects == 1 { "" } else { "s" }
            ));
        }
        if self.sounds > 0 {
            parts.push(format!(
                "{} sound{}",
                self.sounds,
                if self.sounds == 1 { "" } else { "s" }
            ));
        }
        if self.icons > 0 {
            parts.push(format!(
                "{} icon{}",
                self.icons,
                if self.icons == 1 { "" } else { "s" }
            ));
        }
        parts.extend(self.looks.iter().cloned());
        parts.join(" · ")
    }

    fn of(resolved: &[Resolved], files: &Files, sound_seconds: &BTreeMap<PathBuf, f32>) -> Cost {
        let mut fonts: Vec<&Path> = Vec::new();
        let mut cost = Cost::default();
        let mut art_memory = 0;
        let mut media: Vec<&Path> = Vec::new();
        for variant in resolved {
            // A sound is held decoded, 48 kHz stereo 16-bit, once; an icon as
            // its file, and drawn at the size it shows.
            for file in variant
                .sounds
                .values()
                .flat_map(|choice| choice.files.iter())
            {
                if !media.contains(&file.as_path()) {
                    media.push(file);
                    cost.sounds += 1;
                    cost.memory += sound_seconds
                        .get(file)
                        .map_or(0, |seconds| (seconds * 48_000.0 * 4.0) as u64);
                }
            }
            for icon in variant.icons.values() {
                if !media.contains(&icon.file.as_path()) {
                    media.push(&icon.file);
                    cost.icons += 1;
                    cost.memory += files
                        .files
                        .get(&icon.file)
                        .map_or(0, |bytes| bytes.len() as u64);
                }
            }
            for font in variant.fonts() {
                if !fonts.contains(&font) {
                    fonts.push(font);
                    // A font is held whole once registered, as its file.
                    cost.memory += files.files.get(font).map_or(0, |bytes| bytes.len() as u64);
                }
            }
            cost.animations = cost.animations.max(variant.animations.len());
            cost.heavy = cost.heavy.max(
                variant
                    .animations
                    .iter()
                    .filter(|animation| animation.heavy)
                    .count(),
            );
            cost.effects = cost.effects.max(variant.effects.len());
            // Art: its pictures decoded, and what of it moves.
            let art = &variant.art;
            let (moving, heavy) = art.moving();
            cost.animations = cost.animations.max(variant.animations.len() + moving);
            cost.heavy = cost.heavy.max(
                variant
                    .animations
                    .iter()
                    .filter(|animation| animation.heavy)
                    .count()
                    + heavy,
            );
            if moving > 0 {
                cost.redraws = cost.redraws.max(60);
            }
            art_memory = art_memory.max(art::memory(variant, files));
            let (idle, balanced) = budget::idle(&budget::pieces(variant));
            cost.idle = cost.idle.max(idle);
            cost.idle_balanced = cost.idle_balanced.max(balanced);
            cost.layers = cost.layers.max(art.surfaces.values().map(Vec::len).sum());
            cost.overlays = cost.overlays.max(art.overlays.len());
            cost.particles = cost.particles.max(art.particles.len());
            for animation in &variant.animations {
                let rate = super::motion::frame_rate(animation, super::Performance::Full);
                cost.redraws = cost.redraws.max(rate);
            }
        }
        cost.fonts = fonts.len();
        cost.memory += art_memory;
        for variant in resolved {
            for look in looks(variant).iter().map(|look| super::shown(look)) {
                if !cost.looks.contains(&look) {
                    cost.looks.push(look);
                }
            }
        }
        cost
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lists_summary;
