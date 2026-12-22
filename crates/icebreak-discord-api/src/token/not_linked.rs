use super::*;

/// With the test server, the links last while Icebreak runs. It starts with
/// [`icebreak_discord_proto::client::TEST_TOKEN`] linked, not saying how, as a login an earlier
/// version linked, unless `ICEBREAK_DISCORD_TEST_UNLINKED` is set, which
/// shows linking against the fake. With
/// `ICEBREAK_DISCORD_TEST_SECOND_ACCOUNT` set, [`icebreak_discord_proto::client::TEST_SECOND_TOKEN`]
/// is linked too, which shows the account switcher with two. With
/// `ICEBREAK_DISCORD_TEST_LEGACY_ACCOUNT` set, only the login an earlier version
/// kept is there, which shows an account that has no profile stored yet.
pub(super) fn test_vault() -> &'static Memory {
    static VAULT: OnceLock<Memory> = OnceLock::new();
    VAULT.get_or_init(|| {
        let memory = Memory::default();
        let set = |name: &str| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        if set("ICEBREAK_DISCORD_TEST_LEGACY_ACCOUNT") {
            // The login of an install from before there could be several,
            // which the first read moves, with no profile kept for it.
            let _ = memory.write(ACCOUNT, icebreak_discord_proto::client::TEST_TOKEN);
        } else if !set("ICEBREAK_DISCORD_TEST_UNLINKED") {
            let id = id_of(icebreak_discord_proto::client::TEST_TOKEN);
            let _ = link(
                &memory,
                icebreak_discord_proto::client::TEST_TOKEN,
                true,
                None,
            );
            let _ = describe_in(
                &memory,
                &id,
                "alice",
                "Alice",
                &icebreak_discord_proto::ready::avatar("1400000000000000001", Some("alice1")),
            );
            if set("ICEBREAK_DISCORD_TEST_SECOND_ACCOUNT") {
                let id = id_of(icebreak_discord_proto::client::TEST_SECOND_TOKEN);
                let _ = link(
                    &memory,
                    icebreak_discord_proto::client::TEST_SECOND_TOKEN,
                    false,
                    None,
                );
                let _ = describe_in(
                    &memory,
                    &id,
                    "bea",
                    "Bea",
                    &icebreak_discord_proto::ready::avatar("1400000000000000099", Some("bea1")),
                );
            }
        }
        memory
    })
}

/// Reads and changes go one at a time, since each reads the list of accounts
/// and writes it back, and the session refreshing a login can come while
/// another account is linked.
pub(super) static GUARD: Mutex<()> = Mutex::new(());

pub(super) fn with_vault<T>(run: impl FnOnce(&dyn Vault) -> Result<T>) -> Result<T> {
    let _guard = GUARD
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if icebreak_discord_proto::client::test_server().is_some() {
        run(test_vault())
    } else if let Some(store) = icebreak_model::secrets::installed() {
        run(&Installed(store))
    } else if let Some(file) = InFile::chosen() {
        run(&file)
    } else {
        run(&carried::Carried::new(
            Os(SERVICE),
            Os(icebreak_discord_proto::legacy::KEYRING_SERVICE),
        ))
    }
}

/// No Discord account is linked on this device, which [`load`] says rather
/// than failing.
#[derive(Debug)]
pub struct NotLinked;

impl std::fmt::Display for NotLinked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no Discord account is linked")
    }
}

impl std::error::Error for NotLinked {}

/// The accounts' ids, in the order they were linked, and the active one.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Index {
    #[serde(default)]
    pub(super) active: Option<String>,
    #[serde(default)]
    pub(super) ids: Vec<String>,
}

impl Index {
    /// The active account: the one set, or, if that's gone, the first.
    pub(super) fn active(&self) -> Option<&str> {
        self.active
            .as_deref()
            .filter(|active| self.ids.iter().any(|id| id == active))
            .or_else(|| self.ids.first().map(String::as_str))
    }
}

/// An account's credential: its login, how it was linked, and what the
/// switcher shows of it.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Saved {
    pub(super) token: String,
    /// [`Origin::name`]; empty, or missing, when Icebreak can't tell.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) linked: String,
    #[serde(default)]
    pub(super) username: String,
    #[serde(default)]
    pub(super) name: String,
    #[serde(default)]
    pub(super) avatar: String,
}

