//! Words a page's rows, in Discord's templates.

mod change;
mod sides;
mod template;
mod title;

use super::*;
/// A line without items.
pub fn line(pieces: Vec<Piece>) -> AuditLine {
    AuditLine {
        words: Words::new(pieces),
        ..AuditLine::default()
    }
}

/// Words a page's rows.
pub struct Render<'a> {
    pub users: &'a HashMap<String, AuditUser>,
    pub actors: &'a [(String, AuditUser)],
    pub names: &'a HashMap<String, String>,
    pub deleted: &'a HashMap<String, String>,
    pub known: &'a Known<'a>,
}
impl Render<'_> {
    pub fn row(&self, group: &Group) -> Option<AuditRow> {
        let entry = &group.entry;
        let kept = matches!(entry.action, 16 | 21 | 26 | 27 | 33 | 150 | 151);
        let target = self.target(entry, &group.changes);
        if target.is_none() && !kept {
            return None;
        }
        let actor = entry.user.as_ref().and_then(|id| self.users.get(id));
        let actor_name = match (actor, entry.options["integration_type"].as_str()) {
            (Some(user), _) => user.name.clone(),
            (None, Some("twitch")) => "Twitch".to_owned(),
            (None, Some("youtube")) => "YouTube".to_owned(),
            (None, Some(_)) => "Unknown Integration".to_owned(),
            (None, None) => "Unknown User".to_owned(),
        };
        // AutoMod's rows show its avatar in Discord's client, not the
        // user's; Icebreak has none to show.
        let automod = matches!(entry.action, 143..=146);
        Some(AuditRow {
            id: entry.id.parse().unwrap_or_default(),
            actor: entry
                .user
                .as_ref()
                .filter(|_| !automod)
                .and_then(|id| self.actors.iter().position(|(known, _)| known == id))
                .and_then(|index| u32::try_from(index).ok()),
            action: entry.action,
            entries: u16::try_from(group.merged + 1).unwrap_or(u16::MAX),
            target: entry.target.as_deref().map(Box::from),
            channel: entry.options["channel_id"].as_str().map(Box::from),
            title: Words::new(self.title(
                entry,
                actor_name,
                target.clone().unwrap_or_default(),
                &group.changes,
            )),
            about: target.unwrap_or_default().into_boxed_str(),
            start: seconds(&entry.id),
            end: group.end,
            kind: kind(entry.action),
            lines: self.lines(entry, &group.changes),
        })
    }

    /// What an entry was done to, as Discord's client names it.
    pub fn target(&self, entry: &AuditEntry, changes: &[AuditChange]) -> Option<String> {
        let id = entry.target.as_deref();
        let changed = |key: &str| {
            changes
                .iter()
                .filter(|change| change.key == key)
                .find_map(|change| shown(&change.new).or_else(|| shown(&change.old)))
                .filter(|text| !text.is_empty())
        };
        let named = |key: &str| {
            let id = id?;
            self.deleted
                .get(id)
                .cloned()
                .or_else(|| changed(key))
                .or_else(|| Some(id.to_owned()))
        };
        let listed = |key: &str| {
            id.and_then(|id| self.names.get(id).cloned())
                .or_else(|| named(key))
        };
        match target(entry.action) {
            Target::Guild
            | Target::Onboarding
            | Target::Home
            | Target::Verification
            | Target::Profile => Some(self.known.guild()),
            Target::HomeSettings => Some("Server Guide".to_owned()),
            Target::Channel | Target::Overwrite => id
                .and_then(|id| self.known.channel(id))
                .or_else(|| named("name")),
            Target::VoiceStatus => id
                .and_then(|id| self.known.channel(id))
                .or_else(|| named("status")),
            Target::User => id
                .and_then(|id| self.users.get(id))
                .map(|user| user.name.clone())
                .or_else(|| named("nick")),
            Target::Role => id
                .and_then(|id| self.known.role(id))
                .or_else(|| named("name")),
            Target::Emoji => id
                .and_then(|id| self.known.emoji(id))
                .or_else(|| named("name")),
            Target::Invite => changed("code").or_else(|| id.map(str::to_owned)),
            Target::Integration => listed("type"),
            Target::Webhook
            | Target::Thread
            | Target::Event
            | Target::EventException
            | Target::AutoMod
            | Target::Command => listed("name"),
            Target::Sticker | Target::Soundboard => named("name"),
            Target::Stage => named("topic"),
            Target::Prompt => changed("title").or_else(|| id.map(|_| "[empty]".to_owned())),
        }
    }

    /// A channel an entry's options name.
    pub fn channel(&self, entry: &AuditEntry) -> String {
        let id = entry.options["channel_id"].as_str().unwrap_or_default();
        self.known
            .channel(id)
            .or_else(|| self.deleted.get(id).cloned())
            .unwrap_or_else(|| id.to_owned())
    }

    pub fn user(&self, id: &str) -> Option<String> {
        self.users.get(id).map(|user| user.name.clone())
    }

    /// Discord's sentence for moving or disconnecting members from voice.
    pub fn moved(&self, entry: &AuditEntry, actor: String, count: u64) -> Vec<Piece> {
        let options = &entry.options;
        let moving = entry.action == 26;
        let unique = number(&options["unique_count"]).filter(|unique| *unique >= 1);
        let member = options["member_id"].as_str().and_then(|id| self.user(id));
        let who = match (unique, options["unique_overflow"].as_str()) {
            (None, _) => None,
            (Some(unique), Some("1")) => Some(format!("{unique}+ users")),
            (Some(1), _) if member.is_some() => member,
            (Some(unique), _) => Some(plural(unique, "# user", "# users")),
        };
        let mut spans = vec![
            b(actor),
            t(if moving { " moved " } else { " disconnected " }),
            b(who
                .clone()
                .unwrap_or_else(|| plural(count, "a user", "# users"))),
        ];
        if moving {
            spans.extend([t(" to "), b(self.channel(entry))]);
        } else {
            spans.push(t(" from voice"));
        }
        if who.is_some() {
            spans.extend([t(" ("), b(plural(count, "# action", "# actions")), t(")")]);
        }
        spans
    }

    /// The lines an entry's arrow opens, numbered as they show.
    pub fn lines(&self, entry: &AuditEntry, changes: &[AuditChange]) -> Vec<AuditLine> {
        let target = target(entry.action);
        // A deletion shows only its reason, but for a kick, prune or ban.
        let reason_only =
            kind(entry.action) == AuditKind::Delete && !matches!(entry.action, 20..=22);
        let mut lines = vec![];
        for change in changes {
            let key = change.key.as_str();
            if (reason_only && key != "reason") || hidden(target, key) {
                continue;
            }
            if key == "reason" && target != Target::Profile {
                if let Some(reason) = shown(&change.new) {
                    lines.push(AuditLine {
                        reason: true,
                        ..line(vec![t("With reason "), b(reason)])
                    });
                }
                continue;
            }
            self.change(entry, target, change, &mut lines);
        }
        lines
    }

    /// A value as Discord's log shows it for its key.
    pub fn value(&self, key: &str, value: &Value) -> Option<String> {
        let channel = |id: &str| self.known.channel(id).unwrap_or_else(|| id.to_owned());
        Some(match key {
            "channel_id"
            | "afk_channel_id"
            | "system_channel_id"
            | "rules_channel_id"
            | "public_updates_channel_id" => channel(value.as_str()?),
            "owner_id" => {
                let id = value.as_str()?;
                self.user(id).unwrap_or_else(|| id.to_owned())
            }
            "afk_timeout" => (number(value)? / 60).to_string(),
            "bitrate" => (number(value)? / 1000).to_string(),
            "color" => format!("#{:06X}", number(value)?),
            "max_age" => match number(value)? {
                1800 => "30 minutes".to_owned(),
                3600 => "1 hour".to_owned(),
                21600 => "6 hours".to_owned(),
                43200 => "12 hours".to_owned(),
                86400 => "1 day".to_owned(),
                604_800 => "7 days".to_owned(),
                1_209_600 => "14 days".to_owned(),
                2_592_000 => "30 days".to_owned(),
                5_184_000 => "60 days".to_owned(),
                0 => "Never".to_owned(),
                other => other.to_string(),
            },
            "video_quality_mode" => match number(value)? {
                2 => "720p".to_owned(),
                _ => "Auto".to_owned(),
            },
            "type" => match number(value)? {
                0 => "Text Channel".to_owned(),
                2 => "Voice Channel".to_owned(),
                4 => "Category".to_owned(),
                5 => "Announcement Channel".to_owned(),
                13 => "Stage Channel".to_owned(),
                15 => "Forum Channel".to_owned(),
                16 => "Media Channel".to_owned(),
                other => other.to_string(),
            },
            _ => shown(value)?,
        })
    }
}
/// A stage's or event's privacy, as Discord words it.
pub fn privacy(level: u64) -> Option<Vec<Piece>> {
    let name = match level {
        2 => "Closed",
        1 => "Public",
        _ => return None,
    };
    Some(vec![t("Set the privacy level to "), b(name)])
}

