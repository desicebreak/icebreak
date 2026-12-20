use super::*;

/// The Discord permissions a menu row's `when.permission` may name, as
/// Discord's API names them.
pub const PERMISSIONS: [&str; 22] = [
    "create_instant_invite",
    "kick_members",
    "ban_members",
    "moderate_members",
    "manage_roles",
    "manage_channels",
    "manage_guild",
    "change_nickname",
    "manage_nicknames",
    "view_channel",
    "send_messages",
    "read_message_history",
    "manage_messages",
    "manage_threads",
    "connect",
    "mute_members",
    "deafen_members",
    "move_members",
    "view_audit_log",
    "manage_guild_expressions",
    "create_events",
    "administrator",
];

/// A network as a manifest names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkName {
    Discord,
    Matrix,
}

/// The most characters a label can have, on a menu row, a button or the label a
/// `ui` section puts on a built-in row.
///
/// The interface keeps the same number (`plugins::ui::LABEL_CHARS` in
/// icebreak-core) and cuts nothing: a longer label is refused while the manifest
/// is read, because one that won't show is a mistake worth fixing rather than
/// something to draw short.
pub const LABEL_CHARS: usize = 64;

/// The most menu rows, buttons or changes to built-in UI one plugin may add.
///
/// Again the interface's number (`plugins::ui::CHANGES`): a plugin past it is
/// refused rather than silently keeping the first 64, so a manifest that grew
/// by copy and paste is caught before anyone installs it.
pub const CHANGES: usize = 64;

/// A button a plugin puts where Icebreak already draws a row of its own: a
/// `rail_items` entry at the bottom of the server rail, and a `header_buttons`
/// entry in a conversation's header.
///
/// Both are plain data, drawn from the manifest before the plugin has ever run,
/// so both live here with the rest of what a manifest declares. Choosing one
/// sends the plugin its `action`, as a menu row's does, and needs no capability:
/// it is the plugin's own surface.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonDecl {
    pub label: String,
    /// What choosing it tells the plugin, as a plain name.
    pub action: String,
    /// One of Icebreak's icons by name, the same names a widget's `icon`
    /// takes: a header button with one is an icon button, its label the
    /// tooltip, as Icebreak's own header buttons are. An unknown name is left
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// The most characters in the name a plugin gives a part it draws.
pub const PART_NAME_CHARS: usize = 32;

/// A name a plugin gives what it draws in one slot, from its manifest's
/// `parts`, so the interface knows which of a plugin's parts is on screen and a
/// theme can style it by name.
///
/// The interface knows the part as `<plugin-id>/<name>` ([`part_id`]), so two
/// plugins can't claim one name, and the manifest declares every name before
/// the plugin runs, so no two of one plugin's trees can either. A plugin may
/// give one slot several names; `ui.set_slot` says which one a tree is, and a
/// tree that says none is the first named for its slot. Which slots exist is
/// the interface's to say, as it is for the parts `ui` names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartDecl {
    pub name: String,
    /// The slot it is drawn in, such as `banner` or `dialog`.
    pub slot: String,
}

/// Whether a part's name is one a theme can address: 1 to
/// [`PART_NAME_CHARS`] lowercase letters, digits and `-`, starting with a
/// letter.
pub fn part_name(name: &str) -> bool {
    (1..=PART_NAME_CHARS).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The id the interface knows a plugin's named part by.
pub fn part_id(plugin: &str, name: &str) -> String {
    format!("{plugin}/{name}")
}

/// Everything wrong with a manifest's `parts`: a name a theme couldn't
/// address, one name twice, a slot that isn't a plain name, or more than
/// [`CHANGES`] of them.
pub fn check_parts(parts: &[PartDecl]) -> Result<(), ManifestError> {
    if parts.len() > CHANGES {
        return Err(ManifestError::TooMany {
            field: "named parts",
        });
    }
    for (index, part) in parts.iter().enumerate() {
        if !part_name(&part.name) {
            return Err(ManifestError::PartName);
        }
        if !plain_id(&part.slot) {
            return Err(ManifestError::Name {
                field: "a part's slot",
            });
        }
        if parts[..index].iter().any(|other| other.name == part.name) {
            return Err(ManifestError::DuplicatePart);
        }
    }
    Ok(())
}

/// A change to one of Icebreak's built-in menu rows, from a manifest's
/// `ui.menu`.
///
/// `row` is the built-in row's id, and the row is hidden, relabelled or moved
/// `before` or `after` another: not both, which the interface refuses on the
/// plugin's page rather than at the manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiRow {
    pub target: MenuTarget,
    /// The built-in row's id, as the interface names it, such as `copy-id`.
    pub row: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<WhenClause>,
}

/// The named parts of the interface a `ui` section hides or replaces.
///
/// The names are the interface's (`plugins::ui::Part` in icebreak-core), which is
/// also where a name it doesn't have is refused, since only it knows which parts
/// exist this build.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiParts {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    /// Replacing one needs the plugin's `entry` module to draw what takes its place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replace: Vec<String>,
}

