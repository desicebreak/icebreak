use super::*;

/// Who is who, learned from the gateway and from messages.
#[derive(Default)]
pub struct Names {
    /// Display names by user id.
    pub(super) users: HashMap<Id, String>,
    /// Usernames by user id, such as `ann` for Ann.
    pub(super) usernames: HashMap<Id, String>,
    /// The bots and apps among them, which nobody invites to a server.
    pub(super) bots: HashSet<Id>,
    /// Server nicknames by server and user id.
    pub(super) nicknames: HashMap<(Id, Id), String>,
    /// Members whose server profile is known, with or without a nickname.
    pub(super) members: HashSet<(Id, Id)>,
    /// Avatar hashes by user id, of those who set one.
    pub(super) avatars: HashMap<Id, String>,
    /// The server tags of those who wear one, by user id.
    pub(super) tags: HashMap<Id, Tag>,
    /// Discord's own accounts, such as the one that sends its official
    /// messages, which a DM list marks.
    pub(super) officials: HashSet<Id>,
    /// Server avatar hashes by server and user id.
    pub(super) member_avatars: HashMap<(Id, Id), String>,
    /// The SKUs of the avatar decorations people equip, by user id.
    pub(super) decorations: HashMap<Id, Id>,
    /// The nameplates people equip, by user id.
    pub(super) nameplates: HashMap<Id, Plate>,
    /// What a member equips for one server alone, which shows there in place
    /// of what they equip everywhere, by server and user id.
    pub(super) member_decorations: HashMap<(Id, Id), Id>,
    pub(super) member_nameplates: HashMap<(Id, Id), Plate>,
    /// Display name styles, of those who have one, everywhere and per server.
    pub(super) styles: HashMap<Id, Style>,
    pub(super) member_styles: HashMap<(Id, Id), Style>,
    /// The addresses of collectibles' pictures by SKU, one for all who wear
    /// it and every message and row that shows them. The shop's size bounds it.
    pub(super) collectible_pictures: Mutex<HashMap<Id, Arc<str>>>,
    /// Members' roles by server and user id, for the colour of their name.
    /// Member lists and the core share each, rather than copying it.
    pub(super) roles: HashMap<(Id, Id), Arc<[String]>>,
    /// When members' timeouts end, in Unix milliseconds, by server and user
    /// id: only those timed out, while Icebreak runs.
    pub(super) timeouts: HashMap<(Id, Id), u64>,
    /// Since when members have boosted their server, in Unix milliseconds,
    /// by server and user id: only those boosting it, while Icebreak runs.
    pub(super) boosts: HashMap<(Id, Id), u64>,
    /// When members joined their server, in Unix milliseconds, by server and
    /// user id, where Discord's member objects say; none for one who left
    /// and rejoined.
    pub(super) joins: HashMap<(Id, Id), u64>,
    /// Where people are signed in, from a presence's `client_status`, by user
    /// id: only those a presence named while Icebreak runs.
    pub(super) platforms: HashMap<Id, Platforms>,
    /// Changes whenever a name, avatar or role of someone known changes, so
    /// what was shown with them can tell it's out of date. Someone new
    /// changes nothing shown, which was rendered after learning them.
    pub(super) version: u64,
    /// Changes whenever any field persisted in [`SavedNames`] changes,
    /// including newly learned users and eviction, so disk saves can skip
    /// re-serializing unchanged names.
    pub(super) save_version: u64,
    /// When each person was last learned or looked up, by user id, counted
    /// in `ticks`; those not seen for longest go first once there are too
    /// many. Looking up only reads, so these count atomically.
    pub(super) seen: HashMap<Id, AtomicU64>,
    pub(super) ticks: AtomicU64,
}

/// People whose names are kept, at most. Icebreak shows the authors of the
/// channels it keeps, 41 of up to 200 messages each, and 40 member lists of
/// 100 rows; every message Discord sends from any server teaches it one
/// more. One person in one server, with two roles, takes about 260 bytes.
pub(super) const KEPT_PEOPLE: usize = 20_000;

/// Only update a person's `seen` timestamp once `ticks` has moved at least
/// this far past it (small compared to `KEPT_PEOPLE / 4` eviction).
pub(super) const TOUCH_STEP: u64 = 64;

/// Sets `key` to `value`, or removes it for none; whether that changed it.
pub(super) fn changed<K: std::hash::Hash + Eq, V: PartialEq>(
    map: &mut HashMap<K, V>,
    key: K,
    value: Option<V>,
) -> bool {
    match value {
        Some(value) if map.get(&key) == Some(&value) => false,
        Some(value) => {
            map.insert(key, value);
            true
        }
        None => map.remove(&key).is_some(),
    }
}

/// Sets `key` to `value` without allocating when unchanged, or removes it for
/// none; whether that changed it.
pub(super) fn changed_str<K: std::hash::Hash + Eq>(
    map: &mut HashMap<K, String>,
    key: K,
    value: Option<&str>,
) -> bool {
    match value {
        Some(value) if map.get(&key).map(String::as_str) == Some(value) => false,
        Some(value) => {
            map.insert(key, value.to_owned());
            true
        }
        None => map.remove(&key).is_some(),
    }
}
