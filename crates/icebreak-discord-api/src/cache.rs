//! Discord as Icebreak last saw it, on disk, so the next start shows it at once
//! while Icebreak connects, and Discord's answers replace it as they come.
//!
//! Structured state lives in one embedded `fjall` LSM-tree database at
//! `<data>/discord.db` (see [`crate::db`]):
//! - `meta` keyspace: encrypted account snapshot (servers, channels, DMs,
//!   friends, status, learned names, member lists, READY state, unreads),
//!   encrypted favourite GIFs, public GIF picker home, default sticker packs,
//!   web client build number, and persistent HTTP cookies.
//! - `messages` keyspace: newest [`CHANNEL_MESSAGES`] messages per channel,
//!   encrypted, pruned to the [`CHANNELS`] most recently used.
//! - `profiles` keyspace: user profiles per guild or private, encrypted,
//!   pruned to the [`PROFILES`] most recently shown.
//! - `games` keyspace: compacted game-detection catalogue and ETag.
//!
//! Binary media files (avatars, encrypted media-proxy previews, GIF thumbnails,
//! active video downloads) remain raw binary files in sibling directories under
//! `<data>/` so decoders stream directly with OS page cache.

mod media;
mod sealed;
#[cfg(test)]
mod tests;

use std::{
    fmt::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::{
    db::{
        DiscordDb, LRU_MESSAGE, LRU_PROFILE, META_ACCOUNT, META_BUILD_NUMBER, META_FAVORITE_GIFS,
        META_GIF_HOME, META_STICKER_PACKS,
    },
    service::{Snapshot, Status},
};
use icebreak_discord_proto::{
    member_list::MemberList,
    message::{Message, Names, SavedNames},
    profile::Profile,
    ready::ClientState,
    unread::SavedUnreads,
};

pub use media::{
    KeptGif, KeptPicture, KeptReader, gif_ahead_skipped, gif_download, gif_room, has_gif, keep_gif,
    keep_gif_home, kept_gif, kept_gif_home, kept_picture, open_picture, picture_is_kept,
    pictures_kept, retain_gif_home, retain_gif_thumbnails, skip_gif_ahead, videos,
};
pub(crate) use media::{keep_picture, picture};

/// Changes within this long go to disk together.
const SAVE_DELAY: Duration = Duration::from_secs(20);
/// The most channels whose messages are kept; the least lately used go.
const CHANNELS: usize = 300;
/// Of each channel, the newest messages kept.
pub const CHANNEL_MESSAGES: usize = 100;
/// The most profiles kept; the least lately shown go.
const PROFILES: usize = 500;

/// How long the home Discord answered is shown before it is asked for again.
pub const GIF_HOME_FRESH: u64 = 24 * 60 * 60 * 1000;
/// How long Discord's default sticker packs are shown before asking again.
pub const STICKER_PACKS_FRESH: u64 = 24 * 60 * 60 * 1000;

pub(crate) use sealed::Key;
pub(crate) use sealed::{new_key, read_key, write_key};

static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static DB: Mutex<Option<Arc<DiscordDb>>> = Mutex::new(None);
/// The login whose records are read and written: a hash of its token.
static LOGIN: Mutex<Option<String>> = Mutex::new(None);
/// The key they're encrypted with, while the credential store gives one.
static KEY: Mutex<Option<Key>> = Mutex::new(None);
/// The member lists to save with the account, as the service last kept them.
static LISTS: Mutex<Vec<MemberList>> = Mutex::new(Vec::new());
/// The READY `client_state` versions and unread state to save with the account.
static READY_STATE: Mutex<Option<Arc<(ClientState, SavedUnreads)>>> = Mutex::new(None);

#[derive(Deserialize)]
struct Saved {
    snapshot: Arc<Snapshot>,
    #[serde(default)]
    names: SavedNames,
    #[serde(default)]
    lists: Vec<MemberList>,
    #[serde(default)]
    client_state: ClientState,
    #[serde(default)]
    unreads: SavedUnreads,
}

#[derive(Serialize)]
struct Saving<'a> {
    snapshot: &'a Snapshot,
    names: LockedNames<'a>,
    lists: &'a [MemberList],
    client_state: &'a ClientState,
    unreads: &'a SavedUnreads,
}

