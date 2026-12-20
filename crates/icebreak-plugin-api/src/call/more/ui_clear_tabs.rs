use super::*;

/// `ui.clear_tabs`, with `ui.modify`: takes the plugin's strip away.
/// Answers `true` (also when it had none).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiClearTabs {}

/// `ui.set_column`, with `ui.modify`: a narrow column of the plugin's own
/// between the server rail and the channel list, drawn as the rail is, with
/// the rail's tiles: a folder (its face, open, over its servers as the rail
/// nests them), a server, a line, or an item of the plugin's own (a label,
/// an icon or picture, a badge). A folder listed here stays closed in the
/// rail, its servers shown here instead, as BetterFolders does; a click on
/// a server or folder does what the rail's does, and the plugin hears
/// `column_click` for every click. One plugin's column shows at a time. The
/// column is the plugin's until `ui.clear_column` or it stops. Answers
/// `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiSetColumn {
    #[serde(default)]
    pub items: Vec<ColumnItem>,
    /// Whether a folder's own face shows over its servers (the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_faces: Option<bool>,
    /// Words for the column's tooltip when it is empty of items; the column
    /// hides without items unless `keep_open`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_open: Option<bool>,
}

impl UiSetColumn {
    /// The most items one column takes.
    pub const MOST: usize = 256;
}

/// One entry of a plugin's column: `kind` is `folder` (its `id` the folder's,
/// `discord-folder:<n>`), `server` (a server's id, bare or `discord:`),
/// `divider`, or `item` (the plugin's own: `label`, `icon` as a kit icon or
/// a picture's address, `badge` a few characters, `unread`, `selected`,
/// `tooltip`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnItem {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub selected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// An item's tile colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

impl ColumnItem {
    /// The kinds an entry may be.
    pub const KINDS: [&str; 4] = ["folder", "server", "divider", "item"];
    /// The longest id, in bytes.
    pub const ID_BYTES: usize = 128;
    /// The longest label, in characters.
    pub const LABEL_CHARS: usize = 64;
    /// The longest badge, in characters.
    pub const BADGE_CHARS: usize = 4;
    /// The longest tooltip, in characters.
    pub const TOOLTIP_CHARS: usize = 200;
}

/// `ui.clear_column`, with `ui.modify`: takes the plugin's column away.
/// Answers `true` (also when it had none).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiClearColumn {}

/// `ui.open_folder`, with `ui.modify`: opens or closes one of the rail's
/// folders (`discord-folder:<n>`) as the person's click on it would, so a
/// plugin keeps the folders as it means (BetterFolders' close others, force
/// open). The window applies it and tells every plugin `folder_toggle`.
/// Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiOpenFolder {
    pub folder: String,
    pub open: bool,
}

impl UiOpenFolder {
    /// The longest folder id, in bytes.
    pub const ID_BYTES: usize = 128;
}

/// `voice.soundboard_play`, with `voice.soundboard`: plays a soundboard
/// sound into the call the account is in, as Discord's soundboard does, so
/// everyone there hears it, and this account too. The sound must be one the
/// soundboard offers in that call (Discord's own, the call's server's, and
/// with Nitro the account's other servers'), and the account may not be
/// deafened or muted by the server: Discord's client refuses both. Answers
/// `true` once the sound is sent; Discord's own refusal later shows as the
/// soundboard's does. A leave the `voice_pre_leave` hook holds waits for the
/// sounds sent before it, as Discord's ExitSounds awaits its request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceSoundboardPlay {
    /// The sound's id, the bare snowflake.
    pub sound: String,
    /// The server the sound is from, its bare guild id; absent for one of
    /// Discord's own, and for any sound the call offers when the plugin
    /// doesn't say. A sound that isn't that server's is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// `audio.play_builtin`, with `audio.play`: plays one of the app's own sounds
/// by name, as it plays them itself: through the person's sound set, the
/// theme's sounds and a plugin's `sounds.replace`, at Settings > Sounds'
/// volume, quiet while the call is deafened or streamer mode silences sounds.
/// `sound` is one of [`crate::account::SOUND_EVENTS`] or a Discord sound's
/// name ([`crate::account::builtin_sound`]); `volume` is a percentage of that
/// loudness, 100 when absent. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioPlayBuiltin {
    pub sound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
}

/// `sounds.replace`, with `sounds.replace`: what one of the app's sounds plays
/// from now on, while the plugin is on: a file (base64 in the call, one of the
/// package's sound assets, or a kept body from `http.fetch` or `files.open`),
/// another of the app's sounds (`builtin`, named as `audio.play_builtin` names
/// them), or with none of those the event's own sound, at `volume` percent of
/// it (100 when absent). It replaces the plugin's earlier answer for `event`
/// and, for this plugin, its manifest's `sounds`; a file the person picked
/// for it on the plugin's page still comes first. The plugin first in the
/// registry's order wins an event two replace. Answers `true`; a plugin that
/// stops takes its replacements with it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundsReplace {
    /// One of [`crate::account::SOUND_EVENTS`].
    pub event: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
}

/// `sounds.clear`, with `sounds.replace`: undoes the plugin's `sounds.replace`
/// for `event`, or for every event when absent, so the sound is what it was
/// (the manifest's `sounds`, else the app's own). Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundsClear {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
}

