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
    let plain = match lz4_flex::decompress_size_prepended(&plain) {
        Ok(plain) => plain,
        Err(error) => {
            tracing::warn!(%error, "could not unpack {what}");
            return None;
        }
    };
    match rmp_serde::from_slice(&plain) {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(%error, "could not decode {what}");
            None
        }
    }
}

/// Seals `plain`, compressed: what's sealed can't be made smaller any more, by
/// the database or the disk.
fn write_sealed_plain(
    db: &DiscordDb,
    ks: &fjall::Keyspace,
    key: impl AsRef<[u8]>,
    plain: &[u8],
) -> anyhow::Result<bool> {
    let (Some(enc_key), Some(login)) = (current_key(), current_login()) else {
        return Ok(false);
    };
    let packed = lz4_flex::compress_prepend_size(plain);
    let sealed = sealed::seal_bytes(&packed, &enc_key, &login)?;
    db.put(ks, key, &sealed)?;
    Ok(true)
}

pub(super) fn write_sealed_kv(
    db: &DiscordDb,
    ks: &fjall::Keyspace,
    key: impl AsRef<[u8]>,
    value: &impl Serialize,
) -> anyhow::Result<()> {
    if current_key().is_none() || current_login().is_none() {
        return Ok(());
    }
    let plain = rmp_serde::to_vec_named(value)?;
    write_sealed_plain(db, ks, key, &plain)?;
    Ok(())
}

/// The member lists to save with the account from now on.
pub(crate) fn keep_lists(lists: Vec<Arc<MemberList>>) {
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
    let mut saved_names_version = None;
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
            save_with_version(
                &db,
                &snapshot,
                &names,
                &lists,
                client_state,
                unreads,
                saved_names_version,
            )
        })
        .await;
        match written {
            Ok(Ok(version)) => saved_names_version = version,
            Ok(Err(error)) => tracing::warn!(%error, "could not save the Discord account"),
            Err(_) => {}
        }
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
    db.touch_lru_if_stale(LRU_PROFILE, &key, PROFILE_LRU_WINDOW_MS);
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

pub(super) fn save_with_version(
    db: &DiscordDb,
    snapshot: &Snapshot,
    names: &RwLock<Names>,
    lists: &[Arc<MemberList>],
    client_state: &ClientState,
    unreads: &SavedUnreads,
    saved_names_version: Option<u64>,
) -> anyhow::Result<Option<u64>> {
    if current_key().is_none() || current_login().is_none() {
        return Ok(saved_names_version);
    }
    let (next_version, names_plain) = {
        let names = names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let version = names.save_version();
        if saved_names_version == Some(version) {
            (saved_names_version, None)
        } else {
            (
                Some(version),
                Some(rmp_serde::to_vec_named(&names.saving())?),
            )
        }
    };
    let next_version = match names_plain {
        Some(plain) => {
            if write_sealed_plain(db, &db.meta, META_NAMES, &plain)? {
                next_version
            } else {
                saved_names_version
            }
        }
        None => next_version,
    };
    let saving = Saving {
        snapshot,
        lists,
        client_state,
        unreads,
    };
    write_sealed_kv(db, &db.meta, META_ACCOUNT, &saving)?;
    db.settle();
    Ok(next_version)
}

#[cfg(test)]
pub(super) fn save(
    db: &DiscordDb,
    snapshot: &Snapshot,
    names: &RwLock<Names>,
    lists: &[Arc<MemberList>],
    client_state: &ClientState,
    unreads: &SavedUnreads,
) -> anyhow::Result<()> {
    save_with_version(db, snapshot, names, lists, client_state, unreads, None)?;
    Ok(())
}