struct LockedNames<'a>(&'a RwLock<Names>);

impl Serialize for LockedNames<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let names = self
            .0
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        names.saving().serialize(serializer)
    }
}

/// What the database held for this login.
#[derive(Default)]
pub(crate) struct Loaded {
    pub snapshot: Snapshot,
    pub names: Names,
    pub lists: Vec<MemberList>,
    pub client_state: ClientState,
    pub unreads: SavedUnreads,
}

/// The GIF picker's home as Discord last answered it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptHome {
    /// When Discord's answer came, in Unix milliseconds.
    pub fetched: u64,
    pub terms: Vec<KeptTerm>,
    pub preview: Option<KeptHomeGif>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptTerm {
    pub name: String,
    pub src: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptHomeGif {
    pub id: Option<String>,
    pub url: String,
    pub src: String,
    pub gif_src: String,
    pub width: u32,
    pub height: u32,
}

/// Discord's default sticker packs as the picker last had them, with when
/// they came.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeptStickerPacks {
    /// When Discord's answer came, in Unix milliseconds.
    pub fetched: u64,
    pub packs: Vec<icebreak_discord_proto::stickers::Collection>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn dir() -> Option<PathBuf> {
    lock(&DIR).clone()
}

pub(crate) fn db() -> Option<Arc<DiscordDb>> {
    lock(&DB).clone()
}

pub(crate) fn sealed_relabel_bytes(bytes: &mut [u8], earlier: &str, login: &str) -> bool {
    sealed::relabel_bytes(bytes, earlier, login)
}

/// Keeps Discord state in `<data_dir>/discord.db` and sibling media directories.
pub fn keep_in(data_dir: PathBuf) {
    // Drop any previous database handle before opening the new path.
    *lock(&DB) = None;
    *lock(&DIR) = Some(data_dir.clone());
    let db = match DiscordDb::open(&data_dir.join("discord.db")) {
        Ok(db) => {
            let db = Arc::new(db);
            *lock(&DB) = Some(db.clone());
            Some(db)
        }
        Err(error) => {
            tracing::warn!(%error, "could not open Discord database; running without cache");
            None
        }
    };
    if let (Some(pictures), Some(gifs), Some(videos)) =
        (media::pictures(), media::gifs(), media::videos())
    {
        let previews = media::previews();
        let earlier = pictures.with_extension("earlier");
        if let Some(previews) = &previews
            && !previews.exists()
        {
            let _ = std::fs::rename(&pictures, &earlier);
            let _ = std::fs::create_dir_all(previews);
        }
        std::thread::spawn(move || {
            let _ = std::fs::remove_dir_all(&earlier);
            if let Some(db) = db {
                db.prune_lru(&db.messages, LRU_MESSAGE, CHANNELS);
                db.prune_lru(&db.profiles, LRU_PROFILE, PROFILES);
            }
            if let Some(previews) = &previews {
                media::prune(previews, media::PREVIEWS_SIZE, usize::MAX);
            }
            media::prune(&pictures, media::PICTURES_SIZE, usize::MAX);
            media::for_each_file(&gifs, |file| {
                if media::is_gif_download(file) {
                    let _ = std::fs::remove_file(file);
                }
            });
            media::prune(&gifs, media::GIFS_SIZE, usize::MAX);
            media::prune(&videos, 0, 0);
        });
    }
}

/// Where `crate::token` keeps the logins without a keyring, beside `discord.db`.
pub(crate) fn logins_file() -> Option<PathBuf> {
    Some(dir()?.join("discord-logins.toml"))
}

/// The web client's build number as its page last gave it.
pub(crate) fn build_number() -> Option<u64> {
    let bytes = db()?.get(&db()?.meta, META_BUILD_NUMBER)?;
    let array: [u8; 8] = bytes.try_into().ok()?;
    let number = u64::from_be_bytes(array);
    (number > 0).then_some(number)
}

/// Keeps the build number for [`build_number`].
pub(crate) fn keep_build_number(number: u64) {
    let Some(db) = db() else { return };
    if let Err(error) = db.put(&db.meta, META_BUILD_NUMBER, &number.to_be_bytes()) {
        tracing::warn!(%error, "could not keep Discord's build number");
    }
}

/// The favourite GIFs kept for this login.
pub fn favorite_gifs() -> Option<Vec<icebreak_discord_proto::gifs::Favorite>> {
    let db = db()?;
    let settings: String =
        read_sealed_kv(&db, &db.meta, META_FAVORITE_GIFS, "saved favourite GIFs")?;
    icebreak_discord_proto::gifs::read_favorites(&settings)
}

/// Keeps the favourite GIFs for this login.
pub fn keep_favorite_gifs(favorites: &[icebreak_discord_proto::gifs::Favorite]) {
    let Some(db) = db() else { return };
    if let Err(error) = write_sealed_kv(
        &db,
        &db.meta,
        META_FAVORITE_GIFS,
        &icebreak_discord_proto::gifs::write_favorites(favorites),
    ) {
        tracing::warn!(%error, "could not save the favourite GIFs");
    }
}

/// The home Discord last answered, read from the database.
pub fn gif_home_answer() -> Option<KeptHome> {
    let db = db()?;
    let bytes = db.get(&db.meta, META_GIF_HOME)?;
    rmp_serde::from_slice(&bytes).ok()
}

/// Keeps the home Discord just answered.
pub fn keep_gif_home_answer(home: &KeptHome) {
    let Some(db) = db() else { return };
    let Ok(bytes) = rmp_serde::to_vec_named(home) else {
        return;
    };
    if let Err(error) = db.put(&db.meta, META_GIF_HOME, &bytes) {
        tracing::warn!(%error, "could not keep the GIF picker's home");
    }
}

/// Whether an answer that came at `fetched` is still worth showing.
pub fn gif_home_is_fresh(fetched: u64) -> bool {
    now().saturating_sub(fetched) < GIF_HOME_FRESH
}

/// Discord's default sticker packs as the picker last had them.
pub fn sticker_packs() -> Option<KeptStickerPacks> {
    let db = db()?;
    let bytes = db.get(&db.meta, META_STICKER_PACKS)?;
    rmp_serde::from_slice(&bytes).ok()
}

/// Keeps Discord's default sticker packs as they just came, stamped with the time.
pub fn keep_sticker_packs(packs: Vec<icebreak_discord_proto::stickers::Collection>) {
    let Some(db) = db() else { return };
    let kept = KeptStickerPacks {
        fetched: now(),
        packs,
    };
    let Ok(bytes) = rmp_serde::to_vec_named(&kept) else {
        return;
    };
    if let Err(error) = db.put(&db.meta, META_STICKER_PACKS, &bytes) {
        tracing::warn!(%error, "could not keep Discord's default sticker packs");
    }
}

/// Whether the packs that came at `fetched` are still worth showing.
pub fn sticker_packs_are_fresh(fetched: u64) -> bool {
    now().saturating_sub(fetched) < STICKER_PACKS_FRESH
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

pub(super) fn hash(text: &str) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

pub(super) fn current_login() -> Option<String> {
    lock(&LOGIN).clone()
}

pub(super) fn current_key() -> Option<Key> {
    *lock(&KEY)
}

/// What was saved for this login, to show while connecting.
pub(crate) fn load(token: &str, key: Option<Key>) -> Loaded {
    let login = hash(token);
    if let (Some(db), Some(_key)) = (db(), key.as_ref())
        && let Some(raw) = db.get(&db.meta, META_ACCOUNT)
        && sealed::owner_of_bytes(&raw).is_some_and(|owner| owner != login)
    {
        forget();
    }
    *lock(&LOGIN) = Some(login);
    *lock(&KEY) = key;
    let Some(db) = db() else {
        return Loaded::default();
    };
    let Some(saved) = read_sealed_kv::<Saved>(&db, &db.meta, META_ACCOUNT, "saved Discord account")
    else {
        return Loaded::default();
    };
    let mut snapshot = Arc::unwrap_or_clone(saved.snapshot);
    snapshot.status = Status::Connecting;
    for conversation in &mut snapshot.conversations {
        Arc::make_mut(conversation).call = false;
    }
    *lock(&READY_STATE) = Some(Arc::new((
        saved.client_state.clone(),
        saved.unreads.clone(),
    )));
    Loaded {
        snapshot,
        names: Names::restore(saved.names),
        lists: saved.lists,
        client_state: saved.client_state,
        unreads: saved.unreads,
    }
}

/// Discord refreshed the login `earlier_token` to `token`.
pub(crate) fn relogin(earlier_token: &str, token: &str) {
    let (earlier, login) = (hash(earlier_token), hash(token));
    {
        let mut current = lock(&LOGIN);
        if current.as_deref() != Some(earlier.as_str()) {
            return;
        }
        *current = Some(login.clone());
    }
    if let Some(db) = db() {
        db.relabel_sealed(&earlier, &login);
    }
    if let Some(previews) = media::previews() {
        media::for_each_file(&previews, |file| {
            if let Err(error) = sealed::relabel(file, &earlier, &login)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%error, "could not keep a Discord preview for the refreshed login");
            }
        });
    }
}

