use super::*;

/// A login as Discord makes them: the user id first, in base64.
fn login(id: &str, rest: &str) -> String {
    format!("{}.{rest}", STANDARD_NO_PAD.encode(id))
}

fn ids(vault: &dyn Vault) -> Vec<String> {
    listing_in(vault)
        .unwrap()
        .accounts
        .into_iter()
        .map(|account| account.id)
        .collect()
}

#[test]
fn a_missing_or_locked_keyring_says_what_to_do_on_linux() {
    let locked = || keyring::Error::NoStorageAccess("locked".into());
    let trouble = |error: &keyring::Error| {
        refused(error, "could not save the login")
            .downcast_ref::<KeyringTrouble>()
            .copied()
    };
    if cfg!(target_os = "linux") {
        assert_eq!(
            trouble(&keyring::Error::NoDefaultStore),
            Some(KeyringTrouble::Missing)
        );
        assert_eq!(trouble(&locked()), Some(KeyringTrouble::Locked));
    } else {
        assert_eq!(trouble(&keyring::Error::NoDefaultStore), None);
        assert_eq!(trouble(&locked()), None);
    }
    // Anything else keeps the words of what was being done.
    let other = refused(
        &keyring::Error::TooLong("secret".into(), 4),
        "could not save the login",
    );
    assert_eq!(other.to_string(), "could not save the login");
}

/// Secrets in a map, as the app's own store keeps them.
#[derive(Default)]
struct Mine(Memory);

impl icebreak_model::secrets::Secrets for Mine {
    fn read(&self, name: &str) -> Result<Option<String>> {
        self.0.read(name)
    }
    fn write(&self, name: &str, value: &str) -> Result<()> {
        self.0.write(name, value)
    }
    fn delete(&self, name: &str) -> Result<()> {
        self.0.delete(name)
    }
}

#[test]
fn a_store_the_app_brings_keeps_the_logins() {
    let mine: &'static Mine = Box::leak(Box::default());
    let vault = Installed(mine);
    let first = login("100000000000000001", "a.b");
    link(&vault, &first, true, Some(Origin::Pasted)).unwrap();
    assert_eq!(ids(&vault), ["100000000000000001"]);
    // What went through it is in the app's store, under the same names.
    assert!(
        Vault::read(&mine.0, &account_name("100000000000000001"))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        read_saved(&vault, "100000000000000001")
            .unwrap()
            .unwrap()
            .token,
        first
    );
    forget_in(&vault, "100000000000000001").unwrap();
    assert!(ids(&vault).is_empty());
}

#[test]
fn a_file_keeps_the_logins_for_its_owner_only() {
    let folder = tempfile::tempdir().unwrap();
    let file = InFile(folder.path().join("discord-logins.json"));
    file.replace(&HashMap::new()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file.0).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    // It links, lists and forgets accounts as the keyring does.
    let first = login("100000000000000001", "a.b");
    link(&file, &first, true, Some(Origin::Qr)).unwrap();
    link(&file, &login("100000000000000002", "c.d"), false, None).unwrap();
    assert_eq!(ids(&file), ["100000000000000001", "100000000000000002"]);
    assert_eq!(
        read_saved(&file, "100000000000000001")
            .unwrap()
            .unwrap()
            .token,
        first
    );
    file.write(CACHE_KEY, "00").unwrap();
    forget_in(&file, "100000000000000001").unwrap();
    assert_eq!(ids(&file), ["100000000000000002"]);
    assert_eq!(file.read(CACHE_KEY).unwrap().as_deref(), Some("00"));
    file.delete(CACHE_KEY).unwrap();
    assert_eq!(file.read(CACHE_KEY).unwrap(), None);
    // Opened up to other users, it's refused and not read.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file.0, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(file.read(INDEX).is_err());
    }
}

#[test]
fn cleans_copied_header_values() {
    assert_eq!(clean("  \"abc.def.ghi\"\n").unwrap(), "abc.def.ghi");
    assert!(clean("   ").is_err());
    assert!(clean("Bearer abc").is_err());
}

