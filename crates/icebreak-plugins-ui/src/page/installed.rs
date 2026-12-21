use super::*;

/// A capability in plain words, as `docs/plugins/permissions.md` words it, and whether it's
/// shown in bold or in the danger tone.
pub fn capability(name: &str) -> (String, Tone) {
    let (text, tone) = match name {
        "storage" => ("Keeps its own data", Tone::Normal),
        "messages.read" => ("Reads your messages", Tone::Strong),
        "messages.intercept" => ("Can change what you send", Tone::Strong),
        "messages.send" => ("Can send messages as you", Tone::Strong),
        "messages.send.background" => (BACKGROUND_SEND, Tone::Danger),
        "messages.retain" => ("Keeps messages after they're deleted", Tone::Strong),
        "messages.filter" => (
            "Can hide messages from you, or change what they say on your screen",
            Tone::Normal,
        ),
        "people.read" => ("Reads people's profiles", Tone::Normal),
        "servers.read" => ("Reads server details", Tone::Normal),
        "servers.manage" => ("Can change servers you manage", Tone::Strong),
        "presence.write" => ("Changes your status", Tone::Normal),
        "notifications.manage" => ("Can mute and mark things read", Tone::Normal),
        "typing.intercept" => ("Can hide that you're typing", Tone::Normal),
        "uploads.intercept" => (
            "Can read and change files you upload, or send them to another site instead",
            Tone::Strong,
        ),
        "media.read" => ("Reads attachments and pictures", Tone::Normal),
        "files.save" => ("Saves files where you choose", Tone::Normal),
        "files.open" => ("Reads files you pick for it", Tone::Normal),
        // Red: others hear it, as they hear the person's own soundboard.
        "voice.soundboard" => (
            "Plays soundboard sounds into your calls, which everyone in the call hears",
            Tone::Danger,
        ),
        // What streamer mode hides would then show on stream.
        "privacy.override" => (
            "Can keep streamer mode off, even while you share your screen",
            Tone::Strong,
        ),
        "relationships.write" => (
            "Adds and removes friends, answers friend requests and makes friend invites",
            Tone::Normal,
        ),
        "notifications.intercept" => (
            "Sees your notifications about messages and can change them, add buttons to them, keep them back or show them through Do Not Disturb",
            Tone::Normal,
        ),
        "voice.read" => ("Sees your calls", Tone::Normal),
        "voice.control" => (
            "Changes your microphone, speakers, their volumes and noise suppression, and can join or leave calls for you",
            Tone::Normal,
        ),
        // What is around the person goes out to the call: the danger tone,
        // as the microphone, and asked about the first time.
        "voice.camera" => (
            "Can turn on your camera in calls without asking you each time; you're asked the first time",
            Tone::Danger,
        ),
        "voice.screen" => (
            "Can share your screen or a window in calls without asking you each time; you're asked the first time",
            Tone::Danger,
        ),
        "audio.play" | "audio.speak" => ("Plays sounds and speech", Tone::Normal),
        "microphone" => (
            "Records your microphone when it asks: you're asked the first time, and a red bar shows while it does, with Stop",
            Tone::Danger,
        ),
        "notifications" => ("Shows notifications", Tone::Normal),
        "clipboard.write" => (
            "Copy text to your clipboard when you click something in it.",
            Tone::Normal,
        ),
        "ui.modify" => ("Can change Icebreak's interface", Tone::Strong),
        "open.app" => ("Opens other apps", Tone::Normal),
        "messages.attach" => (
            "Sends files it makes with the messages it sends, as you",
            Tone::Strong,
        ),
        "activity.set" => (
            "Shows an activity of its own on your profile, which everyone who sees you on Discord sees",
            Tone::Normal,
        ),
        "profile.write" => (
            "Can change your bio, pronouns and custom status; you're asked the first time",
            Tone::Strong,
        ),
        "keybinds" => (
            "Offers actions you can bind to keys; it never sees your keys",
            Tone::Normal,
        ),
        "sounds.replace" => (
            "Replaces Icebreak's sounds with its own, and sets how loud they play",
            Tone::Normal,
        ),
        "messages.search" => (
            "Searches your messages through Discord's search, as the search box does",
            Tone::Strong,
        ),
        "drafts.read" => (
            "Reads what you type before you send it, and the drafts you left",
            Tone::Strong,
        ),
        "account.sessions" => (
            "Sees the devices signed in to your account and where they are",
            Tone::Strong,
        ),
        "spotify.control" => ("Sees and controls what your Spotify plays", Tone::Normal),
        // The powerful tier, in the danger tone wherever it is listed.
        "messages.send.agent" => (
            "Sends messages as you without you pressing a key, as an agent",
            Tone::Danger,
        ),
        "fs.folder" => ("Reads the files in a folder you choose", Tone::Danger),
        "fs.full" => ("Reads every file in your home folder or disk", Tone::Danger),
        "net.any" => ("Can send your data to any website", Tone::Danger),
        "net.listen" => ("Lets apps on this computer connect to it", Tone::Danger),
        "net.socket" => (
            "Can open raw connections to any server, and send whatever it holds there",
            Tone::Danger,
        ),
        // What the person clicks and searches reaches it, so these say so in
        // bold rather than pass as small conveniences.
        "links.offer" => (
            "Is told about links you click on the sites it lists, and offers an app to open them",
            Tone::Strong,
        ),
        "switcher.rank" => (
            "Sees what you search in the quick switcher and what it finds, and can reorder it",
            Tone::Strong,
        ),
        "window.title" => ("Adds a few words to the window's title", Tone::Normal),
        "app.timing" => ("Reads how long Icebreak took to start", Tone::Normal),
        "relationships.read" => (
            "Sees friends being added and removed, friend requests, and who Discord ranks you closest to",
            Tone::Normal,
        ),
        "images.web" => ("Shows pictures from the sites it lists", Tone::Normal),
        // Its hosts are lines of their own; this says what reaching them
        // covers, Discord's link previews (`discord.unfurl`) included.
        "network" => (
            "Connects to the sites it lists, and can have Discord open links to them as you",
            Tone::Normal,
        ),
        "overlay" => (
            "Draws moving pictures over Icebreak's window; clicks go through them",
            Tone::Normal,
        ),
        "oauth.login" => (
            "Asks you to sign in to another site in your browser, such as Spotify, and uses that account as you",
            Tone::Strong,
        ),
        "activity.read" => (
            "Sees which game you're playing as you start and stop it, even when you hide it",
            Tone::Normal,
        ),
        "startup.open" => (
            "Opens a conversation or page of its choice when Icebreak starts",
            Tone::Normal,
        ),
        "ui.lock" => (
            "Can cover Icebreak with a dialog you can't close until it lets you (turning the plugin off in Settings > Plugins always does)",
            Tone::Strong,
        ),
        "servers.arrange" => (
            "Can rearrange your server list and its folders, on every device you use",
            Tone::Strong,
        ),
        "channels.decorate" => (
            "Marks, explains or hides rows in your channel list, the people in voice channels and the room in split view, and hears rows you drag beside the conversation",
            Tone::Normal,
        ),
        // Every key pressed in the window could spell out what is typed there.
        "keys.read" => (icebreak_plugin_api::capability::KEYS_READ, Tone::Danger),
        _ => {
            if let Some(port) = name.strip_prefix("network.local:") {
                return (
                    format!("Connects to an app on this computer, on port {port}"),
                    Tone::Normal,
                );
            }
            return (format!("Uses {name}"), Tone::Normal);
        }
    };
    (text.into(), tone)
}