fn read_sealed_kv<T: DeserializeOwned>(
    db: &DiscordDb,
    ks: &fjall::Keyspace,
    key: impl AsRef<[u8]>,
    what: &str,
) -> Option<T> {
    let (Some(enc_key), Some(login)) = (current_key(), current_login()) else {
        return None;
    };
    let raw = db.get(ks, key)?;
    let (owner, plain) = match sealed::open_bytes(&raw, &enc_key) {
        Ok(opened) => opened,
        Err(error) => {
            tracing::warn!(%error, "could not decrypt {what}");
            return None;
        }
    };
    if owner != login {
        return None;
    }
    match rmp_serde::from_slice(&plain) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(%error, "could not decode {what}");
            None
        }
    }
}

fn write_sealed_kv(
    db: &DiscordDb,
    ks: &fjall::Keyspace,
    key: impl AsRef<[u8]>,
    value: &impl Serialize,
) -> anyhow::Result<()> {
    let (Some(enc_key), Some(login)) = (current_key(), current_login()) else {
        return Ok(());
    };
    let plain = rmp_serde::to_vec_named(value)?;
    let sealed = sealed::seal_bytes(&plain, &enc_key, &login)?;
    db.put(ks, key, &sealed)
}

/// The member lists to save with the account from now on.
pub(crate) fn keep_lists(lists: Vec<MemberList>) {
    *lock(&LISTS) = lists;
}

