//! Entries that belong in one row, and what an entry was done to.

use super::*;
/// What the open server knows, for naming the channels, roles and emoji
/// entries refer to.
pub struct Known<'a> {
    pub app: &'a Application,
    pub server: &'a str,
}

impl Known<'_> {
    pub fn guild(&self) -> String {
        self.app
            .state
            .servers
            .iter()
            .find(|known| known.id == self.server)
            .map(|known| known.name.clone())
            .unwrap_or_default()
    }

    /// A channel as Discord's log names it: `#name` for one that holds
    /// messages, `name` for a voice channel, category or thread.
    pub fn channel(&self, id: &str) -> Option<String> {
        #[cfg(feature = "discord")]
        if let Some((server, _, _)) = self.app.discord_place(self.server) {
            if let Some(channel) = server.text_channels.iter().find(|channel| channel.id == id) {
                return Some(format!("#{}", channel.name));
            }
            return server
                .voice_channels
                .iter()
                .chain(server.threads.iter())
                .find(|channel| channel.id == id)
                .map(|channel| channel.name.clone())
                .or_else(|| {
                    server
                        .categories
                        .get(id)
                        .map(|category| category.name.clone())
                });
        }
        let _ = id;
        None
    }

    pub fn role(&self, id: &str) -> Option<String> {
        #[cfg(feature = "discord")]
        if let Some((server, _, _)) = self.app.discord_place(self.server) {
            return server.role_names.get(id).cloned();
        }
        let _ = id;
        None
    }

    pub fn emoji(&self, id: &str) -> Option<String> {
        #[cfg(feature = "discord")]
        if let Some((server, _, _)) = self.app.discord_place(self.server) {
            return server
                .emojis
                .iter()
                .find(|emoji| emoji.id == id)
                .map(|emoji| emoji.name.clone());
        }
        let _ = id;
        None
    }

    /// The server's id, as Discord has it.
    pub fn guild_id(&self) -> &str {
        discord::parse_server(self.server).unwrap_or_default()
    }
}

/// Entries shown as one row: the oldest, when the newest was, and all
/// their changes, oldest first, each entry's reason before its changes.
pub struct Group {
    pub entry: AuditEntry,
    pub end: u64,
    pub merged: usize,
    pub changes: Vec<AuditChange>,
}

/// When a snowflake was made, in Unix seconds.
pub fn seconds(id: &str) -> u64 {
    id.parse::<u64>()
        .map_or(0, |id| ((id >> 22) + DISCORD_EPOCH) / 1000)
}

/// Puts a page's entries, newest first, into rows, oldest first, as
/// Discord's client groups them.
pub fn group(entries: Vec<AuditEntry>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for mut entry in entries.into_iter().rev() {
        let mut changes = Vec::with_capacity(entry.changes.len() + 1);
        if let Some(reason) = entry.reason.take() {
            changes.push(change("reason", Value::String(reason)));
        }
        changes.append(&mut entry.changes);
        let option = |key: &str| entry.options[key].clone();
        match entry.action {
            21 => {
                let days = match option("delete_member_days") {
                    Value::Null => Value::from(1),
                    days => days,
                };
                changes.push(change("prune_delete_days", days));
            }
            143 => changes.push(change(
                "triggered_rule_name",
                option("auto_moderation_rule_name"),
            )),
            192 => changes.push(change("status", option("status"))),
            _ => {}
        }
        let time = seconds(&entry.id);
        if let Some(last) = groups.last_mut()
            && groupable(entry.action)
            && last.entry.action == entry.action
            && last.entry.target == entry.target
            && last.entry.user == entry.user
            && last.entry.options == entry.options
            && time.saturating_sub(seconds(&last.entry.id)) < GROUP_SECONDS
            && last.merged < GROUP_MOST
        {
            last.end = time;
            last.merged += 1;
            last.changes.append(&mut changes);
            continue;
        }
        groups.push(Group {
            entry,
            end: time,
            merged: 0,
            changes,
        });
    }
    groups
}

pub fn change(key: &str, new: Value) -> AuditChange {
    AuditChange {
        key: key.to_owned(),
        old: Value::Null,
        new,
    }
}

/// Whether entries of an action may share a row.
pub fn groupable(action: u16) -> bool {
    !matches!(
        action,
        40..=42 | 72..=75 | 26 | 27 | 16 | 33 | 28 | 121 | 21
    )
}