/// A forum's change of tags, as Discord's log words the first: one added,
/// else one removed, else one renamed.
pub fn tag_change(old: &Value, new: &Value) -> Option<Vec<Piece>> {
    let tags = |list: &Value| -> Vec<(String, String)> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(|tag| {
                Some((
                    shown(&tag["id"])?,
                    tag["name"].as_str().unwrap_or_default().to_owned(),
                ))
            })
            .collect()
    };
    let (was, now) = (tags(old), tags(new));
    let missing = |from: &[(String, String)], to: &[(String, String)]| {
        from.iter()
            .find(|(id, _)| !to.iter().any(|(other, _)| other == id))
            .map(|(_, name)| name.clone())
    };
    if let Some(name) = missing(&now, &was) {
        return Some(vec![t("Added tag "), b(name)]);
    }
    if let Some(name) = missing(&was, &now) {
        return Some(vec![t("Deleted tag "), b(name)]);
    }
    now.iter().find_map(|(id, name)| {
        let (_, before) = was.iter().find(|(other, _)| other == id)?;
        (before != name).then(|| {
            vec![
                t("Updated tag from "),
                b(before.clone()),
                t(" to "),
                b(name.clone()),
            ]
        })
    })
}

/// Keys a target's lines leave out, as Discord's client does.
pub fn hidden(target: Target, key: &str) -> bool {
    match target {
        Target::Channel => matches!(key, "id" | "permission_overwrites"),
        Target::Overwrite => matches!(key, "type" | "id" | "permission_overwrites"),
        Target::Invite => matches!(key, "inviter_id" | "uses"),
        Target::Webhook => matches!(key, "type" | "application_id"),
        Target::Integration => matches!(key, "type" | "name"),
        Target::Thread => matches!(key, "id" | "type"),
        Target::Sticker => matches!(
            key,
            "id" | "type" | "asset" | "format_type" | "available" | "guild_id"
        ),
        Target::Home => key == "entity_type",
        Target::Onboarding => key == "prompts",
        Target::Soundboard => matches!(key, "id" | "sound_id"),
        _ => false,
    }
}
