use super::*;

/// `discord.add_emoji`: a new emoji for a server, as a picture the plugin
/// brings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddEmoji {
    pub server: String,
    pub name: String,
    /// A PNG, JPEG or GIF, base64: the whole picture is one frame, so it is
    /// capped at 256 KB as Discord caps an emoji. Empty when `asset` names one.
    #[serde(default)]
    pub image_base64: String,
    /// One of the manifest's picture `assets`, by name, instead of bytes: how a
    /// plugin's own picture becomes an emoji a person can react with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

/// `discord.add_sticker`: a new sticker for a server, with its name, its
/// related emoji and its description.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddSticker {
    pub server: String,
    pub name: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub description: String,
    /// A PNG, JPEG or GIF, base64: one frame, capped at 512 KB as Discord
    /// caps a sticker. Empty when `asset` names one.
    #[serde(default)]
    pub image_base64: String,
    /// One of the manifest's picture `assets`, by name, instead of bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

/// `discord.reactors`' answer: one reaction of a message, as the timeline
/// Icebreak holds has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionCount {
    /// The emoji's one id: `name:id` for a custom emoji, the character for
    /// a unicode one, as `reaction_add` and `messages.react` name it.
    pub emoji: String,
    /// The reaction as the message's chips name it, `:name:` for a custom
    /// emoji, which earlier builds sent as `emoji`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    pub count: u64,
    /// Whether this account gave it.
    #[serde(default)]
    pub me: bool,
}

/// `audio.play`: a sound the plugin brings, or one of the sounds its package
/// carries.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaySound {
    /// A sound file base64: WAV, or, in a build with Discord's media stack,
    /// the MP3 and Ogg the soundboard plays too. Empty when `asset` names one.
    #[serde(default)]
    pub sound_base64: String,
    /// One of the manifest's `assets`, by name, instead of bytes in the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// A kept body instead: `http.fetch`'s `body_id` for an answer too large
    /// to come back inside one, or `files.open`'s `body`. The bytes stay in
    /// Icebreak, so a sound larger than a call can carry still plays, up to
    /// [`PlaySound::MAX_KEPT_BYTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<u64>,
    /// A sound `audio.load` kept, by the name it answered, instead of the
    /// file: nothing crosses the pipe and nothing is decoded again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// A percentage of the sound's own loudness; absent plays it as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
}

/// `audio.load`: a sound file decoded once and kept, answered with the name
/// `audio.play` plays it by, as a browser's `Audio` with `preload` loads its
/// file before it plays. The file comes as `audio.play`'s does, one of the
/// three.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadSound {
    #[serde(default)]
    pub sound_base64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<u64>,
}

/// `audio.load`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedSound {
    /// What `audio.play`'s `sound` names it by: the file's SHA-256, in hex.
    pub sound: String,
    /// How long it plays, at most the 10 seconds a sound may.
    pub duration_ms: u64,
}

impl LoadedSound {
    /// Whether `sound` has the shape of a name `audio.load` gives.
    pub fn is_name(sound: &str) -> bool {
        sound.len() == 64
            && sound
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    }
}

impl PlaySound {
    /// The largest sound a kept body or an asset may be: what the person's
    /// own pick for a replaced sound may be, since both are read whole and
    /// decoded. It holds any sound of the ten seconds Icebreak plays of a
    /// plugin's in the forms it reads (a 10 s 16-bit WAV is 1.9 MB at 48 kHz
    /// stereo, 7.7 MB at 192 kHz), so the cap that counts is the length.
    pub const MAX_KEPT_BYTES: u64 = 16 << 20;
}

/// `files.save`: a file the plugin hands the person, who chooses where it goes
/// in the system's save dialog.
///
/// The parent writes the file, never the plugin: the guest has no filesystem,
/// and the only path is the one the person picked. Exactly one of `text` and
/// `bytes_base64` is given, and the bytes are at most
/// [`crate::limits::MAX_SAVED_FILE_BYTES`], since they arrive in one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveFile {
    /// The name the dialog suggests: a file name, never a path.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_base64: Option<String>,
}