#[test]
fn names_an_account_by_the_user_id_in_its_login() {
    assert_eq!(
        id_of(&login("1400000000000000001", "abc.def")),
        "1400000000000000001"
    );
    // Not a login of Discord's: a stable name of its own.
    let test = id_of("icebreak-test-token");
    assert!(test.starts_with("login-"));
    assert_eq!(test, id_of("icebreak-test-token"));
    assert_ne!(test, id_of("icebreak-test-token-two"));
}

#[test]
fn a_migrated_login_is_listed_without_a_profile_until_described() {
    let vault = Memory::default();
    let token = login("1400000000000000001", "abc.def");
    vault.write(ACCOUNT, &token).unwrap();
    let listed = listing_in(&vault).unwrap();
    assert_eq!(listed.active.as_deref(), Some("1400000000000000001"));
    let [account] = listed.accounts.as_slice() else {
        panic!("one account");
    };
    assert_eq!(account.id, "1400000000000000001");
    assert!(account.username.is_empty() && account.name.is_empty() && account.avatar.is_empty());
    assert!(vault.read(ACCOUNT).unwrap().is_none(), "moved, not copied");

    // What the connection says of the account is kept with it, and kept
    // current when it changes.
    let id = locate(&vault, &read_index(&vault).unwrap(), &token)
        .unwrap()
        .unwrap();
    describe_in(
        &vault,
        &id,
        "derfayberr",
        "Fayber",
        "https://cdn.test/a.png",
    )
    .unwrap();
    describe_in(
        &vault,
        &id,
        "derfayberr",
        "Fabian",
        "https://cdn.test/a.png",
    )
    .unwrap();
    let account = &listing_in(&vault).unwrap().accounts[0];
    assert_eq!(
        (
            account.username.as_str(),
            account.name.as_str(),
            account.avatar.as_str()
        ),
        ("derfayberr", "Fabian", "https://cdn.test/a.png")
    );
    assert_eq!(read_saved(&vault, &id).unwrap().unwrap().token, token);
}

#[test]
fn links_accounts_and_the_last_linked_is_active() {
    let vault = Memory::default();
    assert_eq!(listing_in(&vault).unwrap(), Listing::default());
    let (first, second) = (
        login("100000000000000001", "a"),
        login("100000000000000002", "b"),
    );
    link(&vault, &first, true, None).unwrap();
    link(&vault, &second, true, None).unwrap();
    let listing = listing_in(&vault).unwrap();
    assert_eq!(listing.active.as_deref(), Some("100000000000000002"));
    assert_eq!(ids(&vault), ["100000000000000001", "100000000000000002"]);
}

#[test]
fn linking_an_account_again_takes_its_new_login_and_activates_it() {
    let vault = Memory::default();
    link(&vault, &login("100000000000000001", "old"), true, None).unwrap();
    link(&vault, &login("100000000000000002", "b"), true, None).unwrap();
    link(&vault, &login("100000000000000001", "new"), true, None).unwrap();
    assert_eq!(ids(&vault).len(), 2, "one account, not two");
    let listing = listing_in(&vault).unwrap();
    assert_eq!(listing.active.as_deref(), Some("100000000000000001"));
    let saved = read_saved(&vault, "100000000000000001").unwrap().unwrap();
    assert_eq!(saved.token, login("100000000000000001", "new"));
}

#[test]
fn describes_an_account_for_the_switcher() {
    let vault = Memory::default();
    let token = login("100000000000000001", "a");
    let id = link(&vault, &token, true, None).unwrap();
    assert_eq!(listing_in(&vault).unwrap().accounts[0].name, "");
    describe_in(&vault, &id, "ann", "Ann", "https://cdn/ann.png").unwrap();
    let account = listing_in(&vault).unwrap().accounts.remove(0);
    assert_eq!(
        (
            account.username.as_str(),
            account.name.as_str(),
            account.avatar.as_str()
        ),
        ("ann", "Ann", "https://cdn/ann.png")
    );
    // An account that isn't linked isn't made by describing it.
    describe_in(&vault, "100000000000000009", "x", "X", "").unwrap();
    assert_eq!(ids(&vault).len(), 1);
}