/// What a plugin would be able to do, a line each, as the review shows it:
/// its capabilities, the hosts it connects to, and the sentence for a risky
/// combination.
/// The review's line for a plugin whose manifest says `on_failure: "block"`.
pub const HOLDS_MESSAGES: &str =
    "Holds a message back when it can't check it: if it fails or runs late, the message isn't sent";

pub fn permission_lines(capabilities: &[String], hosts: &[String]) -> Vec<Line> {
    let mut lines = capability_lines(capabilities);
    lines.extend(hosts.iter().map(|host| Line {
        text: format!("Connects to {host}"),
        tone: Tone::Normal,
        permission: Some(Permission::Host(host.clone())),
    }));
    lines.extend(risk(capabilities, hosts));
    lines
}

impl Installed {
    /// What Copy puts on the clipboard: who the plugin is, what it is doing and
    /// why, where it came from, what it may reach, and every line it logged —
    /// more than the page's "recent log", which is only this session's ring and
    /// only what was on screen. It is written to be pasted into a bug report.
    pub fn report(&self) -> String {
        let mut out = String::new();
        let _ = write!(out, "{} {}", self.name, self.version);
        if !self.name.is_empty() && !self.version.is_empty() {
            out.push_str(" — ");
        }
        let _ = writeln!(out, "{}", self.id);
        let _ = writeln!(out, "Status: {}", self.status.text());
        let _ = writeln!(out, "Enabled: {}", if self.enabled { "yes" } else { "no" });
        let _ = writeln!(
            out,
            "Origin: {} {}{}{}",
            match self.origin {
                Origin::Marketplace => "marketplace",
                Origin::Url => "git URL",
                Origin::Folder => "folder",
            },
            self.source,
            if self.path.is_empty() {
                String::new()
            } else {
                format!("#path={}", self.path)
            },
            self.commit
                .is_empty()
                .then(String::new)
                .unwrap_or_else(|| format!(" @ {}", short_commit(&self.commit))),
        );
        if !self.license.is_empty() {
            let _ = writeln!(out, "License: {}", self.license);
        }
        let _ = writeln!(out, "Memory cap: {}", memory(self.memory_pages).0);
        if self.capabilities.is_empty() {
            out.push_str("Capabilities: none\n");
        } else {
            let _ = writeln!(out, "Capabilities: {}", self.capabilities.join(", "));
        }
        for grant in &self.grants {
            let _ = writeln!(
                out,
                "Host: {} ({}{}{})",
                grant.host,
                if grant.declared {
                    "declared"
                } else {
                    "not declared"
                },
                if grant.allowed {
                    ", allowed"
                } else {
                    ", denied"
                },
                if grant.remembered {
                    ", remembered"
                } else {
                    ", this session"
                },
            );
        }
        if self.quiet_denials > 0 {
            let _ = writeln!(out, "Denied without asking: {}", self.quiet_denials);
        }
        out.push_str("Log:\n");
        if self.log.is_empty() {
            out.push_str("  (nothing this session)\n");
        }
        for line in &self.log {
            let _ = writeln!(out, "  {} {}", line.at, line.text);
        }
        out
    }