/// A linked account, as the account switcher lists it. Its login stays in the
/// credential store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linked {
    pub id: String,
    /// Such as `derfayberr`; empty until the account has connected once.
    pub username: String,
    pub name: String,
    /// The address of its avatar; empty until the account has connected once.
    pub avatar: String,
}

/// The accounts linked on this device, and which is active.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub active: Option<String>,
    pub accounts: Vec<Linked>,
}

/// Which account a login belongs to: the user id its first part spells, as
/// Discord's logins do, or, for one that doesn't, such as the test server's, a
/// hash of it. It only has to name the account, and stay the same for it.
pub(super) fn id_of(token: &str) -> String {
    let spelled = token.split('.').next().and_then(|part| {
        let part = part.trim_end_matches('=');
        let bytes = STANDARD_NO_PAD
            .decode(part)
            .or_else(|_| URL_SAFE_NO_PAD.decode(part))
            .ok()?;
        String::from_utf8(bytes).ok()
    });
    match spelled {
        Some(id)
            if (15..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            id
        }
        _ => {
            let digest = Sha256::digest(token.as_bytes());
            let mut hash = String::with_capacity(16);
            for byte in digest.iter().take(8) {
                let _ = write!(hash, "{byte:02x}");
            }
            format!("login-{hash}")
        }
    }
}

pub(super) fn account_name(id: &str) -> String {
    format!("{ACCOUNT_PREFIX}{id}")
}

pub(super) fn read_index(vault: &dyn Vault) -> Result<Index> {
    match vault.read(INDEX)? {
        Some(text) => Ok(serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the list of Discord accounts");
            Index::default()
        })),
        None => migrate(vault),
    }
}

pub(super) fn write_index(vault: &dyn Vault, index: &Index) -> Result<()> {
    vault.write(INDEX, &serde_json::to_string(index)?)
}

pub(super) fn read_saved(vault: &dyn Vault, id: &str) -> Result<Option<Saved>> {
    Ok(vault
        .read(&account_name(id))?
        .and_then(|text| serde_json::from_str(&text).ok()))
}

pub(super) fn write_saved(vault: &dyn Vault, id: &str, saved: &Saved) -> Result<()> {
    vault.write(&account_name(id), &serde_json::to_string(saved)?)
}

/// The login linked before there could be several, made the account of its
/// own, linked as the marker beside it says: one without a marker of its own
/// is unknown, as it was then.
pub(super) fn migrate(vault: &dyn Vault) -> Result<Index> {
    let mut index = Index::default();
    for earlier in [ACCOUNT, EARLIER_ACCOUNT] {
        let Some(token) = vault.read(earlier)? else {
            continue;
        };
        let id = id_of(&token);
        let origin = origin_in(vault.read(ORIGIN)?.as_deref(), &token);
        write_saved(
            vault,
            &id,
            &Saved {
                token,
                linked: origin.name().to_owned(),
                ..Saved::default()
            },
        )?;
        index = Index {
            active: Some(id.clone()),
            ids: vec![id],
        };
        write_index(vault, &index)?;
        for earlier in [ACCOUNT, EARLIER_ACCOUNT, ORIGIN] {
            vault.delete(earlier)?;
        }
        break;
    }
    Ok(index)
}

/// The account `token` belongs to among those linked: the one with its id,
/// else the one that holds it, which a login Discord refreshed may.
pub(super) fn locate(vault: &dyn Vault, index: &Index, token: &str) -> Result<Option<String>> {
    let id = id_of(token);
    if index.ids.contains(&id) {
        return Ok(Some(id));
    }
    for id in &index.ids {
        if read_saved(vault, id)?.is_some_and(|saved| saved.token == token) {
            return Ok(Some(id.clone()));
        }
    }
    Ok(None)
}

/// Links `token`, or, if its account is linked already, takes its new login.
/// `activate` makes it the active account. A login linked as `origin` keeps
/// it; with none, an account linked already stays as it was linked, and a new
/// one is unknown.
pub(super) fn link(
    vault: &dyn Vault,
    token: &str,
    activate: bool,
    origin: Option<Origin>,
) -> Result<String> {
    let mut index = read_index(vault)?;
    let id = match locate(vault, &index, token)? {
        Some(id) => id,
        None => {
            let id = id_of(token);
            index.ids.push(id.clone());
            id
        }
    };
    let mut saved = read_saved(vault, &id)?.unwrap_or_default();
    token.clone_into(&mut saved.token);
    if let Some(origin) = origin {
        origin.name().clone_into(&mut saved.linked);
    }
    write_saved(vault, &id, &saved)?;
    if activate || index.active().is_none() {
        index.active = Some(id.clone());
    }
    write_index(vault, &index)?;
    Ok(id)
}

