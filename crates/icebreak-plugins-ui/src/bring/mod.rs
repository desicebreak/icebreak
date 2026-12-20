//! Bringing plugins over from another client, the way a browser imports
//! bookmarks: Vencord, Equicord, their desktop apps (Vesktop, Equibop) and
//! BetterDiscord keep which plugins are on, and each one's settings, in files
//! on this computer. This reads them, says which of them the marketplace has a
//! port of, and turns a client's saved settings into a port's.
//!
//! **Nothing here runs on its own.** Nothing looks at another client's folder
//! until the person asks ("Look for clients", or a folder they chose), every
//! read is read-only, nothing leaves the computer and nothing read is kept:
//! what [`look`] returns lives as long as the screen that asked for it.
//!
//! The formats, from the clients' own source:
//!
//! - Vencord: `DATA_DIR/settings/settings.json`, where `DATA_DIR` is the
//!   folder beside Discord's own (`app.getPath("userData")/../Vencord`,
//!   `src/main/utils/constants.ts`). Plugins are `plugins.<Name>`, an object
//!   with `enabled` and the plugin's settings by key, flat
//!   (`src/api/Settings.ts`).
//! - Equicord: the same file under `../Equicord` (its `constants.ts`).
//! - Vesktop and Equibop: Vencord's file in their own data folder,
//!   `userData/settings/settings.json` (`VENCORD_SETTINGS_FILE` in their
//!   `src/main/constants.ts`), `userData` being `vesktop` or `equibop`.
//! - BetterDiscord: `~/.config/BetterDiscord` on Linux (`XDG_CONFIG_HOME`
//!   first), the folder beside Discord's elsewhere
//!   (`src/electron/main/modules/betterdiscord.ts`). `plugins/*.plugin.js`
//!   are the plugins, named by the `@name` in their `/** */` header
//!   (`src/common/utils/jsdoc.ts`, `addonmanager.ts`: the id is the name, or
//!   the file's name); `data/<channel>/plugins.json` says which are on, by
//!   that id (`stores/json.ts`, `stores/config.ts`), one file per Discord
//!   release channel; `plugins/<Name>.config.json` is a plugin's own data,
//!   by the key it saved it under (`BdApi.Data.save(name, key, data)`).

use std::collections::{BTreeMap, BTreeSet};

use std::fmt::Write as _;

use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json};

mod brought;
mod spec;

pub use brought::*;
pub use spec::*;

/// Which kind of client a plugin's state comes from: what its names and its
/// settings are written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    Vencord,
    Equicord,
    BetterDiscord,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Vencord => "Vencord",
            Family::Equicord => "Equicord",
            Family::BetterDiscord => "BetterDiscord",
        }
    }

    /// The family a catalog's `ported_from` `mod` names, or `None` for an
    /// original that isn't a client's plugin (a library, another app).
    pub fn of_mod(name: &str) -> Option<Family> {
        match key(name).as_str() {
            "vencord" => Some(Family::Vencord),
            "equicord" => Some(Family::Equicord),
            "betterdiscord" | "bd" => Some(Family::BetterDiscord),
            _ => None,
        }
    }
}

/// The folders and the system this is looking from. Built from the process's
/// environment by [`Env::current`], and by hand in tests, so no test reads a
/// real client's folder.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub home: Option<PathBuf>,
    /// `XDG_CONFIG_HOME`, when set.
    pub xdg_config: Option<PathBuf>,
    /// `%APPDATA%`, on Windows.
    pub appdata: Option<PathBuf>,
    pub os: Os,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Os {
    #[default]
    Linux,
    Windows,
    Mac,
}