/// The READY `client_state` versions and unread state to save with the account.
pub(crate) fn keep_ready_state(client_state: ClientState, unreads: SavedUnreads) {
    *lock(&READY_STATE) = Some(Arc::new((client_state, unreads)));
}

/// Saves the account while connected, a while after it changes, until the
/// service ends.
pub(crate) fn keep(
    snapshots: watch::Receiver<Arc<Snapshot>>,
    names: Arc<RwLock<Names>>,
) -> impl std::future::Future<Output = ()> {
    keep_for(current_login(), snapshots, names)
}

async fn keep_for(
    login: Option<String>,
    mut snapshots: watch::Receiver<Arc<Snapshot>>,
    names: Arc<RwLock<Names>>,
) {
    let mut ended = false;
    while !ended {
        ended = snapshots.changed().await.is_err();
        if !ended {
            tokio::time::sleep(SAVE_DELAY).await;
        }
        let snapshot = snapshots.borrow_and_update().clone();
        if snapshot.status != Status::Online {
            continue;
        }
        if current_login() != login {
            return;
        }
        let Some(db) = db() else { continue };
        let (names, lists) = (names.clone(), lock(&LISTS).clone());
        let ready_state = lock(&READY_STATE).clone().unwrap_or_default();
        let written = tokio::task::spawn_blocking(move || {
            let (client_state, unreads) = &*ready_state;
            save(&db, &snapshot, &names, &lists, client_state, unreads)
        })
        .await;
        if let Ok(Err(error)) = written {
            tracing::warn!(%error, "could not save the Discord account");
        }
    }
}

