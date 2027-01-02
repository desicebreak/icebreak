//! The lines one change gives.

use super::*;

/// A line with items under it.
fn listed(words: Words, items: Vec<String>) -> AuditLine {
    AuditLine {
        words,
        items,
        ..AuditLine::default()
    }
}

impl Render<'_> {
    /// The lines one change gives, in Discord's words for its target.
    pub fn change(
        &self,
        entry: &AuditEntry,
        target: Target,
        change: &AuditChange,
        lines: &mut Vec<AuditLine>,
    ) {
        let key = change.key.as_str();
        let (old, new) = (&change.old, &change.new);
        // Splits first: a change of bits gives a line for each way.
        match (target, key) {
            (Target::Role, "permissions") => {
                let (was, now) = (number(old).unwrap_or(0), number(new).unwrap_or(0));
                for (bits, what) in [(now & !was, "Granted"), (was & !now, "Denied")] {
                    if bits == 0 {
                        continue;
                    }
                    let items = permission_names(bits, false);
                    lines.push(listed(
                        Words::new(vec![
                            b(what),
                            t(format!(
                                " {}",
                                plural(items.len() as u64, "permission", "permissions")
                            )),
                        ]),
                        items,
                    ));
                }
                return;
            }
            (Target::Channel | Target::Overwrite, "allow" | "deny") => {
                let subtarget = self.subtarget(entry);
                let (was, now) = (number(old).unwrap_or(0), number(new).unwrap_or(0));
                let set = if key == "allow" { "Granted" } else { "Denied" };
                for (bits, what) in [(now & !was, set), (was & !now, "Reset")] {
                    if bits == 0 {
                        continue;
                    }
                    let items = permission_names(bits, true);
                    lines.push(listed(
                        Words::new(vec![
                            b(what),
                            t(format!(
                                " {} for ",
                                plural(items.len() as u64, "a permission", "permissions")
                            )),
                            b(subtarget.clone()),
                        ]),
                        items,
                    ));
                }
                return;
            }
            (Target::Guild, "system_channel_flags") => {
                let (was, now) = (number(old).unwrap_or(0), number(new).unwrap_or(0));
                for (bit, what) in [
                    (1, "welcome messages"),
                    (2, "boost notifications"),
                    (4, "server setup tips"),
                    (8, "welcome stickers"),
                ] {
                    if (was ^ now) & bit != 0 {
                        lines.push(line(vec![
                            t(format!("Set system channel {what} to ")),
                            b((now & bit == 0).to_string()),
                        ]));
                    }
                }
                return;
            }
            (Target::Channel | Target::Thread, "flags") => {
                let (was, now) = (number(old).unwrap_or(0), number(new).unwrap_or(0));
                let flags = [
                    (1, "Removed channel from Home", "Added channel back to Home"),
                    (2, "Pinned", "Unpinned"),
                    (
                        4,
                        "Removed channel from Active Now",
                        "Added channel back to Active Now",
                    ),
                ];
                let removed = flags
                    .iter()
                    .filter(|(bit, _, _)| was & !now & bit != 0)
                    .map(|(_, _, removed)| removed.to_string());
                let added = flags
                    .iter()
                    .filter(|(bit, _, _)| now & !was & bit != 0)
                    .map(|(_, added, _)| added.to_string());
                let items: Vec<String> = removed.chain(added).collect();
                if !items.is_empty() {
                    lines.push(listed(
                        Words::new(vec![t(if target == Target::Thread {
                            "Updated thread properties"
                        } else {
                            "Changed channel settings"
                        })]),
                        items,
                    ));
                }
                return;
            }
            (Target::User, "$add" | "$remove") => {
                let items: Vec<String> = new
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|role| role["name"].as_str().map(str::to_owned))
                    .collect();
                let what = if key == "$add" { "Added" } else { "Removed" };
                lines.push(listed(
                    Words::new(vec![
                        b(what),
                        t(format!(
                            " {}",
                            plural(items.len() as u64, "a role", "some roles")
                        )),
                    ]),
                    items,
                ));
                return;
            }
            (Target::Invite, "role_ids") => {
                let items: Vec<String> = new
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|id| self.known.role(id.as_str()?))
                    .collect();
                lines.push(listed(
                    Words::new(vec![
                        t("With "),
                        b(plural(items.len() as u64, "a role", "some roles")),
                    ]),
                    items,
                ));
                return;
            }
            (Target::Channel, "available_tags") => {
                if let Some(spans) = tag_change(old, new) {
                    lines.push(line(spans));
                }
                return;
            }
            (Target::Command, _) => {
                if let Some(spans) = self.command_permission(change) {
                    lines.push(line(spans));
                }
                return;
            }
            _ => {}
        }
        let old_text = self.value(key, old);
        let new_text = self.value(key, new);
        if let Some(spans) = self.template(target, key, change, old_text, new_text) {
            lines.push(AuditLine {
                sides: self.sides(key, change),
                ..line(spans)
            });
        }
    }

    /// Who a channel's permission override is for: a member's name, or a
    /// role's.
    pub fn subtarget(&self, entry: &AuditEntry) -> String {
        let options = &entry.options;
        let id = options["id"].as_str().unwrap_or_default();
        match options["type"].as_str() {
            Some("1") => self.user(id).unwrap_or_else(|| id.to_owned()),
            _ => options["role_name"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| self.known.role(id))
                .unwrap_or_else(|| id.to_owned()),
        }
    }

    /// An app command's permission for a role, member or channel.
    pub fn command_permission(&self, change: &AuditChange) -> Option<Vec<Piece>> {
        let subject = if change.new.is_null() {
            &change.old
        } else {
            &change.new
        };
        let id = subject["id"].as_str()?;
        let name = match subject["type"].as_u64()? {
            1 => self.known.role(id),
            2 => self.user(id),
            _ => {
                let all = self
                    .known
                    .guild_id()
                    .parse::<u64>()
                    .ok()
                    .map(|guild| (guild - 1).to_string());
                if all.as_deref() == Some(id) {
                    Some("all channels".to_owned())
                } else {
                    self.known.channel(id)
                }
            }
        }
        .unwrap_or_else(|| id.to_owned());
        Some(match change.new["permission"].as_bool() {
            Some(true) => vec![b("Granted"), t(" permission for "), b(name)],
            Some(false) => vec![b("Denied"), t(" permission for "), b(name)],
            None => vec![b("Removed override"), t(" for "), b(name)],
        })
    }
}
