use super::*;

/// Every entry of the rail in order, as its settings list them: the servers
/// `joined` that `list` doesn't place come first.
fn entries<'a>(list: &ServerList, joined: impl Iterator<Item = &'a str>) -> Vec<Folder> {
    let placed: std::collections::HashSet<_> = list.order.iter().map(String::as_str).collect();
    let mut membership = std::collections::HashMap::new();
    for (index, folder) in list.folders.iter().enumerate() {
        for id in &folder.servers {
            membership.insert(id.as_str(), index);
        }
    }
    let mut ordered: Vec<&str> = joined
        .filter(|id| !placed.contains(id) && id.parse::<u64>().is_ok())
        .collect();
    ordered.extend(list.order.iter().map(String::as_str));
    let mut entries = Vec::new();
    let mut emitted = std::collections::HashSet::new();
    for id in ordered {
        if let Some(&index) = membership.get(id) {
            if emitted.insert(index) {
                entries.push(list.folders[index].clone());
            }
        } else {
            entries.push(Folder {
                servers: vec![id.to_owned()],
                ..Folder::default()
            });
        }
    }
    entries
}

fn write(entries: &[Folder]) -> Option<String> {
    write_server_list(entries)
        .inspect_err(|error| tracing::warn!(%error, "could not encode the server list"))
        .ok()
}

/// Builds a patch that names and colours a folder; none for one that isn't
/// there, or already has both.
pub fn edit_folder<'a>(
    list: &ServerList,
    joined: impl Iterator<Item = &'a str>,
    folder: &str,
    name: Option<&str>,
    color: Option<u32>,
) -> Option<String> {
    let mut entries = entries(list, joined);
    let entry = entries
        .iter_mut()
        .find(|entry| !entry.id.is_empty() && entry.id == folder)?;
    if entry.name.as_deref() == name && entry.color == color {
        return None;
    }
    entry.name = name.map(str::to_owned);
    entry.color = color;
    write(&entries)
}

/// Builds a patch that moves a server. With `before` set, insert beside the
/// target. Otherwise, put the server into the target's folder.
pub fn file_server<'a>(
    list: &ServerList,
    joined: impl Iterator<Item = &'a str>,
    server: &str,
    source_folder: bool,
    target: &str,
    folder: bool,
    before: Option<bool>,
) -> Option<String> {
    if source_folder == folder && server == target {
        return None;
    }
    let mut entries = entries(list, joined);
    let destination = entries.iter().position(|entry| {
        if folder {
            entry.id == target
        } else {
            entry.servers.iter().any(|id| id == target)
        }
    })?;
    if source_folder {
        let before = before?;
        let source = entries.iter().position(|entry| entry.id == server)?;
        if source == destination {
            return None;
        }
        let index = destination + usize::from(!before) - usize::from(source < destination);
        if index == source {
            return None;
        }
        let entry = entries.remove(source);
        entries.insert(index, entry);
        return write(&entries);
    }
    let source = entries
        .iter()
        .position(|entry| entry.servers.iter().any(|id| id == server))?;
    if let Some(before) = before {
        let nested = !folder && !entries[destination].id.is_empty();
        entries[source].servers.retain(|id| id != server);
        if nested {
            let servers = &mut entries[destination].servers;
            let index = servers.iter().position(|id| id == target)?;
            servers.insert(index + usize::from(!before), server.to_owned());
        } else {
            entries.insert(
                destination + usize::from(!before),
                Folder {
                    servers: vec![server.to_owned()],
                    ..Folder::default()
                },
            );
        }
        entries.retain(|entry| !entry.servers.is_empty());
        return write(&entries);
    }
    if source == destination {
        return None;
    }
    if entries[destination].id.is_empty() {
        let id = loop {
            let id = rand::random::<u32>().to_string();
            if id != "0" && entries.iter().all(|entry| entry.id != id) {
                break id;
            }
        };
        entries[destination].id = id;
    }
    entries[source].servers.retain(|id| id != server);
    entries[destination].servers.push(server.to_owned());
    if entries[source].servers.is_empty() {
        entries.remove(source);
    }
    write(&entries)
}