    /// What it can do, a line each, as its page shows it: its capabilities,
    /// the hosts it declared and those answered in the popup, and the
    /// sentence for a risky combination.
    pub fn permission_lines(&self) -> Vec<Line> {
        let mut lines = capability_lines(&self.capabilities);
        lines.extend(grant_lines(&self.grants));
        let allowed: Vec<String> = self
            .grants
            .iter()
            .filter(|grant| grant.allowed)
            .map(|grant| grant.host.clone())
            .collect();
        lines.extend(risk(&self.capabilities, &allowed));
        lines
    }
}

/// A line per capability; `audio.play` and `audio.speak` share one.
///
/// Only a capability the person answered for has something to take back:
/// the powerful tier and `profile.write`, whose next use asks again. The
/// rest are the manifest's own, which only an uninstall takes away, so their
/// lines carry no Revoke.
pub(super) fn capability_lines(capabilities: &[String]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for name in capabilities {
        let (text, tone) = capability(name);
        if lines.iter().any(|line| line.text == text) {
            continue;
        }
        let revocable = named_capability(name).is_some_and(Capability::asks_first);
        lines.push(Line {
            text,
            tone,
            permission: revocable.then(|| Permission::Capability(name.clone())),
        });
    }
    lines
}

/// Reading messages with any host to send them to is the real threat, and
/// two unrelated lines would hide it, so it gets a sentence of its own.
pub(super) fn risk(capabilities: &[String], hosts: &[String]) -> Option<Line> {
    if hosts.is_empty() || !capabilities.iter().any(|name| name == "messages.read") {
        return None;
    }
    Some(Line {
        text: format!(
            "It reads your messages and connects to {}, so it could send your messages to {}.",
            list(hosts),
            if hosts.len() == 1 {
                "that server"
            } else {
                "those servers"
            }
        ),
        tone: Tone::Warning,
        permission: None,
    })
}

