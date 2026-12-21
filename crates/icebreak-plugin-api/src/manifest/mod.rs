//! A plugin's manifest: what it is, what it needs, and what it adds.
//!
//! The manifest is strict TOML (`icebreak-plugin.toml`).
//! Everything the interface shows before a plugin runs — its
//! commands, menu rows, settings — is here, so a plugin that has never been
//! activated still appears.

use std::collections::BTreeMap;

use std::fmt;

use std::path::{Component, Path, PathBuf};

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use serde_json::Value;

use crate::API_VERSION;

use crate::capability::{Capability, Permissions};

use crate::ids::PluginId;

use crate::limits;

mod manifest_error;
mod network_name;
mod parse_2;
mod plugin_manifest;

pub use manifest_error::*;
pub use network_name::*;
pub use plugin_manifest::*;

/// A version as a manifest writes it: `1.4.0`, or `1.4` for `1.4.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version {
            major,
            minor,
            patch,
        }
    }

    /// The leading number: two versions with different majors aren't
    /// compatible under a `^` requirement.
    pub const fn major(self) -> u64 {
        self.major
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        // A pre-release or build suffix, as in `1.0.0-beta.2`, is compared by
        // its numbers: the plugin system pins commits, not version tags.
        let core = match text.find(['-', '+']) {
            Some(cut) => &text[..cut],
            None => text,
        };
        let mut parts = core.split('.');
        let mut numbers = [0u64; 3];
        let mut seen = 0;
        for (index, part) in parts.by_ref().enumerate() {
            if index >= 3 {
                return Err(VersionError);
            }
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return Err(VersionError);
            }
            numbers[index] = part.parse().map_err(|_| VersionError)?;
            seen = index + 1;
        }
        if seen == 0 {
            return Err(VersionError);
        }
        Ok(Version::new(numbers[0], numbers[1], numbers[2]))
    }
}

/// Why a string isn't a version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionError;

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a version is `major.minor[.patch]`, as in 1.4.0")
    }
}

impl std::error::Error for VersionError {}

impl Serialize for Version {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A dependency requirement, as `^1.2`, `~1.4.0`, `1.4.0` or `*`.
///
/// The plugin system pins commits in the lock file, so requirements are read
/// once, when the graph is built, and compared against the version the
/// dependency's manifest declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionReq {
    pub op: Requirement,
    pub version: Version,
}

/// Which versions a requirement admits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requirement {
    /// `*`: any version at all.
    Any,
    /// `^1.2.3`: the same major version, at least this one.
    Compatible,
    /// `~1.2.3`: the same major and minor, at least this one.
    Patch,
    /// `=1.2.3`: exactly this one.
    Exact,
}

impl VersionReq {
    /// Any version.
    pub const ANY: VersionReq = VersionReq {
        op: Requirement::Any,
        version: Version::new(0, 0, 0),
    };

    /// Whether `candidate` satisfies this requirement.
    pub fn matches(&self, candidate: Version) -> bool {
        let at_least = candidate >= self.version;
        match self.op {
            Requirement::Any => true,
            Requirement::Exact => candidate == self.version,
            Requirement::Patch => {
                at_least
                    && candidate.major == self.version.major
                    && candidate.minor == self.version.minor
            }
            // A major version of zero is its own compatibility boundary, so
            // `^0.2` admits `0.2.x` alone; the same rule cargo uses.
            Requirement::Compatible if self.version.major == 0 => {
                at_least && candidate.major == 0 && candidate.minor == self.version.minor
            }
            Requirement::Compatible => at_least && candidate.major == self.version.major,
        }
    }
}

impl fmt::Display for VersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let op = match self.op {
            Requirement::Any => return f.write_str("*"),
            Requirement::Compatible => "^",
            Requirement::Patch => "~",
            Requirement::Exact => "=",
        };
        write!(f, "{op}{}", self.version)
    }
}

impl FromStr for VersionReq {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        if text == "*" {
            return Ok(VersionReq::ANY);
        }
        let (op, rest) = match text.as_bytes().first() {
            Some(b'^') => (Requirement::Compatible, &text[1..]),
            Some(b'~') => (Requirement::Patch, &text[1..]),
            Some(b'=') => (Requirement::Exact, &text[1..]),
            _ => (Requirement::Compatible, text),
        };
        Ok(VersionReq {
            op,
            version: rest.parse()?,
        })
    }
}

impl Serialize for VersionReq {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for VersionReq {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What wakes a plugin, from its manifest's `activation`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Activation {
    /// Triggers such as `command`, `menu`, `startup` or `event:message_create`.
    #[serde(default)]
    pub on: Vec<String>,
}

impl Activation {
    /// The plugin asks to run at startup.
    pub fn at_startup(&self) -> bool {
        self.on.iter().any(|trigger| trigger == "startup")
    }