/// The values of a repeated `fixed64` field: packed, or one by one.
pub(super) fn fixed64s(value: Field<'_>) -> Vec<u64> {
    match value {
        Field::Fixed64(value) => vec![value],
        Field::Bytes(packed) => packed
            .as_chunks::<8>()
            .0
            .iter()
            .copied()
            .map(u64::from_le_bytes)
            .collect(),
        _ => Vec::new(),
    }
}

/// The settings' `status` as they hold it, its bytes, when they have one:
/// what a write of it starts from.
pub fn status_field(encoded: &str) -> Option<Vec<u8>> {
    let data = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    message(&data, STATUS).map(<[u8]>::to_vec)
}

/// Base64 settings holding `status` alone, as a PATCH sends them: Discord
/// puts each top-level field it carries in place of the old one, and resets
/// what that field leaves out, so `status` always goes whole.
pub fn encode_status(status: &[u8]) -> String {
    let mut settings = Vec::new();
    put_bytes(&mut settings, STATUS, status);
    base64::engine::general_purpose::STANDARD.encode(settings)
}

/// `current`, the settings' `status`, with its field `number` set to
/// `value`, or left out with `None`, and the fields in `stale` taken out;
/// the rest as it was, unknown fields too, as Discord's client keeps them.
pub(super) fn with_status_field(
    current: &[u8],
    number: u64,
    value: Option<&[u8]>,
    stale: &[u64],
) -> Vec<u8> {
    let mut status = Vec::new();
    for (field, kept) in fields(current) {
        if field != number && !stale.contains(&field) {
            put_field(&mut status, field, &kept);
        }
    }
    if let Some(value) = value {
        put_bytes(&mut status, number, value);
    }
    status
}

/// `current`, the settings' `status`, with the custom status set, or left
/// out to clear it with `None`, as Discord's client clears it. A new one
/// says when it was set, `now_ms`, as the client's does.
pub fn write_custom(current: &[u8], custom: Option<&CustomStatus>, now_ms: u64) -> Vec<u8> {
    let message = custom.map(|custom| {
        let mut message = Vec::new();
        put_bytes(&mut message, CUSTOM_TEXT, custom.text.as_bytes());
        if let Some(id) = custom
            .emoji_id
            .as_deref()
            .and_then(|id| id.parse::<u64>().ok())
        {
            put_fixed64(&mut message, CUSTOM_EMOJI_ID, id);
        }
        if let Some(name) = &custom.emoji_name {
            put_bytes(&mut message, CUSTOM_EMOJI_NAME, name.as_bytes());
        }
        if let Some(at) = custom.expires_at_ms {
            put_fixed64(&mut message, CUSTOM_EXPIRES, at);
        }
        put_fixed64(&mut message, CUSTOM_CREATED, now_ms);
        message
    });
    with_status_field(current, STATUS_CUSTOM, message.as_deref(), &[])
}

/// `current`, the settings' `status`, with the status set: `online`,
/// `idle`, `dnd` or `invisible`. As in Discord's client it stays until
/// changed, the old one's end going with it, and says when it was set,
/// `now_ms`, or keeps when the same status was.
pub fn write_status(current: &[u8], status: &str, now_ms: u64) -> Vec<u8> {
    let mut wrapper = Vec::new();
    put_bytes(&mut wrapper, 1, status.as_bytes());
    let created = fields(current).find_map(|(number, value)| match value {
        Field::Bytes(created) if number == STATUS_CREATED => Some(created.to_vec()),
        _ => None,
    });
    let same = status_of(current).as_deref() == Some(status);
    let created = match created.filter(|_| same) {
        Some(created) => created,
        None => {
            let mut created = Vec::new();
            put_varint(&mut created, 1 << 3 | VARINT);
            put_varint(&mut created, now_ms);
            created
        }
    };
    let status = with_status_field(
        current,
        STATUS_STATUS,
        Some(&wrapper),
        &[STATUS_EXPIRES, STATUS_CREATED],
    );
    with_status_field(&status, STATUS_CREATED, Some(&created), &[])
}