impl Env {
    pub fn current() -> Env {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        };
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        Env {
            home: var(if os == Os::Windows {
                "USERPROFILE"
            } else {
                "HOME"
            })
            .or_else(|| var("HOME")),
            xdg_config: var("XDG_CONFIG_HOME"),
            appdata: var("APPDATA"),
            os,
        }
    }

    /// Where Electron apps keep their folders: `~/.config` (or
    /// `XDG_CONFIG_HOME`), `%APPDATA%`, `~/Library/Application Support`.
    fn config(&self) -> Option<PathBuf> {
        match self.os {
            Os::Linux => self
                .xdg_config
                .clone()
                .or_else(|| Some(self.home.as_ref()?.join(".config"))),
            Os::Windows => self
                .appdata
                .clone()
                .or_else(|| Some(self.home.as_ref()?.join("AppData").join("Roaming"))),
            Os::Mac => Some(self.home.as_ref()?.join("Library/Application Support")),
        }
    }
}

/// How a client lays its files out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// A folder holding `settings/settings.json`.
    Vencord,
    /// A folder holding `plugins/` and `data/`.
    BetterDiscord,
}

/// A folder a client keeps its plugins in, which may or may not exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// What the person calls it: `Vesktop`, `Vencord (Flatpak)`.
    pub client: String,
    pub family: Family,
    pub layout: Layout,
    pub folder: PathBuf,
}

/// Every folder a client could keep its plugins in on this system, in the
/// order they're offered. Nothing is read: [`look`] checks them.
pub fn places(env: &Env) -> Vec<Place> {
    let mut out = Vec::new();
    let place = |client: &str, family, layout, folder: PathBuf| Place {
        client: client.to_owned(),
        family,
        layout,
        folder,
    };
    if let Some(config) = env.config() {
        out.push(place(
            "Vencord",
            Family::Vencord,
            Layout::Vencord,
            config.join("Vencord"),
        ));
        out.push(place(
            "Equicord",
            Family::Equicord,
            Layout::Vencord,
            config.join("Equicord"),
        ));
        out.push(place(
            "Vesktop",
            Family::Vencord,
            Layout::Vencord,
            config.join("vesktop"),
        ));
        out.push(place(
            "Equibop",
            Family::Equicord,
            Layout::Vencord,
            config.join("equibop"),
        ));
        out.push(place(
            "BetterDiscord",
            Family::BetterDiscord,
            Layout::BetterDiscord,
            config.join("BetterDiscord"),
        ));
    }
    // Flatpak keeps each app's config under its own folder.
    if env.os == Os::Linux
        && let Some(home) = &env.home
    {
        let apps = home.join(".var/app");
        let discord = apps.join("com.discordapp.Discord/config");
        out.push(place(
            "Vencord (Flatpak Discord)",
            Family::Vencord,
            Layout::Vencord,
            discord.join("Vencord"),
        ));
        out.push(place(
            "Equicord (Flatpak Discord)",
            Family::Equicord,
            Layout::Vencord,
            discord.join("Equicord"),
        ));
        out.push(place(
            "BetterDiscord (Flatpak Discord)",
            Family::BetterDiscord,
            Layout::BetterDiscord,
            discord.join("BetterDiscord"),
        ));
        out.push(place(
            "Vesktop (Flatpak)",
            Family::Vencord,
            Layout::Vencord,
            apps.join("dev.vencord.Vesktop/config/vesktop"),
        ));
    }
    out
}

/// One plugin as another client has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Their {
    /// The name the client keys it by.
    pub name: String,
    /// On there.
    pub enabled: bool,
    /// Its saved settings, as that client wrote them: an object.
    pub settings: Json,
}

/// A client found, and its plugins.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub client: String,
    pub family: Family,
    pub folder: PathBuf,
    /// Its plugins, by name.
    pub plugins: Vec<Their>,
    /// Plugins the client keeps for itself (its APIs, its settings page),
    /// left out of `plugins`.
    pub internal: usize,
}

impl Found {
    pub fn enabled(&self) -> usize {
        self.plugins.iter().filter(|plugin| plugin.enabled).count()
    }
}

/// The largest settings file read, so a stray huge file can't hang the page.
const MOST_BYTES: u64 = 16 << 20;

/// How much of a BetterDiscord plugin is read for its header.
const HEADER_BYTES: usize = 16 << 10;