#[test]
fn a_refreshed_login_keeps_its_account_in_place() {
    let vault = Memory::default();
    // Logins that don't spell an id are named by a hash of the first, which
    // the refreshed one doesn't match: it is found by the login it replaces.
    let id = link(&vault, "first-login", true, None).unwrap();
    link(&vault, "other-login", true, None).unwrap();
    let index = read_index(&vault).unwrap();
    assert_eq!(
        locate(&vault, &index, "first-login").unwrap(),
        Some(id.clone())
    );
    let mut saved = read_saved(&vault, &id).unwrap().unwrap();
    saved.token = "refreshed-login".into();
    write_saved(&vault, &id, &saved).unwrap();
    let index = read_index(&vault).unwrap();
    assert_eq!(locate(&vault, &index, "refreshed-login").unwrap(), Some(id));
    // The active account stays the one that was.
    assert_eq!(index.active(), Some(id_of("other-login").as_str()));
}

#[test]
fn forgetting_the_active_account_activates_the_first_left() {
    let vault = Memory::default();
    for number in 1..=3 {
        link(
            &vault,
            &login(&format!("10000000000000000{number}"), "x"),
            true,
            None,
        )
        .unwrap();
    }
    // Not the active one: it stays active.
    let (was_active, active) = forget_in(&vault, "100000000000000001").unwrap();
    assert!(!was_active);
    assert_eq!(active.as_deref(), Some("100000000000000003"));
    // The active one: the first left takes over.
    let (was_active, active) = forget_in(&vault, "100000000000000003").unwrap();
    assert!(was_active);
    assert_eq!(active.as_deref(), Some("100000000000000002"));
    let (_, active) = forget_in(&vault, "100000000000000002").unwrap();
    assert_eq!(active, None);
    assert_eq!(listing_in(&vault).unwrap(), Listing::default());
    assert!(read_saved(&vault, "100000000000000002").unwrap().is_none());
}

#[test]
fn moves_the_login_linked_before_accounts_were_several() {
    let vault = Memory::default();
    let token = login("100000000000000001", "a");
    vault.write(ACCOUNT, &token).unwrap();
    let listing = listing_in(&vault).unwrap();
    assert_eq!(listing.active.as_deref(), Some("100000000000000001"));
    assert_eq!(listing.accounts.len(), 1);
    assert!(vault.read(ACCOUNT).unwrap().is_none(), "moved, not copied");
    assert_eq!(
        read_saved(&vault, "100000000000000001")
            .unwrap()
            .unwrap()
            .token,
        token
    );
    // The first probe's login moves the same way.
    let vault = Memory::default();
    vault.write(EARLIER_ACCOUNT, &token).unwrap();
    assert_eq!(listing_in(&vault).unwrap().accounts.len(), 1);
    assert!(vault.read(EARLIER_ACCOUNT).unwrap().is_none());
}

#[test]
fn the_active_account_is_the_first_when_the_one_set_is_gone() {
    let index = Index {
        active: Some("gone".into()),
        ids: vec!["a".into(), "b".into()],
    };
    assert_eq!(index.active(), Some("a"));
    assert_eq!(Index::default().active(), None);
}

#[test]
fn only_icebreaks_own_login_ends_its_session() {
    assert!(Origin::Qr.ends_session());
    assert!(Origin::Password.ends_session());
    assert!(!Origin::Pasted.ends_session());
    assert!(!Origin::Unknown.ends_session());
}