/// `ui.focus_beside`, with no capability and behind a gesture (a keybind, a
/// widget, a menu row): typing goes to the composer of the room in split
/// view (`to: "beside"`), the conversation's (`"main"`), or the other one
/// (`"other"`), as the owner's split view moves it with Ctrl+Tab. Answers
/// `true`; an error while no room shows in split view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiFocusBeside {
    pub to: String,
}

impl UiFocusBeside {
    /// Where typing may go.
    pub const TO: [&str; 3] = ["beside", "main", "other"];
}

/// `ui.mark_beside`, with `channels.decorate`: a dot by the name of the room
/// in split view (`dot: true`), as the owner's split view marks a message
/// there while typing is on the other side, or none. Kept while the plugin
/// runs, drawn while a room shows in split view. Answers `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiMarkBeside {
    pub dot: bool,
}

/// `ui.fold_panes`, with `ui.modify`: the channel list (`sidebar`) and the
/// member list (`members`) fold to a sliver while the plugin runs, in place
/// of its last ask, and unroll while the pointer rests on them, as the
/// owner's folding panels did; `{}` unfolds them. The window does the
/// hover, the timing and the drawing. Answers `true`, or `{ "refused":
/// { pane: why } }` naming each pane the theme keeps from folding (a server
/// tree in place of the channel list, a member list it hides or puts on the
/// left), the others folding. Two plugins: the first in the plugin list wins
/// each pane.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiFoldPanes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<PaneFoldAsk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<PaneFoldAsk>,
}

/// How one pane folds; each field left out is the owner's default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaneFoldAsk {
    /// The sliver left while it's folded, [`PaneFoldAsk::WIDTH`] px: 34 for
    /// the channel list, 56 for the member list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// How long the pointer rests on it before it unrolls (120 ms), and how
    /// long after it leaves before it folds (300 ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub close_ms: Option<u32>,
    /// Unrolled, it lies over the chat (`true`, the default) or takes its
    /// room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub over: Option<bool>,
    /// Lying over the chat, it casts the theme's shadow on it (`true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<bool>,
    /// How long it takes to unroll or fold (250 ms); 0 snaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animate_ms: Option<u32>,
    /// What the channel list's sliver shows, each on unless `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliver: Option<FoldSliver>,
    /// The pin at the top of the unrolled pane (`true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_button: Option<bool>,
    /// It starts pinned, open and taking its room, as the plugin kept the
    /// person's pin: a pin restored at start, with no click behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
}

/// What a folded channel list's sliver shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoldSliver {
    /// An unread channel's icon bright, its notch at the edge and its
    /// mentions on the icon's corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<bool>,
    /// Up to three faces of who's in a voice channel under its icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<bool>,
    /// The open server's icon, or the logo on the DM home, where the header
    /// was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_icon: Option<bool>,
}

impl PaneFoldAsk {
    /// How wide a sliver may be.
    pub const WIDTH: std::ops::RangeInclusive<u32> = 24..=96;
    /// The longest delays and slide, in ms.
    pub const OPEN_MS: u32 = 1000;
    pub const CLOSE_MS: u32 = 1500;
    pub const ANIMATE_MS: u32 = 1000;
    /// The owner's defaults.
    pub const SIDEBAR_WIDTH: u32 = 34;
    pub const MEMBERS_WIDTH: u32 = 56;
    pub const DEFAULT_OPEN_MS: u32 = 120;
    pub const DEFAULT_CLOSE_MS: u32 = 300;
    pub const DEFAULT_ANIMATE_MS: u32 = 250;

    /// Why it can't be taken, if it can't: a width or a time out of range.
    pub fn refusal(&self, pane: &str) -> Option<String> {
        if let Some(width) = self.width
            && !Self::WIDTH.contains(&width)
        {
            return Some(format!(
                "{pane}'s width is {} to {} px",
                Self::WIDTH.start(),
                Self::WIDTH.end()
            ));
        }
        for (name, value, most) in [
            ("open_ms", self.open_ms, Self::OPEN_MS),
            ("close_ms", self.close_ms, Self::CLOSE_MS),
            ("animate_ms", self.animate_ms, Self::ANIMATE_MS),
        ] {
            if value.is_some_and(|value| value > most) {
                return Some(format!("{pane}'s {name} is 0 to {most}"));
            }
        }
        None
    }
}

/// `ui.pin_pane`, with `ui.modify` and behind a gesture (the plugin's
/// keybind, a widget, a menu row): pins a pane the plugin folds open,
/// taking its room, or unpins it so it folds again, as the pin at its top
/// does. Answers `true`; an error for a pane no plugin folds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiPinPane {
    /// `sidebar` or `members`.
    pub pane: String,
    pub pinned: bool,
}

#[cfg(test)]
pub(super) mod tests {
    use crate::message::Decoration;

    #[test]
    fn a_decoration_may_hide_just_the_embeds() {
        let parsed = Decoration::parse(serde_json::json!({ "hide_embeds": true })).unwrap();
        assert!(parsed.hide_embeds && !parsed.hide && !parsed.hide_media);
        assert!(Decoration::parse(serde_json::json!({ "hide_embeds": false })).is_none());
    }

    #[test]
    fn a_message_without_flags_or_embeds_writes_neither() {
        let view = crate::event::EmbedView {
            url: "https://example.com".into(),
            colour: Some(0x5865f2),
            ..Default::default()
        };
        let written = serde_json::to_value(&view).unwrap();
        assert_eq!(
            written,
            serde_json::json!({ "url": "https://example.com", "colour": 5793266 })
        );
    }
}