    /// The plugin asks to draw under messages on screen, as `ib_decorate`.
    pub fn decorates(&self) -> bool {
        self.on.iter().any(|trigger| trigger == "decorate")
    }

    /// The plugin asks to say how people look, as `ib_identity`: one answer
    /// per person and server, which the parent keeps.
    pub fn identities(&self) -> bool {
        self.on.iter().any(|trigger| trigger == "identity")
    }

    /// The plugin asks to colour code blocks, as `ib_code_block`: one answer per
    /// block, which the parent keeps by the block's content hash.
    pub fn colours_code(&self) -> bool {
        self.on.iter().any(|trigger| trigger == "code")
    }

    /// The plugin asks to badge people in the member list, as
    /// `ib_member_decorate`.
    pub fn decorates_members(&self) -> bool {
        self.on.iter().any(|trigger| trigger == "member.decorate")
    }

    /// The event names this activation subscribes to, without the prefix.
    pub fn events(&self) -> impl Iterator<Item = &str> {
        self.on
            .iter()
            .filter_map(|trigger| trigger.strip_prefix("event:"))
    }
}

/// The memory and quota limits a manifest may raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    /// Pages of guest memory, 64 KiB each.
    pub memory_pages: u32,
    /// An HTTP response's cap, in bytes.
    pub http_response_bytes: u64,
    /// The plugin's storage, in bytes.
    pub storage_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            memory_pages: limits::DEFAULT_MEMORY_PAGES,
            http_response_bytes: limits::MAX_HTTP_RESPONSE_BYTES,
            storage_bytes: limits::DEFAULT_STORAGE_BYTES,
        }
    }
}

/// One option of a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandOption {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: OptionKind,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The values a `choice` option admits; empty for every other kind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// The type of a command option, as the composer parses and checks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    String,
    Integer,
    Number,
    Bool,
    /// One of `choices`.
    Choice,
    /// A person, by id.
    Person,
    /// A channel, by id.
    Channel,
}

/// A command the plugin adds to the composer's `/` list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDecl {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub options: Vec<CommandOption>,
}

/// What a menu row applies to.
///
/// A closed list, so a name outside it is refused while the JSON is read. It is
/// the list of menus the interface has, one for one with
/// `plugins::ui::Target` in icebreak-core, and the match that turns one into the
/// other names every variant: a menu added to one and not the other stops the
/// build rather than being a target a plugin may name and no menu shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuTarget {
    Message,
    User,
    /// Someone's profile.
    UserProfile,
    Channel,
    Thread,
    /// A conversation with several people and no server. Its rows show on
    /// a one-to-one DM's menu too, as every DM was `group_dm` before `dm`
    /// came; a row for group DMs alone says `"when": { "dm": false }`.
    GroupDm,
    /// A conversation with one other person and no server: its row on the
    /// DM home. `user` is the person's own menu.
    Dm,
    Server,
    /// The dropdown in a server's header.
    ServerHeader,
    Role,
    Emoji,
    Sticker,
    Image,
    Stream,
    Game,
    ForumTag,
    Composer,
    Attach,
    /// A folder of servers on the rail.
    Folder,
    /// A Discord channel category in the sidebar.
    Category,
    /// A voice message's menu: its recording.
    VoiceMessage,
    /// A tab of the plugin's own strip (`ui.set_tabs`): the target is the
    /// tab's `id`, and only the plugin whose strip it is sees its rows.
    Tab,
}

/// A menu row the manifest contributes.
///
/// Menus are data, so a row appears without loading any WebAssembly; the
/// `when` predicates are a closed set of fields, with no expression language to
/// evaluate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuDecl {
    pub target: MenuTarget,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The action the plugin receives when the row is chosen.
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<WhenClause>,
}

/// The closed set of conditions a menu row or setting may carry.
///
/// Each field given must match and each left out always does, and the fields are
/// the ones the interface tests (`plugins::ui::When` in icebreak-core): a
/// condition nothing tests would be one a person read in the manifest and never
/// saw applied, so a name outside this set is refused.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WhenClause {
    /// The id of a network, such as `discord` or `matrix`: the row applies
    /// on that network only. The interface knows which networks exist, so
    /// one it doesn't have never matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// Whether the message or person is the account's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_attachment: Option<bool>,
    /// Whether the message shows link previews or bots' embeds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_embeds: Option<bool>,
    /// Whether the conversation the menu is about is a voice channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_bot: Option<bool>,
    /// A role id the person the menu is about has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// A Discord permission the account holds where the menu is (its server,
    /// or the channel), by its name, such as `kick_members`: one of
    /// [`PERMISSIONS`]. A row for an action the person can't take doesn't
    /// show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
    /// One of the plugin's own settings, tested as a setting's `when` tests
    /// another: the row shows only while it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting: Option<SettingTest>,
}

#[cfg(test)]
mod tests;
