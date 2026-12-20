use super::*;

pub(super) fn read_sealed_kv<T: DeserializeOwned>(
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

pub(super) fn write_sealed_kv(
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

pub(super) async fn keep_for(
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

pub(super) fn channel_key(channel: &str) -> Option<&str> {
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

pub(super) fn profile_key(guild: &str, user: &str) -> Option<String> {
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

pub(super) fn save(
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