/// The status `status`, the settings' field, holds, if any.
pub(super) fn status_of(status: &[u8]) -> Option<String> {
    fields(status).find_map(|(number, value)| match value {
        Field::Bytes(wrapper) if number == STATUS_STATUS => {
            fields(wrapper).find_map(|(number, value)| match value {
                Field::Bytes(text) if number == 1 => {
                    Some(String::from_utf8_lossy(text).into_owned())
                }
                _ => None,
            })
        }
        _ => None,
    })
}

/// `current`, the settings' `status`, sharing the game the account plays,
/// or not.
pub fn write_show_game(current: &[u8], shown: bool) -> Vec<u8> {
    let mut wrapper = Vec::new();
    if shown {
        put_varint(&mut wrapper, 1 << 3 | VARINT);
        put_varint(&mut wrapper, 1);
    }
    with_status_field(current, STATUS_SHOW_GAME, Some(&wrapper), &[])
}

/// Per-server privacy restriction lists from `PreloadedUserSettings.privacy`.
/// A server listed in a set has that setting turned off.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PrivacySettings {
    /// Servers where direct messages from members are disabled.
    #[serde(default)]
    pub restricted_guilds: Vec<String>,
    /// Servers where message requests from members are disabled.
    #[serde(default)]
    pub message_request_restricted_guilds: Vec<String>,
    /// Servers where activity status is hidden.
    #[serde(default)]
    pub activity_restricted_guilds: Vec<String>,
    /// Servers where members cannot join your activity without a request.
    #[serde(default)]
    pub activity_joining_restricted_guilds: Vec<String>,
}

/// Effective privacy settings for one server (true = allowed / enabled).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerPrivacy {
    pub direct_messages: bool,
    pub message_requests: bool,
    pub activity_status: bool,
    pub activity_joining: bool,
}

impl Default for ServerPrivacy {
    fn default() -> Self {
        Self {
            direct_messages: true,
            message_requests: true,
            activity_status: true,
            activity_joining: true,
        }
    }
}

impl PrivacySettings {
    /// The effective privacy switches for `guild`.
    pub fn for_server(&self, guild: &str) -> ServerPrivacy {
        let allowed = |restricted: &[String]| !restricted.iter().any(|id| id == guild);
        ServerPrivacy {
            direct_messages: allowed(&self.restricted_guilds),
            message_requests: allowed(&self.message_request_restricted_guilds),
            activity_status: allowed(&self.activity_restricted_guilds),
            activity_joining: allowed(&self.activity_joining_restricted_guilds),
        }
    }
}

/// The settings' `privacy` field as raw protobuf bytes, when present.
pub fn privacy_field(encoded: &str) -> Option<Vec<u8>> {
    let data = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    message(&data, PRIVACY).map(<[u8]>::to_vec)
}

/// Reads per-server privacy restrictions from base64 `PreloadedUserSettings`.
/// `None` when the update does not carry `privacy`.
pub fn read_privacy(encoded: &str) -> Option<PrivacySettings> {
    let data = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    let privacy = message(&data, PRIVACY)?;
    let mut parsed = PrivacySettings::default();
    for (number, value) in fields(privacy) {
        let target = match number {
            PRIVACY_RESTRICTED_GUILDS => &mut parsed.restricted_guilds,
            PRIVACY_ACTIVITY_RESTRICTED_GUILDS => &mut parsed.activity_restricted_guilds,
            PRIVACY_ACTIVITY_JOINING_RESTRICTED_GUILDS => {
                &mut parsed.activity_joining_restricted_guilds
            }
            PRIVACY_MESSAGE_REQUEST_RESTRICTED_GUILDS => {
                &mut parsed.message_request_restricted_guilds
            }
            _ => continue,
        };
        for id in fixed64s(value) {
            let id = id.to_string();
            if !target.contains(&id) {
                target.push(id);
            }
        }
    }
    Some(parsed)
}

