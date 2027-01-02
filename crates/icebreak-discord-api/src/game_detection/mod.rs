//! Lightweight game detection on Linux, Windows and macOS. Only executable
//! identity is refreshed; no CPU, memory, I/O, environment or thread metrics.

use crate::api::Api;

use anyhow::{Context, Result};

use serde::Serialize;

use serde_json::{Value, json};

use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use tokio::sync::{mpsc, oneshot, watch};

mod catalog;

pub mod custom_games;

mod steam;

pub use catalog::inspect_cache;

use catalog::{Catalog, GameInfo, StoreTarget};

mod detector;

pub use detector::*;

const STEAM_INTERVAL: Duration = Duration::from_secs(60);

/// How many games [`Detector::detected`] gives, for a menu to list.
const DETECTED_MOST: usize = 50;

/// How often the running processes are looked at: every 15 seconds, or
/// every half second against the test server, where detection runs only
/// for tests that ask for it, so they don't wait out the scans.
fn interval() -> Duration {
    if icebreak_discord_proto::client::test_server().is_some() {
        Duration::from_millis(500)
    } else {
        Duration::from_secs(15)
    }
}

pub(crate) fn start(
    api: Arc<Api>,
    rescan: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
) -> watch::Receiver<Option<Arc<Value>>> {
    let (shown, receiver) = watch::channel(None);
    let custom = std::env::var_os("ICEBREAK_DISCORD_GAMES_FILE").map(PathBuf::from);
    let isolated_cache = std::env::var_os("ICEBREAK_DISCORD_GAMES_CACHE").is_some();
    let disabled = std::env::var_os("ICEBREAK_DISCORD_GAME_DETECTION").is_some_and(|v| v == "0")
        || (icebreak_discord_proto::client::test_server().is_some()
            && custom.is_none()
            && !isolated_cache);
    if disabled || System::new().is_err() {
        return receiver;
    }
    let detected = custom_games::Detection::start();
    tokio::spawn(async move {
        let (games, blocked) = (custom_games::subscribe(), custom_games::subscribe_blocked());
        if let Err(error) = run(api, custom, &shown, games, blocked, rescan, &detected).await {
            tracing::warn!(%error, "automatic game detection stopped");
        }
        shown.send_replace(None);
    });
    receiver
}

/// Where the games Discord detects are kept, if anywhere.
fn kept_list() -> Option<StoreTarget> {
    std::env::var_os("ICEBREAK_DISCORD_GAMES_CACHE")
        .map(|p| StoreTarget::Standalone(PathBuf::from(p)))
        .or_else(|| crate::cache::db().is_some().then_some(StoreTarget::Shared))
}

/// Up to `most` of the games Discord detects whose name has `query`, by
/// application id, the best first.
pub(crate) async fn find_games(api: &Api, query: &str, most: usize) -> Result<Vec<(u64, String)>> {
    let target = kept_list().context("the list of games isn't kept on this computer")?;
    catalog::find(api, target, query, most).await
}

