use super::*;

/// A manifest's `permissions` object.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Permissions {
    /// Every capability the plugin means to use.
    ///
    /// Read through [`declared`], which leaves out the ones nothing checks; see
    /// [`Capability::is_implemented`].
    #[serde(default, deserialize_with = "declared")]
    pub capabilities: Vec<Capability>,
    /// The hosts it may reach over HTTPS.
    #[serde(default)]
    pub network: Vec<HostPattern>,
    /// The one loopback port `network.local` opens, if it is declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_port: Option<u16>,
    /// URI schemes `open.app` may open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<String>,
    /// What `fs.folder` and `fs.full` may do: read, or read and write; and for
    /// `fs.full`, the home folder or the whole disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<FileAccess>,
    /// The loopback port `net.listen` serves on; none lets the system pick one,
    /// which the plugin's page shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen_port: Option<u16>,
    /// How many messages a minute `messages.send.agent` may send without a
    /// keystroke, 1 to [`Permissions::MAX_AGENT_PER_MINUTE`]; six when unsaid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_per_minute: Option<u8>,
    /// The hosts whose links `links.offer` is asked about: a link the person
    /// clicks to any other host never reaches the plugin.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub link_hosts: Vec<HostPattern>,
    /// Whether `net.socket` may reach this computer's loopback too. Without it
    /// a connection goes to public addresses only, as `http.fetch` does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub socket_local: bool,
}

/// A manifest's `permissions.files`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct FileAccess {
    /// Whether the plugin may write too.
    #[serde(default)]
    pub write: bool,
    /// For `fs.full`: the home folder, or the whole disk.
    #[serde(default)]
    pub scope: FileScope,
}

/// How much `fs.full` reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileScope {
    #[default]
    Home,
    Disk,
}

impl Permissions {
    /// The most `agent_per_minute` may say.
    pub const MAX_AGENT_PER_MINUTE: u8 = 20;

    /// How many agent sends a minute this plugin may make.
    pub fn agent_per_minute(&self) -> u8 {
        self.agent_per_minute
            .unwrap_or(6)
            .clamp(1, Self::MAX_AGENT_PER_MINUTE)
    }

    /// Whether `fs.folder` or `fs.full` may write.
    pub fn writes_files(&self) -> bool {
        self.files.is_some_and(|files| files.write)
    }

    /// The powerful capabilities this declares, in the dialog's order.
    pub fn powerful(&self) -> Vec<Capability> {
        Capability::ALL
            .into_iter()
            .filter(|capability| capability.is_powerful() && self.allows(*capability))
            .collect()
    }

    /// The plain sentence the red install dialog shows for one powerful
    /// capability of this plugin, with what the manifest says it reaches.
    pub fn powerful_sentence(&self, capability: Capability) -> String {
        let write = self.writes_files();
        match capability {
            Capability::FsFolder if write => {
                "This plugin can read, change and delete every file in a folder you choose".into()
            }
            Capability::FsFolder => "This plugin can read every file in a folder you choose".into(),
            Capability::FsFull => {
                let what = match self.files.map(|files| files.scope).unwrap_or_default() {
                    FileScope::Home => "your home folder, Documents and Downloads included",
                    FileScope::Disk => "this computer's whole disk",
                };
                if write {
                    format!("This plugin can read, change and delete every file in {what}")
                } else {
                    format!("This plugin can read every file in {what}")
                }
            }
            Capability::NetAny => {
                "This plugin can send your data to any website, not only the ones it lists".into()
            }
            Capability::NetSocket if self.socket_local => {
                "This plugin can open raw connections to any server, and to apps on this computer"
                    .into()
            }
            Capability::NetSocket => "This plugin can open raw connections to any server".into(),
            Capability::NetListen => {
                "Apps on this computer that have its token can connect to this plugin, and do \
                 whatever it lets them"
                    .into()
            }
            Capability::MessagesSendAgent => format!(
                "This plugin can send messages as you without you pressing a key, up to {} a \
                 minute. Automated sending can get your Discord account banned.",
                self.agent_per_minute()
            ),
            Capability::ProfileWrite => {
                "This plugin can change your bio, your pronouns and your custom status, which \
                 everyone who opens your profile sees"
                    .into()
            }
            Capability::VoiceCamera => {
                "This plugin can turn on your camera in calls, or stream it, whenever it wants, \
                 without asking you again"
                    .into()
            }
            Capability::VoiceScreen => {
                "This plugin can share your screen or a window in calls whenever it wants, \
                 without asking you again"
                    .into()
            }
            other => other.summary().to_owned(),
        }
    }

    /// Whether the plugin declared `capability`.
    pub fn allows(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }

    /// The `network` capability, or a `network` host, is declared.
    pub fn reaches_network(&self) -> bool {
        self.allows(Capability::Network) || !self.network.is_empty()
    }

    /// A sentence about a combination worth calling out, if there is one.
    ///
    /// `messages.read` with any host is the real threat a plugin poses: it can
    /// send what it reads to a server it names. Listing that as two unrelated
    /// lines in the dialog hides it, so the dialog says this instead.
    pub fn risky_combination(&self) -> Option<String> {
        let reads = self.allows(Capability::MessagesRead)
            || self.allows(Capability::MessagesSend)
            || self.allows(Capability::MessagesIntercept);
        let reaches = self.reaches_network() || self.allows(Capability::NetworkLocal);
        if !(reads && reaches) {
            return None;
        }
        let hosts: Vec<&str> = self.network.iter().map(HostPattern::as_str).collect();
        let where_to = if hosts.is_empty() {
            "a server it names".to_owned()
        } else if hosts.len() == 1 {
            hosts[0].to_owned()
        } else {
            let last = hosts[hosts.len() - 1];
            format!("{} and {last}", hosts[..hosts.len() - 1].join(", "))
        };
        Some(format!(
            "This plugin can read your messages and connect to {where_to}, so it could send them there."
        ))
    }
}

/// Reads the capabilities a manifest declares, leaving out the ones this build
/// doesn't check.
///
/// Dropped rather than refused: a plugin that lists what it could use is still
/// one Icebreak can run, and the capability it named asks for nothing that
/// happens.
pub(super) fn declared<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Capability>, D::Error> {
    let mut declared: Vec<Capability> = Deserialize::deserialize(deserializer)?;
    declared.retain(|capability| capability.is_implemented());
    Ok(declared)
}