pub(super) fn describe_in(
    vault: &dyn Vault,
    id: &str,
    username: &str,
    name: &str,
    avatar: &str,
) -> Result<()> {
    let Some(mut saved) = read_saved(vault, id)? else {
        return Ok(());
    };
    if (
        saved.username.as_str(),
        saved.name.as_str(),
        saved.avatar.as_str(),
    ) == (username, name, avatar)
    {
        return Ok(());
    }
    username.clone_into(&mut saved.username);
    name.clone_into(&mut saved.name);
    avatar.clone_into(&mut saved.avatar);
    write_saved(vault, id, &saved)
}

pub(super) fn listing_in(vault: &dyn Vault) -> Result<Listing> {
    let index = read_index(vault)?;
    let mut accounts = Vec::with_capacity(index.ids.len());
    for id in &index.ids {
        let Some(saved) = read_saved(vault, id)? else {
            continue;
        };
        accounts.push(Linked {
            id: id.clone(),
            username: saved.username,
            name: saved.name,
            avatar: saved.avatar,
        });
    }
    Ok(Listing {
        active: index.active().map(str::to_owned),
        accounts,
    })
}

/// Forgets the account `id`: whether it was the active one, and the active
/// account after, which is the first left if it was.
pub(super) fn forget_in(vault: &dyn Vault, id: &str) -> Result<(bool, Option<String>)> {
    let mut index = read_index(vault)?;
    let was_active = index.active() == Some(id);
    index.ids.retain(|other| other != id);
    vault.delete(&account_name(id))?;
    if was_active {
        index.active = index.ids.first().cloned();
    }
    write_index(vault, &index)?;
    Ok((was_active, index.active().map(str::to_owned)))
}

/// Links the account `token` belongs to, linked as `origin`, and makes it the
/// active one; one linked already takes the login and how it came.
pub fn store_as(token: &str, origin: Origin) -> Result<()> {
    let token = clean(token)?;
    with_vault(|vault| link(vault, &token, true, Some(origin)).map(drop))
}

/// Links the account `token` belongs to, and makes it the active one, not
/// saying how: one linked already takes the login and stays as it was
/// linked, and a new one is [`Origin::Unknown`].
pub fn store(token: &str) -> Result<()> {
    let token = clean(token)?;
    with_vault(|vault| link(vault, &token, true, None).map(drop))
}

/// Discord refreshed the login `earlier` to `token`: its account keeps it,
/// where it was in the list, whether it's the active one and how it was
/// linked. Nothing is linked if the account was logged out meanwhile.
pub fn refresh(earlier: &str, token: &str) -> Result<()> {
    with_vault(|vault| {
        let index = read_index(vault)?;
        let Some(id) = locate(vault, &index, earlier)? else {
            return Ok(());
        };
        let mut saved = read_saved(vault, &id)?.unwrap_or_default();
        token.clone_into(&mut saved.token);
        write_saved(vault, &id, &saved)
    })
}

/// Keeps what the account switcher shows of the account `token` belongs to,
/// as the account just connected.
pub fn describe(token: &str, username: &str, name: &str, avatar: &str) -> Result<()> {
    with_vault(|vault| {
        let index = read_index(vault)?;
        match locate(vault, &index, token)? {
            Some(id) => describe_in(vault, &id, username, name, avatar),
            None => Ok(()),
        }
    })
}

/// The active account's login.
pub fn load() -> Result<String> {
    with_vault(|vault| {
        let index = read_index(vault)?;
        let saved = match index.active() {
            Some(id) => read_saved(vault, id)?,
            None => None,
        };
        match saved {
            Some(saved) if !saved.token.is_empty() => Ok(saved.token),
            _ => Err(NotLinked.into()),
        }
    })
}

/// How the active account was linked: [`Origin::Unknown`] when none is, or
/// Icebreak can't tell.
pub fn origin() -> Origin {
    with_vault(|vault| match read_index(vault)?.active() {
        Some(id) => origin_in_vault(vault, id),
        None => Ok(Origin::Unknown),
    })
    .unwrap_or(Origin::Unknown)
}