/// Base64 `PreloadedUserSettings` carrying `privacy` alone, for PATCH.
pub fn encode_privacy(privacy: &[u8]) -> String {
    let mut settings = Vec::new();
    put_bytes(&mut settings, PRIVACY, privacy);
    base64::engine::general_purpose::STANDARD.encode(settings)
}

/// Updates `guild`'s entries across the four per-server restriction lists in
/// `current` (`PrivacySettings` bytes), preserving every other field untouched.
pub fn write_server_privacy(current: &[u8], guild: &str, privacy: ServerPrivacy) -> Vec<u8> {
    let Ok(guild_id) = guild.parse::<u64>() else {
        return current.to_vec();
    };
    let mut out = Vec::new();
    let mut lists = [Vec::<u64>::new(), Vec::new(), Vec::new(), Vec::new()];
    let field_nums = [
        PRIVACY_RESTRICTED_GUILDS,
        PRIVACY_MESSAGE_REQUEST_RESTRICTED_GUILDS,
        PRIVACY_ACTIVITY_RESTRICTED_GUILDS,
        PRIVACY_ACTIVITY_JOINING_RESTRICTED_GUILDS,
    ];
    for (field, value) in fields(current) {
        if let Some(slot) = field_nums.iter().position(|&n| n == field) {
            for id in fixed64s(value) {
                if !lists[slot].contains(&id) {
                    lists[slot].push(id);
                }
            }
        } else {
            put_field(&mut out, field, &value);
        }
    }
    let allowed = [
        privacy.direct_messages,
        privacy.message_requests,
        privacy.activity_status,
        privacy.activity_joining,
    ];
    for ((&field, list), allow) in field_nums.iter().zip(&mut lists).zip(allowed) {
        list.retain(|&id| id != guild_id);
        if !allow {
            list.push(guild_id);
        }
        if !list.is_empty() {
            let packed: Vec<u8> = list.iter().flat_map(|id| id.to_le_bytes()).collect();
            put_bytes(&mut out, field, &packed);
        }
    }
    out
}

/// The presence a session sends the gateway, in IDENTIFY or opcode 3: the
/// status, and the custom status as an activity unless it has ended.
/// `away` marks the session AFK, so Discord sends this account's
/// notifications to its phone, and may show an online status as idle.
pub fn presence(status: &str, custom: Option<&CustomStatus>, now_ms: u64, away: Away) -> Value {
    let activities: Vec<Value> = custom
        .filter(|custom| !custom.is_empty() && !custom.expired(now_ms))
        .map(|custom| {
            let mut activity = json!({"type": 4, "name": "Custom Status"});
            if !custom.text.is_empty() {
                activity["state"] = json!(custom.text);
            }
            if custom.emoji_name.is_some() || custom.emoji_id.is_some() {
                activity["emoji"] = json!({
                    "name": custom.emoji_name,
                    "id": custom.emoji_id,
                    "animated": false,
                });
            }
            activity
        })
        .into_iter()
        .collect();
    let status = match away.idle_since {
        Some(_) if status == "online" => "idle",
        _ => status,
    };
    json!({
        "status": status,
        "since": away.idle_since.unwrap_or(0),
        "activities": activities,
        "afk": away.afk,
    })
}

/// Nobody has used Icebreak for a while: as the web client decides it, from
/// [`Away::after`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Away {
    /// Away from the keyboard: Discord sends notifications to the phone.
    pub afk: bool,
    /// Shown idle since then, in Unix milliseconds.
    pub idle_since: Option<u64>,
}