/// `files.open`: the person picks a file in the system's open dialog, titled
/// with the plugin's name and the size it may be.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenFile {
    /// What the dialog's title says the file is for, after the plugin's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// File name extensions the dialog shows, without the dot; any file when
    /// empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
}

/// `files.open`'s answer, once the person closed the dialog: the file's
/// name (never its folder), its size, its type, and the kept body that holds
/// the copy, which `http.read` reads in pieces, `messages.attach` sends and
/// `http.release` lets go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOpened {
    pub opened: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// A media type: from the file's first bytes for the kinds that say
    /// what they are, else from its extension, else
    /// `application/octet-stream`.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

impl FileOpened {
    /// The type of a file from its name and its first bytes.
    pub fn type_of(name: &str, head: &[u8]) -> &'static str {
        let starts = |magic: &[u8]| head.starts_with(magic);
        if starts(b"\x89PNG\r\n\x1a\n") {
            return "image/png";
        }
        if starts(&[0xff, 0xd8, 0xff]) {
            return "image/jpeg";
        }
        if starts(b"GIF87a") || starts(b"GIF89a") {
            return "image/gif";
        }
        if starts(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
            return "image/webp";
        }
        if starts(b"RIFF") && head.get(8..12) == Some(b"WAVE") {
            return "audio/wav";
        }
        if starts(b"OggS") {
            return "audio/ogg";
        }
        if starts(b"ID3") || starts(&[0xff, 0xfb]) {
            return "audio/mpeg";
        }
        if starts(b"%PDF-") {
            return "application/pdf";
        }
        if starts(b"PK\x03\x04") {
            return "application/zip";
        }
        if head.get(4..8) == Some(b"ftyp") {
            return "video/mp4";
        }
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default();
        match extension.as_str() {
            "txt" | "log" => "text/plain",
            "md" => "text/markdown",
            "csv" => "text/csv",
            "json" => "application/json",
            "css" => "text/css",
            "js" => "text/javascript",
            "html" | "htm" => "text/html",
            "xml" => "application/xml",
            "svg" => "image/svg+xml",
            "toml" => "application/toml",
            "yaml" | "yml" => "application/yaml",
            _ => "application/octet-stream",
        }
    }
}

/// `files.save`'s answer, once the person closed the dialog.
///
/// The name of the file they saved, and never the folder: the path would tell
/// a plugin the person's account name and how their disk is laid out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSaved {
    pub saved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `assets.get`: one of the package's own assets, by its manifest name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetGet {
    pub name: String,
}

/// `assets.get`'s answer: the asset's kind and its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetBytes {
    pub name: String,
    pub kind: crate::assets::AssetKind,
    pub bytes: u64,
    pub bytes_base64: String,
}

/// `voice.state`'s answer, and the `voice_state` event's payload: the call this
/// account is in, as the call panel shows it. Read-only: nothing here mutes,
/// moves or hears anyone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceView {
    /// The voice channel or the DM the call is in.
    pub room: String,
    /// The name the call panel shows for it.
    pub name: String,
    /// The server, for a voice channel of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// `joining`, `connected` or `reconnecting`.
    pub phase: String,
    /// This account's microphone is off.
    pub muted: bool,
    /// This account hears nothing.
    pub deafened: bool,
    /// This account shares its screen.
    pub streaming: bool,
    /// This account's camera is on.
    pub video: bool,
    /// Whose stream this account watches, by person id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watching: Option<String>,
    /// Who is in the call, this account included, in the call panel's order.
    /// At most [`VoiceView::MAX_PEOPLE`].
    pub people: Vec<VoicePerson>,
}

impl VoiceView {
    /// The most people one answer lists: a stage of thousands is a list no
    /// plugin needs whole, and the answer stays far under a frame.
    pub const MAX_PEOPLE: usize = 99;
}