/// Looks in every [`places`] folder, and returns the clients found there with
/// their plugins. A folder with no client's files is left out; one whose files
/// can't be read is left out too, and said in the log.
pub fn look(env: &Env) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for place in places(env) {
        match read_place(&place) {
            Ok(Some(client)) => {
                // Two names for one folder (a symlink): once is enough.
                if !found
                    .iter()
                    .any(|other| same_file(&other.folder, &client.folder))
                {
                    found.push(client);
                }
            }
            Ok(None) => {}
            Err(error) => {
                tracing::info!(client = %place.client, %error, "a client's plugins couldn't be read");
            }
        }
    }
    found
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Reads one place: `None` when no client's files are there.
pub fn read_place(place: &Place) -> Result<Option<Found>, String> {
    match place.layout {
        Layout::Vencord => {
            let file = place.folder.join("settings").join("settings.json");
            if !file.is_file() {
                return Ok(None);
            }
            let text = read_text(&file)?;
            let (plugins, internal) = read_vencord(&text)?;
            Ok(Some(Found {
                client: place.client.clone(),
                family: place.family,
                folder: place.folder.clone(),
                plugins,
                internal,
            }))
        }
        Layout::BetterDiscord => {
            if !place.folder.join("plugins").is_dir() {
                return Ok(None);
            }
            Ok(Some(Found {
                client: place.client.clone(),
                family: place.family,
                folder: place.folder.clone(),
                plugins: read_better_discord(&place.folder)?,
                internal: 0,
            }))
        }
    }
}

/// Reads a folder (or a `settings.json`) the person chose: a Vencord-like
/// data folder, its `settings` folder, the file itself, a BetterDiscord folder
/// or its `plugins` folder.
pub fn read_chosen(path: &Path) -> Result<Found, String> {
    let named = path.to_string_lossy().to_lowercase();
    let family_by_name = if named.contains("equi") {
        Family::Equicord
    } else {
        Family::Vencord
    };
    let client_name = |family: Family| {
        let folder = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!("{} ({folder})", family.name())
    };
    let vencord_file = if path.is_file() {
        Some(path.to_path_buf())
    } else {
        [
            path.join("settings").join("settings.json"),
            path.join("settings.json"),
        ]
        .into_iter()
        .find(|file| file.is_file() && looks_like_vencord(file))
    };
    if let Some(file) = vencord_file {
        let text = read_text(&file)?;
        let (plugins, internal) = read_vencord(&text)?;
        let folder = file
            .parent()
            .map(|settings| {
                if settings.file_name().is_some_and(|name| name == "settings") {
                    settings.parent().unwrap_or(settings).to_path_buf()
                } else {
                    settings.to_path_buf()
                }
            })
            .unwrap_or_else(|| path.to_path_buf());
        return Ok(Found {
            client: client_name(family_by_name),
            family: family_by_name,
            folder,
            plugins,
            internal,
        });
    }
    let bd = if path.join("plugins").is_dir() {
        Some(path.to_path_buf())
    } else if path.is_dir() && has_bd_plugins(path) {
        // Its plugins folder: the data folder is beside it.
        Some(path.parent().unwrap_or(path).to_path_buf())
    } else {
        None
    };
    if let Some(folder) = bd {
        return Ok(Found {
            client: client_name(Family::BetterDiscord),
            family: Family::BetterDiscord,
            plugins: read_better_discord(&folder)?,
            folder,
            internal: 0,
        });
    }
    Err("there are no Vencord, Equicord or BetterDiscord plugins in that folder".into())
}

fn looks_like_vencord(file: &Path) -> bool {
    read_text(file)
        .ok()
        .and_then(|text| serde_json::from_str::<Json>(&text).ok())
        .is_some_and(|json| json.get("plugins").is_some_and(Json::is_object))
}

fn has_bd_plugins(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().ends_with(".plugin.js"))
    })
}

fn read_text(file: &Path) -> Result<String, String> {
    let size = std::fs::metadata(file)
        .map_err(|error| format!("{}: {error}", file.display()))?
        .len();
    if size > MOST_BYTES {
        return Err(format!("{} is over 16 MB", file.display()));
    }
    std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))
}

#[cfg(test)]
mod tests;
