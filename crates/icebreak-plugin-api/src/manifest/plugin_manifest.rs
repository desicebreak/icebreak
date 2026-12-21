use super::*;

/// A plugin, as its `icebreak-plugin.toml` declares it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginManifest {
    /// The JSON Schema this file was written against, for an editor.
    ///
    /// It means nothing to Icebreak: it is here so an editor checks the file as
    /// it is typed, which is the same `deny_unknown_fields` strictness moved to
    /// where a misspelled key is cheap to find. Left out when written back.
    #[serde(default, rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// The guest ABI and interface version this plugin was built for.
    pub api: u32,
    pub id: PluginId,
    pub name: String,
    pub version: Version,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// Where the source that was reviewed lives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_icebreak: Option<Version>,
    /// The networks it works on, by the id each gives (`discord`, `matrix`,
    /// `fluxer`). Absent, it works on any network. It sees only the rooms,
    /// messages and events of the networks it lists, and a call aimed at
    /// another is refused. An id no build carries is allowed: the plugin
    /// simply has nothing to run on there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub networks: Option<Vec<String>>,

    /// The Luau module, relative to the manifest. Absent for a plugin
    /// that only sets named points or changes the interface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<PathBuf>,
    /// The pictures and sounds it carries, by the name the plugin uses for
    /// each and its path inside the plugin's folder. Read, measured and sniffed
    /// at install ([`crate::assets`]), and handed to the plugin by name only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assets: BTreeMap<String, PathBuf>,

    #[serde(default)]
    pub limits: Limits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation: Option<Activation>,
    #[serde(default)]
    pub permissions: Permissions,

    #[serde(default)]
    pub commands: Vec<CommandDecl>,
    /// Rows it adds to the menus of Icebreak's own interface.
    #[serde(default)]
    pub menus: Vec<MenuDecl>,
    /// Buttons it adds to the bottom of the server rail, drawn from the
    /// manifest so they appear without the plugin running.
    #[serde(default)]
    pub rail_items: Vec<ButtonDecl>,
    /// Buttons it adds to a conversation's header, the same way.
    #[serde(default)]
    pub header_buttons: Vec<ButtonDecl>,
    /// What it changes in the interface Icebreak already draws.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiDecl>,
    /// The names it gives what it draws in its slots.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartDecl>,
    #[serde(default)]
    pub settings: Vec<SettingDecl>,

    /// What happens when this plugin fails or runs late in a hook.
    #[serde(default, skip_serializing_if = "OnFailure::is_fail_open")]
    pub on_failure: OnFailure,

    /// Plugins this one needs; it activates after them.
    #[serde(default)]
    pub dependencies: BTreeMap<PluginId, VersionReq>,
    /// Plugins this one uses when they are enabled.
    #[serde(default)]
    pub optional_dependencies: BTreeMap<PluginId, VersionReq>,
    /// Named behaviours this plugin switches.
    #[serde(default)]
    pub tweaks: BTreeMap<String, Value>,
    /// Actions the person may bind to keys in Settings → Keybinds:
    /// `keybinds`. The plugin hears the action, never the key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keybinds: Vec<crate::account::KeybindDecl>,
    /// Icebreak's sound events it plays its own sound for, each naming one of
    /// its sound `assets`: `sounds.replace`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sounds: BTreeMap<String, String>,
    /// The services it signs in to with its own app: `oauth.login`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oauth: Vec<crate::account::OAuthDecl>,
    /// The clicks on the sidebar's channel and DM rows it takes in place of
    /// opening the room, each one of [`ROW_CLICKS`]: `channels.decorate`. A
    /// plain click always opens the room.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_clicks: Vec<String>,
    /// Where a channel, thread or DM row of the sidebar may be dragged for
    /// it, each one of [`ROW_DRAGS`]: `channels.decorate`. The window draws
    /// the drag and the drop zone, and a row let go there reaches the plugin
    /// as `row_drop { room, zone }`, the person's gesture.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_drags: Vec<String>,
}

/// The clicks on a sidebar row a plugin may take: with Ctrl (Cmd on a Mac),
/// Shift, Alt, Ctrl and Shift together, or the middle button.
pub const ROW_CLICKS: [&str; 5] = ["ctrl", "shift", "alt", "ctrl+shift", "middle"];

/// Where a sidebar row may be dragged for a plugin: onto the conversation's
/// right half, beside it.
pub const ROW_DRAGS: [&str; 1] = ["beside"];