/// `voice.settings`'s answer: the person's microphone and speakers, their
/// volumes and noise suppression, as the Voice & video page shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSettings {
    /// The microphone's volume, 0 to 200, where 100 is as it comes.
    pub input_volume: u8,
    /// The call's volume through the speakers, 0 to 200.
    pub output_volume: u8,
    /// The microphone chosen, by device id; none is the system's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// Every microphone and speaker the system has, as the page lists them.
    pub microphones: Vec<VoiceDevice>,
    pub speakers: Vec<VoiceDevice>,
    /// `deepfilternet`, `rnnoise` or `off`.
    pub noise_suppression: String,
}

/// A microphone or a speaker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceDevice {
    pub id: String,
    pub name: String,
}

/// `voice.set`: any of the settings `voice.settings` reads, the rest left as
/// they are. Each is what the person picking it on the Voice & video page
/// does, kept for next time the same way.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceSet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_volume: Option<u8>,
    /// A device id from `voice.settings`' lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
    /// `deepfilternet`, `rnnoise` or `off`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_suppression: Option<String>,
    /// This account's own microphone mute, as the Mute button sets it:
    /// unmuting undeafens too, as the button does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<bool>,
    /// This account's own deafen, as the Deafen button sets it: deafening
    /// mutes as well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deafened: Option<bool>,
}

impl VoiceSet {
    /// The loudest a volume goes, as the page's sliders do.
    pub const MAX_VOLUME: u8 = 200;
    /// The noise suppressors, by the names `noise_suppression` takes.
    pub const SUPPRESSORS: [&str; 3] = ["deepfilternet", "rnnoise", "off"];

    /// What's wrong with it, if anything.
    pub fn check(&self) -> Result<(), String> {
        for volume in [self.input_volume, self.output_volume]
            .into_iter()
            .flatten()
        {
            if volume > Self::MAX_VOLUME {
                return Err(format!("a volume is 0 to {}", Self::MAX_VOLUME));
            }
        }
        if let Some(name) = &self.noise_suppression
            && !Self::SUPPRESSORS.contains(&name.as_str())
        {
            return Err(format!(
                "noise_suppression is one of {}",
                Self::SUPPRESSORS.join(", ")
            ));
        }
        if *self == VoiceSet::default() {
            return Err("voice.set names nothing to change".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod voice_set_tests {
    use super::VoiceSet;

    #[test]
    fn a_voice_set_names_something_within_the_sliders() {
        let set = |value: serde_json::Value| serde_json::from_value::<VoiceSet>(value).unwrap();
        assert!(
            set(serde_json::json!({ "input_volume": 150 }))
                .check()
                .is_ok()
        );
        assert!(
            set(serde_json::json!({ "output_volume": 201 }))
                .check()
                .is_err()
        );
        assert!(
            set(serde_json::json!({ "noise_suppression": "krisp" }))
                .check()
                .is_err()
        );
        assert!(
            set(serde_json::json!({})).check().is_err(),
            "nothing to change"
        );
        assert!(serde_json::from_value::<VoiceSet>(serde_json::json!({ "gain": 1 })).is_err());
    }
}

/// `microphone.play`: one of the plugin's recordings played here, at a volume
/// from 0 to 100, so the person hears it before `messages.voice` sends it; or
/// `{ "stop": true }`, which stops it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MicrophonePlay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop: bool,
}

/// One person in the call.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePerson {
    /// Who they are, by Discord or Matrix user id.
    pub id: String,
    /// Their name, as the call shows it.
    #[serde(default)]
    pub name: String,
    /// Whether it is this account.
    #[serde(default)]
    pub own: bool,
    pub muted: bool,
    pub deafened: bool,
    /// Muted or deafened by the server, rather than by themselves.
    #[serde(default)]
    pub server_muted: bool,
    pub speaking: bool,
    /// Sharing their screen.
    pub streaming: bool,
    /// Their camera is on.
    pub video: bool,
}

/// `audio.speak`: what the OS's speech says, and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speak {
    pub text: String,
    /// A voice the system's speech has, by its name; the default otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// How fast, in percent of the system's own: 50 is half, 200 twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<u16>,
    /// How loud, 0 to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
}