/// What an action did, as Discord's client colours it.
pub fn kind(action: u16) -> AuditKind {
    match action {
        10 | 13 | 23 | 28 | 30 | 40 | 50 | 60 | 74 | 80 | 83 | 90 | 100 | 110 | 130 | 140 | 163
        | 166 | 171 | 190 | 192 | 200 => AuditKind::Create,
        12 | 15 | 20 | 21 | 22 | 27 | 32 | 42 | 52 | 62 | 72 | 73 | 75 | 82 | 85 | 92 | 102
        | 112 | 132 | 142 | 143 | 165 | 172 | 193 | 202 => AuditKind::Delete,
        _ => AuditKind::Update,
    }
}

/// What kind of thing an action is done to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Guild,
    Channel,
    Overwrite,
    User,
    Role,
    Invite,
    Webhook,
    Emoji,
    Sticker,
    Integration,
    Stage,
    Event,
    EventException,
    Thread,
    Command,
    Soundboard,
    AutoMod,
    Prompt,
    Onboarding,
    Home,
    HomeSettings,
    VoiceStatus,
    Verification,
    Profile,
}

pub fn target(action: u16) -> Target {
    match action {
        10..=12 | 16 | 73 => Target::Channel,
        13..=15 => Target::Overwrite,
        20..=28 | 72 | 74 | 75 | 143..=146 => Target::User,
        30..=33 => Target::Role,
        40..=42 => Target::Invite,
        50..=52 => Target::Webhook,
        60..=62 => Target::Emoji,
        80..=82 => Target::Integration,
        83..=85 => Target::Stage,
        90..=92 => Target::Sticker,
        100..=102 => Target::Event,
        110..=112 => Target::Thread,
        121 => Target::Command,
        130..=132 => Target::Soundboard,
        140..=142 => Target::AutoMod,
        163..=165 => Target::Prompt,
        166 | 167 => Target::Onboarding,
        171 | 172 => Target::Home,
        190 | 191 => Target::HomeSettings,
        192 | 193 => Target::VoiceStatus,
        200..=202 => Target::EventException,
        210 => Target::Verification,
        211 => Target::Profile,
        _ => Target::Guild,
    }
}

/// The name a deleting entry gives what it deleted, `#name` for a
/// channel that held messages.
pub fn deleted_name(entry: &AuditEntry) -> Option<String> {
    let old = |key: &str| {
        entry
            .changes
            .iter()
            .find(|change| change.key == key)
            .map(|change| &change.old)
    };
    let name = old("name").or_else(|| old("title"))?.as_str()?;
    let texty = old("type")
        .and_then(Value::as_u64)
        .is_some_and(|kind| matches!(kind, 0 | 5 | 15 | 16));
    Some(if target(entry.action) == Target::Channel && texty {
        format!("#{name}")
    } else {
        name.to_owned()
    })
}

/// A value as a template shows it.
pub fn shown(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

pub fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// An ISO time as Unix seconds.
pub fn iso_seconds(value: &Value) -> Option<u64> {
    let time = chrono::DateTime::parse_from_rfc3339(value.as_str()?).ok()?;
    u64::try_from(time.timestamp()).ok()
}

pub fn t(text: impl Into<String>) -> Piece {
    Piece::Text(text.into())
}

pub fn b(text: impl Into<String>) -> Piece {
    Piece::Bold(text.into())
}

/// `one` for one, else `other`, with `#` for the number, as Discord's
/// plurals.
pub fn plural(count: u64, one: &str, other: &str) -> String {
    if count == 1 { one } else { other }.replace('#', &count.to_string())
}

/// The names of the permissions in `bits`, in Discord's order: a channel's
/// say "Manage Channel" and "View Channel".
pub fn permission_names(bits: u64, channel: bool) -> Vec<String> {
    PERMISSION_NAMES
        .iter()
        .filter(|(bit, _)| bits & (1 << bit) != 0)
        .map(|&(bit, name)| match (bit, channel) {
            (4, true) => icebreak_text::i18n::tr("Manage Channel").to_owned(),
            (10, true) => icebreak_text::i18n::tr("View Channel").to_owned(),
            _ => icebreak_text::i18n::tr(name).to_owned(),
        })
        .collect()
}