async fn run(
    api: Arc<Api>,
    custom: Option<PathBuf>,
    shown: &watch::Sender<Option<Arc<Value>>>,
    mut custom_games: watch::Receiver<Vec<custom_games::CustomGame>>,
    mut blocked_games: watch::Receiver<Vec<String>>,
    mut rescan: mpsc::UnboundedReceiver<oneshot::Sender<()>>,
    detected: &custom_games::Detection,
) -> Result<()> {
    let target = kept_list();
    let custom_load = custom.clone();
    let target_load = target.clone();
    let (initial, age) = tokio::task::spawn_blocking(move || {
        if let Some(path) = custom_load {
            let catalog = match Catalog::read(&path) {
                Ok(catalog) => catalog,
                Err(error) => {
                    tracing::debug!(%error, "no custom game catalogue");
                    Catalog::default()
                }
            };
            return (catalog, None);
        }
        match target_load.as_ref().and_then(Catalog::load_store) {
            Some((catalog, age)) => (catalog, age),
            None => (Catalog::default(), None),
        }
    })
    .await?;
    let mut detector = Detector::new(initial, steam::roots());
    detector.set_executables(&custom_games.borrow_and_update());
    detector.set_blocked(&blocked_games.borrow_and_update());
    let mut ticks = tokio::time::interval(interval());
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // A list from the cache is asked for again once it's a day old, and
    // comes again only if it changed.
    let mut cached = age.is_some();
    let mut due = custom.is_none() && age.is_none_or(|age| age >= catalog::MAX_AGE);
    let mut refresh = Box::pin(catalog::refresh(&api, target.clone(), cached));
    let mut next_refresh =
        Instant::now() + age.map_or(catalog::MAX_AGE, |age| catalog::MAX_AGE.saturating_sub(age));
    let mut scanned_for_rpc = None;
    loop {
        tokio::select! {
            biased;
            () = shown.closed() => return Ok(()),
            request = rescan.recv() => {
                let Some(reply) = request else { return Ok(()); };
                scanned_for_rpc = Some(reply);
                detector.selection.verify_exit();
                ticks.reset_immediately();
            }
            result = custom_games.changed() => {
                if result.is_err() { return Ok(()); }
                detector.set_executables(&custom_games.borrow_and_update());
                ticks.reset_immediately();
            }
            result = blocked_games.changed() => {
                if result.is_err() { return Ok(()); }
                detector.set_blocked(&blocked_games.borrow_and_update());
                ticks.reset_immediately();
            }
            result = &mut refresh, if due => {
                let success = result.is_ok();
                match result {
                    Ok(catalog::Refreshed::New(catalog)) => {
                        detector.replace_catalog(catalog);
                        cached = true;
                    }
                    Ok(catalog::Refreshed::Unchanged) => {}
                    Err(error) => tracing::warn!(%error, "could not refresh game catalogue; using cache"),
                }
                due = false;
                next_refresh = Instant::now() + if success { catalog::MAX_AGE } else { Duration::from_secs(3600) };
            }
            _ = ticks.tick() => {
                if custom.is_none() && !due && Instant::now() >= next_refresh {
                    refresh = Box::pin(catalog::refresh(&api, target.clone(), cached));
                    due = true;
                }
                let scanned = tokio::task::spawn_blocking(move || {
                    let activity = detector.scan(crate::service::now_ms());
                    (detector, activity)
                }).await?;
                detector = scanned.0;
                detected.publish(detector.detected());
                shown.send_if_modified(|previous| {
                    if *previous == scanned.1 { false } else { *previous = scanned.1; true }
                });
                if let Some(reply) = scanned_for_rpc.take() {
                    let _ = reply.send(());
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Identity {
    pid: u32,
    started: u64,
}

struct Known {
    started: u64,
    fingerprint: u64,
    game: Option<Arc<GameInfo>>,
    generation: u64,
}

struct Found {
    identity: Identity,
    game: Arc<GameInfo>,
}

struct Active {
    found: Found,
    missed: u8,
    activity: Arc<Value>,
}

#[derive(Default)]
struct Selection {
    active: Option<Active>,
}

impl Selection {
    /// A vanished RPC source warrants checking its fallback now. One
    /// completed scan can clear it; a process still present keeps its clock.
    fn verify_exit(&mut self) {
        if let Some(active) = &mut self.active {
            active.missed = 1;
        }
    }

    fn update(
        &mut self,
        candidates: impl IntoIterator<Item = Found>,
        now_ms: u64,
    ) -> Option<Arc<Value>> {
        let mut current_found = false;
        let next = candidates
            .into_iter()
            .inspect(|found| {
                current_found |= self.active.as_ref().is_some_and(|active| {
                    found.identity == active.found.identity && found.game == active.found.game
                });
            })
            .max_by_key(|f| (f.identity.started, f.identity.pid));
        if let Some(active) = &mut self.active {
            if current_found {
                // The game shown stays while it runs, unless one started
                // after it: what shows is the game launched last, not the
                // first one found, which may linger in the background.
                let newer = next
                    .as_ref()
                    .is_some_and(|found| found.identity != active.found.identity);
                if !newer {
                    active.missed = 0;
                    return Some(active.activity.clone());
                }
            } else {
                active.missed += 1;
                if active.missed < 2 {
                    return Some(active.activity.clone());
                }
            }
        }
        self.active = next.map(|found| {
            let started = found
                .identity
                .started
                .checked_mul(1000)
                .filter(|t| *t > 0 && *t <= now_ms)
                .unwrap_or(now_ms);
            let mut value = json!({"type":0,"name":found.game.name,"timestamps":{"start":started}});
            if let Some(id) = &found.game.id {
                value["application_id"] = json!(id.to_string());
            }
            Active {
                found,
                missed: 0,
                activity: Arc::new(value),
            }
        });
        self.active.as_ref().map(|active| active.activity.clone())
    }
}

struct Detector {
    /// How many processes the last scan saw.
    seen: usize,
    catalog: Catalog,
    steam: steam::Steam,
    steam_roots: Vec<PathBuf>,
    next_steam: Instant,
    known: HashMap<u32, Known>,
    selection: Selection,
    generation: u64,
    executables: Vec<(String, Arc<GameInfo>)>,
    /// What this device never shows as the game played: executables and names.
    blocked: Vec<String>,
}

/// A path as Windows compares it: lower case, with forward slashes and
/// without the `\\?\` prefix.
fn normalize_path(path: &str) -> String {
    let mut path = path.replace('\\', "/").to_lowercase();
    if path.starts_with("//?/unc/") {
        path.replace_range(..8, "//");
    } else if path.starts_with("//?/") {
        path.drain(..4);
    }
    path
}

/// Whether `path` is the executable `entry` names: by file name, or by the
/// whole path when `entry` has a separator.
fn names_executable(entry: &str, path: &str, windows: bool) -> bool {
    let (expected, actual) = if windows {
        (
            std::borrow::Cow::Owned(normalize_path(entry)),
            std::borrow::Cow::Owned(normalize_path(path)),
        )
    } else {
        (
            std::borrow::Cow::Borrowed(entry),
            std::borrow::Cow::Borrowed(path),
        )
    };
    if expected.contains('/') {
        expected == actual
    } else {
        actual.rsplit('/').next() == Some(expected.as_ref())
    }
}

fn custom_match(
    entries: &[(String, Arc<GameInfo>)],
    path: &str,
    windows: bool,
) -> Option<Arc<GameInfo>> {
    entries.iter().find_map(|(executable, game)| {
        names_executable(executable, path, windows).then(|| game.clone())
    })
}

/// Whether the blocked list names the program at `path`, by its executable,
/// or the game `name` shown for it, which ignores case.
fn blocked_match(blocked: &[String], path: &str, name: &str, windows: bool) -> bool {
    blocked
        .iter()
        .any(|entry| entry.eq_ignore_ascii_case(name) || names_executable(entry, path, windows))
}

fn fingerprint(process: &sysinfo::Process) -> u64 {
    let mut hash = DefaultHasher::new();
    process.name().hash(&mut hash);
    process.exe().hash(&mut hash);
    hash.finish()
}

fn is_wine(process: &sysinfo::Process) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let name = process
        .exe()
        .and_then(|path| path.file_name())
        .unwrap_or_else(|| process.name())
        .to_string_lossy();
    name.starts_with("wine")
        || process
            .name()
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".exe")
}

fn ignored(path: &str) -> bool {
    let file = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    matches!(
        file.as_str(),
        "steam"
            | "steam.exe"
            | "steamwebhelper"
            | "steamwebhelper.exe"
            | "wallpaper32.exe"
            | "wallpaper64.exe"
            | "wallpaperui.exe"
            | "webwallpaper32.exe"
            | "wine"
            | "wine64"
            | "wine-preloader"
            | "wine64-preloader"
            | "wineserver"
            | "crashpad_handler"
            | "crashpad_handler.exe"
            | "unitycrashhandler64.exe"
            | "unitycrashhandler32.exe"
            | "explorer.exe"
            | "services.exe"
            | "winedevice.exe"
            | "rundll32.exe"
            | "conhost.exe"
            | "start.exe"
    ) || path
        .rsplit(['/', '\\'])
        .skip(1)
        .any(|directory| directory.eq_ignore_ascii_case("wallpaper_engine"))
        || file.starts_with("easyanticheat")
        || file.starts_with("eac_launcher")
        || file.starts_with("battleye")
        || file.starts_with("beservice")
}

fn wine_executable(args: &[std::ffi::OsString]) -> Option<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy())
        .find_map(|arg| {
            let path = arg.trim_matches('"');
            (!path.starts_with('-') && path.to_ascii_lowercase().ends_with(".exe"))
                .then(|| path.to_owned())
        })
}

#[cfg(test)]
mod tests;