/// The web client shows its account idle after 10 minutes without input.
pub(super) const IDLE_AFTER_MS: u64 = 10 * 60 * 1000;

/// The AFK timeout the settings hold when they say none, in seconds.
pub const AFK_TIMEOUT: u64 = 60;

impl Away {
    /// How a session is away when nobody has used Icebreak since
    /// `inactive_since`, in Unix milliseconds: AFK after the account's AFK
    /// timeout, at most 10 minutes, and idle after 10 minutes unless
    /// `show_idle` is off. A plugin's `idle_after_ms` (`presence.idle_options`)
    /// moves the idle moment, `Some(0)` never showing idle. Also returns when
    /// that next changes.
    pub fn after(
        inactive_since: Option<u64>,
        afk_timeout: u64,
        show_idle: bool,
        idle_after_ms: Option<u64>,
        now_ms: u64,
    ) -> (Self, Option<u64>) {
        let Some(since) = inactive_since else {
            return (Self::default(), None);
        };
        let show_idle = show_idle && idle_after_ms != Some(0);
        let afk_at = since + afk_timeout.saturating_mul(1000).min(IDLE_AFTER_MS);
        let idle_at = since.saturating_add(idle_after_ms.unwrap_or(IDLE_AFTER_MS));
        let away = Self {
            afk: now_ms >= afk_at,
            idle_since: (show_idle && now_ms >= idle_at).then_some(since),
        };
        let next = [afk_at, idle_at]
            .into_iter()
            .filter(|&at| at > now_ms && (show_idle || at == afk_at))
            .min();
        (away, next)
    }
}

pub(crate) enum Field<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

/// A protobuf message's fields, as far as they parse.
pub(crate) fn fields(mut data: &[u8]) -> impl Iterator<Item = (u64, Field<'_>)> {
    std::iter::from_fn(move || {
        let key = varint(&mut data)?;
        let value = match key & 7 {
            VARINT => Field::Varint(varint(&mut data)?),
            FIXED64 => {
                let (bytes, rest) = data.split_first_chunk::<8>()?;
                data = rest;
                Field::Fixed64(u64::from_le_bytes(*bytes))
            }
            BYTES => {
                let length = usize::try_from(varint(&mut data)?).ok()?;
                let bytes = data.get(..length)?;
                data = &data[length..];
                Field::Bytes(bytes)
            }
            FIXED32 => {
                let (bytes, rest) = data.split_first_chunk::<4>()?;
                data = rest;
                Field::Fixed32(u32::from_le_bytes(*bytes))
            }
            _ => return None,
        };
        Some((key >> 3, value))
    })
}

pub(crate) fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

pub(crate) fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

pub(crate) fn put_bytes(out: &mut Vec<u8>, number: u64, bytes: &[u8]) {
    put_varint(out, number << 3 | BYTES);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

pub(crate) fn put_fixed64(out: &mut Vec<u8>, number: u64, value: u64) {
    put_varint(out, number << 3 | FIXED64);
    out.extend_from_slice(&value.to_le_bytes());
}

pub(crate) fn put_fixed32(out: &mut Vec<u8>, number: u64, value: u32) {
    put_varint(out, number << 3 | FIXED32);
    out.extend_from_slice(&value.to_le_bytes());
}

/// Writes a field as [`fields`] read it, to keep it as it was.
pub(crate) fn put_field(out: &mut Vec<u8>, number: u64, field: &Field<'_>) {
    match *field {
        Field::Varint(value) => {
            put_varint(out, number << 3 | VARINT);
            put_varint(out, value);
        }
        Field::Fixed64(value) => put_fixed64(out, number, value),
        Field::Bytes(bytes) => put_bytes(out, number, bytes),
        Field::Fixed32(value) => put_fixed32(out, number, value),
    }
}