fn channel_key(channel: &str) -> Option<&str> {
    (!channel.is_empty() && channel.bytes().all(|byte| byte.is_ascii_digit())).then_some(channel)
}

/// The messages kept of a channel for this login, oldest first.
pub fn messages(channel: &str) -> Vec<Message> {
    let (Some(db), Some(key)) = (db(), channel_key(channel)) else {
        return Vec::new();
    };
    let Some(messages) = read_sealed_kv(&db, &db.messages, key, "saved Discord channel") else {
        return Vec::new();
    };
    db.touch_lru(LRU_MESSAGE, key);
    messages
}

/// Keeps a channel's newest [`CHANNEL_MESSAGES`] messages, oldest first.
pub fn save_messages(channel: &str, messages: Vec<Message>) {
    let (Some(db), Some(key)) = (db(), channel_key(channel)) else {
        return;
    };
    let newest = &messages[messages.len().saturating_sub(CHANNEL_MESSAGES)..];
    if let Err(error) = write_sealed_kv(&db, &db.messages, key, &newest) {
        tracing::warn!(%error, "could not save a Discord channel");
    } else {
        db.touch_lru(LRU_MESSAGE, key);
    }
}

fn profile_key(guild: &str, user: &str) -> Option<String> {
    let number = |id: &str| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    match guild {
        icebreak_discord_proto::ready::PRIVATE if number(user) => Some(user.to_owned()),
        _ if number(user) && number(guild) => Some(format!("{user}-{guild}")),
        _ => None,
    }
}

/// The profile kept of a user in a server, or outside any, for this login.
pub(crate) fn profile(guild: &str, user: &str) -> Option<Profile> {
    let db = db()?;
    let key = profile_key(guild, user)?;
    let profile = read_sealed_kv(&db, &db.profiles, &key, "saved Discord profile")?;
    db.touch_lru(LRU_PROFILE, &key);
    Some(profile)
}

/// Keeps a user's profile as [`profile`] reads it.
pub(crate) fn save_profile(guild: &str, user: &str, profile: &Profile) {
    let (Some(db), Some(key)) = (db(), profile_key(guild, user)) else {
        return;
    };
    if let Err(error) = write_sealed_kv(&db, &db.profiles, &key, profile) {
        tracing::warn!(%error, "could not save a Discord profile");
    } else {
        db.touch_lru(LRU_PROFILE, &key);
    }
}

/// Deletes everything kept for the current account, as when unlinking.
pub fn forget() {
    if let Some(db) = db() {
        db.clear_account_data();
        db.persist();
    }
    for directory in [
        media::pictures(),
        media::previews(),
        media::gifs(),
        media::gif_home(),
        media::videos(),
    ]
    .into_iter()
    .flatten()
    {
        match std::fs::remove_dir_all(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(%error, "could not delete kept Discord files"),
        }
    }
    lock(&LISTS).clear();
    *lock(&READY_STATE) = None;
    *lock(&KEY) = None;
}

fn save(
    db: &DiscordDb,
    snapshot: &Snapshot,
    names: &RwLock<Names>,
    lists: &[MemberList],
    client_state: &ClientState,
    unreads: &SavedUnreads,
) -> anyhow::Result<()> {
    let saving = Saving {
        snapshot,
        names: LockedNames(names),
        lists,
        client_state,
        unreads,
    };
    write_sealed_kv(db, &db.meta, META_ACCOUNT, &saving)
}