/// What a plugin may connect to, and what the user answered, a line each.
pub(super) fn grant_lines(grants: &[Grant]) -> Vec<Line> {
    grants
        .iter()
        .map(|grant| {
            let text = match (grant.declared, grant.allowed, grant.remembered) {
                (true, _, _) => format!("Connects to {}", grant.host),
                (false, true, true) => format!("Connects to {}, as you allowed", grant.host),
                (false, true, false) => {
                    format!("Connects to {}, as you allowed this session", grant.host)
                }
                (false, false, true) => format!("Never asks again for {}", grant.host),
                (false, false, false) => format!("Denied {} this session", grant.host),
            };
            Line {
                text,
                tone: if grant.allowed {
                    Tone::Normal
                } else {
                    Tone::Muted
                },
                permission: Some(Permission::Host(grant.host.clone())),
            }
        })
        .collect()
}

/// What a plugin reaches, in short, for a marketplace row: the areas of its
/// capabilities and how many hosts, as `messages, 1 host`.
pub fn reach(capabilities: &[String], hosts: &[String]) -> String {
    let mut areas: Vec<&str> = Vec::new();
    for name in capabilities {
        let area = name.split(['.', ':']).next().unwrap_or(name);
        if !areas.contains(&area) {
            areas.push(area);
        }
    }
    let hosts = match hosts.len() {
        0 => None,
        1 => Some("1 host".to_owned()),
        count => Some(format!("{count} hosts")),
    };
    let mut parts: Vec<String> = areas.into_iter().map(str::to_owned).collect();
    parts.extend(hosts);
    if parts.is_empty() {
        "no permissions".into()
    } else {
        parts.join(", ")
    }
}

/// A memory cap in words, and whether it asks for more than the default.
pub fn memory(pages: u32) -> (String, Tone) {
    let mib = pages.div_ceil(16);
    if pages > DEFAULT_PAGES {
        (
            format!(
                "Uses up to {mib} MiB of memory, more than the usual {} MiB",
                DEFAULT_PAGES / 16
            ),
            Tone::Warning,
        )
    } else {
        (format!("Uses up to {mib} MiB of memory"), Tone::Normal)
    }
}

/// An amount of memory in bytes, as `5.4 MiB`.
pub fn bytes(amount: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    format!("{:.1} MiB", amount as f64 / MIB)
}

/// `a`, `a and b`, `a, b and c`.
pub(super) fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The first eight characters of a commit, as the page shows it.
pub fn short_commit(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}

/// The page's sample plugins, for `--preview` and tests. It answers
/// requests at once, as a runtime would once its work is done, so each part
/// of the page can be tried. URLs ending in `/no-manifest`, `/lfs`, `/huge`
/// or `/slow`, and any that isn't `https://`, fail as a fetch would.
#[derive(Debug)]
pub struct Fixture {
    pub(super) view: View,
    /// The marketplace's listings, held while the catalog is unloaded.
    pub(super) listings: Vec<Listing>,
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}