/// How the account `id` was linked, whichever is active.
pub fn origin_of(id: &str) -> Origin {
    with_vault(|vault| origin_in_vault(vault, id)).unwrap_or(Origin::Unknown)
}

pub(super) fn origin_in_vault(vault: &dyn Vault, id: &str) -> Result<Origin> {
    Ok(read_saved(vault, id)?.map_or(Origin::Unknown, |saved| Origin::named(&saved.linked)))
}

/// The login of the account `id`, whichever is active.
pub fn token_of(id: &str) -> Result<String> {
    with_vault(|vault| match read_saved(vault, id)? {
        Some(saved) if !saved.token.is_empty() => Ok(saved.token),
        _ => Err(NotLinked.into()),
    })
}

/// The accounts linked on this device, in the order they were linked, and
/// which is active.
pub fn listing() -> Result<Listing> {
    with_vault(listing_in)
}

/// Makes the account `id` the active one, which [`load`] gives from then on.
pub fn switch(id: &str) -> Result<()> {
    with_vault(|vault| {
        let mut index = read_index(vault)?;
        if !index.ids.iter().any(|other| other == id) {
            bail!("That account isn't linked on this device.");
        }
        index.active = Some(id.to_owned());
        write_index(vault, &index)
    })
}

/// Forgets the account `id`, and the files kept for it if it was the active
/// one. The active account after is the first left if it was, and none if
/// that was the last; otherwise it's the one that was.
pub fn forget_account(id: &str) -> Result<Option<String>> {
    let (was_active, active) = with_vault(|vault| forget_in(vault, id))?;
    if was_active {
        crate::cache::forget();
    }
    Ok(active)
}

/// The key [`crate::cache`] encrypts its files with, made the first time.
/// With the test server, always the same one, so what a run kept shows in
/// the next, as with Discord.
pub(crate) fn cache_key() -> Result<crate::cache::Key> {
    if icebreak_discord_proto::client::test_server().is_some() {
        return Ok([7; 32]);
    }
    // Without a keyring the key is in the file with the logins, beside what
    // it encrypts: the files are then as private as that one, no more.
    if InFile::chosen().is_some() || icebreak_model::secrets::installed().is_some() {
        return with_vault(|vault| {
            if let Some(key) = vault
                .read(CACHE_KEY)?
                .and_then(|hex| crate::cache::read_key(&hex))
            {
                return Ok(key);
            }
            let key = crate::cache::new_key();
            vault.write(CACHE_KEY, &crate::cache::write_key(&key))?;
            Ok(key)
        });
    }
    // A key kept under the name an earlier version used moves to this one first.
    let _ = carried::Carried::new(
        Os(SERVICE),
        Os(icebreak_discord_proto::legacy::KEYRING_SERVICE),
    )
    .read(CACHE_KEY);
    let entry = named(SERVICE, CACHE_KEY)?;
    match entry.get_password() {
        Ok(hex) => {
            if let Some(key) = crate::cache::read_key(&hex) {
                return Ok(key);
            }
        }
        Err(keyring::Error::NoEntry) => {}
        Err(error) => {
            return Err(refused(
                &error,
                "could not read the cache key from the OS credential store",
            ));
        }
    }
    // None yet, or one that isn't a key: what it encrypted can't be read.
    let key = crate::cache::new_key();
    entry
        .set_password(&crate::cache::write_key(&key))
        .map_err(|error| {
            refused(
                &error,
                "could not save the cache key in the OS credential store",
            )
        })?;
    Ok(key)
}

/// Forgets every account on this device, and the files kept for them.
pub fn forget() -> Result<()> {
    crate::cache::forget();
    with_vault(|vault| {
        for id in read_index(vault)?.ids {
            vault.delete(&account_name(&id))?;
        }
        for name in [INDEX, ACCOUNT, EARLIER_ACCOUNT, ORIGIN, CACHE_KEY] {
            vault.delete(name)?;
        }
        Ok(())
    })
}

/// Accept the header value as copied from browser developer tools, with or
/// without surrounding quotes or whitespace.
pub fn clean(token: &str) -> Result<String> {
    let token = token.trim().trim_matches(['"', '\'']).trim();
    if token.is_empty() || token.contains(char::is_whitespace) {
        bail!("That doesn't look like a Discord token.");
    }
    Ok(token.to_owned())
}