#[test]
fn reads_how_a_login_was_linked() {
    for origin in [Origin::Qr, Origin::Password, Origin::Pasted] {
        let kept = marker(origin, "abc.def.ghi");
        assert_eq!(origin_in(kept.as_deref(), "abc.def.ghi"), origin);
        assert_eq!(Origin::named(origin.name()), origin);
    }
    assert_eq!(marker(Origin::Unknown, "abc.def.ghi"), None);
    assert_eq!(Origin::named(""), Origin::Unknown);
}

#[test]
fn a_login_without_a_marker_of_its_own_is_unknown() {
    // Linked before Icebreak kept how.
    assert_eq!(origin_in(None, "abc.def.ghi"), Origin::Unknown);
    // A marker left beside another login.
    let other = marker(Origin::Qr, "old.login.here");
    assert_eq!(origin_in(other.as_deref(), "abc.def.ghi"), Origin::Unknown);
    // One that can't be read.
    assert_eq!(origin_in(Some("qr"), "abc.def.ghi"), Origin::Unknown);
    let hash = marker(Origin::Qr, "abc.def.ghi").unwrap();
    let odd = hash.replacen("qr", "phone", 1);
    assert_eq!(origin_in(Some(&odd), "abc.def.ghi"), Origin::Unknown);
}

#[test]
fn each_account_keeps_how_it_was_linked() {
    let vault = Memory::default();
    let (qr, pasted) = (
        login("100000000000000001", "a"),
        login("100000000000000002", "b"),
    );
    let qr_id = link(&vault, &qr, true, Some(Origin::Qr)).unwrap();
    let pasted_id = link(&vault, &pasted, true, Some(Origin::Pasted)).unwrap();
    assert_eq!(origin_in_vault(&vault, &qr_id).unwrap(), Origin::Qr);
    assert_eq!(origin_in_vault(&vault, &pasted_id).unwrap(), Origin::Pasted);

    // A login Discord refreshed keeps how its account was linked, and so
    // does linking it again without saying how.
    let mut saved = read_saved(&vault, &qr_id).unwrap().unwrap();
    saved.token = login("100000000000000001", "refreshed");
    write_saved(&vault, &qr_id, &saved).unwrap();
    link(&vault, &login("100000000000000001", "again"), false, None).unwrap();
    assert_eq!(origin_in_vault(&vault, &qr_id).unwrap(), Origin::Qr);
    // Linking it again by pasting its token makes it a pasted one.
    link(
        &vault,
        &login("100000000000000001", "c"),
        false,
        Some(Origin::Pasted),
    )
    .unwrap();
    assert_eq!(origin_in_vault(&vault, &qr_id).unwrap(), Origin::Pasted);
    // One linked without saying how is unknown, and so is one not linked.
    let other = link(&vault, &login("100000000000000003", "d"), false, None).unwrap();
    assert_eq!(origin_in_vault(&vault, &other).unwrap(), Origin::Unknown);
    assert_eq!(
        origin_in_vault(&vault, "100000000000000009").unwrap(),
        Origin::Unknown
    );
}

#[test]
fn the_moved_login_keeps_how_it_was_linked() {
    let token = login("100000000000000001", "a");
    let moved = |marker: Option<String>| {
        let vault = Memory::default();
        vault.write(ACCOUNT, &token).unwrap();
        if let Some(marker) = marker {
            vault.write(ORIGIN, &marker).unwrap();
        }
        let id = listing_in(&vault).unwrap().active.unwrap();
        assert!(vault.read(ORIGIN).unwrap().is_none(), "moved, not copied");
        origin_in_vault(&vault, &id).unwrap()
    };
    assert_eq!(moved(marker(Origin::Qr, &token)), Origin::Qr);
    assert_eq!(moved(marker(Origin::Pasted, &token)), Origin::Pasted);
    // Linked before Icebreak kept how: as a pasted one, its session stays.
    assert_eq!(moved(None), Origin::Unknown);
    // A marker for another login doesn't count.
    assert_eq!(moved(marker(Origin::Qr, "another.login")), Origin::Unknown);
}