/// A manifest's `ui` section: what a plugin changes in the interface Icebreak
/// already draws.
///
/// It is here, with the rest of the manifest, because the interface draws it
/// from the file alone: an install reads this and refuses what it can't draw.
/// Which colours, sizes, parts and built-in rows exist is the interface's own
/// business — it changes with Icebreak, not with the plugin ABI — so a name it
/// doesn't have is refused there, on the plugin's page, with a sentence that
/// says what it knew. Asking for any of it needs `ui.modify`, and a section
/// without that capability changes nothing rather than refusing the plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiDecl {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menu: Vec<UiRow>,
    #[serde(default, skip_serializing_if = "UiParts::is_empty")]
    pub parts: UiParts,
    /// Colour tokens, by name, as `#rgb`, `#rrggbb` or `#rrggbbaa`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, String>,
    /// Sizes, by name, in logical pixels, each clamped to its range.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sizes: BTreeMap<String, f64>,
}

impl UiParts {
    /// Whether it names nothing, which a manifest may leave out entirely.
    pub fn is_empty(&self) -> bool {
        self.hide.is_empty() && self.replace.is_empty()
    }
}

impl UiDecl {
    /// Whether it changes nothing, which a manifest may leave out entirely.
    pub fn is_empty(&self) -> bool {
        self.changes() == 0
    }

    /// How many things the section changes: a row, a part, a colour or a size
    /// each count one against [`CHANGES`].
    pub fn changes(&self) -> usize {
        self.menu.len()
            + self.parts.hide.len()
            + self.parts.replace.len()
            + self.colors.len()
            + self.sizes.len()
    }
}

/// Whether a `bool` is false, which a manifest may leave out.
pub(super) fn is_false(value: &bool) -> bool {
    !*value
}

/// The type of a generated setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingKind {
    String,
    /// A string of several lines.
    Text,
    /// `#rrggbb` or `#rrggbbaa`.
    #[serde(alias = "colour")]
    Color,
    /// Someone, a channel, a server or a role, picked from the ones the
    /// account knows; `multiple` picks any number.
    Person,
    Channel,
    Server,
    Role,
    /// A heading over the settings after it, with no value.
    Heading,
    Bool,
    Select,
    Slider,
    Number,
    Integer,
    /// A list of records the person adds to and edits.
    List,
    /// A tree the plugin draws while it runs; it carries no value of its own,
    /// which is why it needs no other field.
    Widget,
}

/// One setting the plugin's page draws for it.
///
/// This mirrors what `crates/icebreak-core/src/plugins/settings.rs` reads, field
/// for field, because two readers of one file must not disagree: the installer
/// validated a narrower shape than the interface drew, so a plugin whose
/// settings were written the way `docs/plugins/settings.md` documents them was
/// refused at install and worked when loaded from a folder. Which kinds accept
/// which fields is the interface's check, and stays there; this is the shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingDecl {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: SettingKind,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub default: Value,
    /// A select's choices: a value, or a value with a label to show for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<SettingChoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The step a slider moves in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// The longest text a string holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// A regular expression a string must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// What to say when a string doesn't match [`SettingDecl::pattern`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern_message: Option<String>,
    /// A list's fields: the settings one row holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SettingDecl>,
    /// The most rows a list holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_rows: Option<usize>,
    /// Whether this setting is drawn, and whether it can be changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<SettingWhen>,
    /// A picker holds any number of picks rather than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
    /// A string drawn hidden, as a password is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<bool>,
    /// Kept and written by the plugin, never drawn in the form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
}

/// One choice in a `select` setting: a bare value, or a value and the label to
/// show for it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingChoice {
    Value(String),
    Labelled { value: String, label: String },
}

/// Whether a setting is drawn, and whether it can be changed.
///
/// A plugin states it as tests over its own settings, so a page can hide what
/// does not apply: `show` decides whether the row is there at all, `enable`
/// whether it is there and refused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingWhen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<SettingTests>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable: Option<SettingTests>,
}

/// One test, or all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingTests {
    One(SettingTest),
    All(Vec<SettingTest>),
}

/// One test over another setting's value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingTest {
    /// The key of the setting whose value is tested.
    pub setting: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not: Option<Value>,
    /// A value this one must be one of.
    #[serde(default, rename = "in", skip_serializing_if = "Option::is_none")]
    pub any: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<bool>,
}

/// What a plugin's hook does when the plugin fails or runs late.
///
/// The default is fail open: the message goes as the person wrote it. A plugin
/// that must stop the send instead — one that encrypts what leaves — says
/// `"on_failure": "block"`, which needs `messages.intercept`, the capability
/// the review dialog already shows in its danger tone. Anything else is refused
/// with the manifest, so a plugin can't become one that stops messages by
/// accident or by an update nobody looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnFailure {
    /// The message goes unchanged, which is what a hook does by default.
    #[default]
    FailOpen,
    /// The chain may stop the send, with a reason the person is shown.
    Block,
}

impl OnFailure {
    /// Whether this is the default, which a manifest may leave out.
    pub fn is_fail_open(&self) -> bool {
        matches!(self, OnFailure::FailOpen)
    }

    /// Whether a hook's `block` outcome is honoured from this plugin.
    pub fn blocks(&self) -> bool {
        matches!(self, OnFailure::Block)
    }
}
