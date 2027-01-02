//! State the window keeps between frames for `area/settings`.

use crate::ui::settings::Card;
use crate::ui::settings_catalog::Key;
use icebreak_discord_voice::discord_audio::GateMeter;
use icebreak_media::camera::Camera;
use icebreak_model::picture::Feed;
use rune::Pixels;
use rune::TextEdit;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The search over the sections; a page shows while it's empty.
    pub query: TextEdit,
    /// The setting whose info button is open.
    pub more: Option<Key>,
    /// The setting a search led to, outlined on its page.
    pub found: Option<Key>,
    /// The cards that fold, opened.
    pub unfolded: Vec<Card>,
    /// The page's card marked under its row in the list: the one pressed,
    /// or the highest whose title shows.
    pub anchor: Option<Card>,
    /// The cards whose titles show.
    pub showing: Vec<Card>,
    /// Voice: the Discord gate's meter while the page shows, which plays
    /// the microphone back while the mic test runs.
    pub gate: Option<GateMeter>,
    pub mic_test: MicTest,
    pub meter: Meter,
    /// Voice: the camera being tried, its last picture, and why it
    /// couldn't start.
    pub camera: Option<(Camera, Feed)>,
    pub camera_frame: Option<Pixels>,
    pub camera_note: String,
    /// Advanced: the log as last read, or why it couldn't be.
    pub logs: Option<Result<String, String>>,
    /// Networks: the text fields of the settings that take a line, by
    /// `<network id>.<key>`, made as the person first types in one.
    pub network_edits: std::collections::HashMap<String, TextEdit>,
    /// Networks: why a network refused what was last set, by the same keys.
    pub network_errors: std::collections::HashMap<String, String>,
    /// Game Activity's editors and what they last said.
    pub games: crate::ui::settings::GamesUi,
    /// The Sounds page's call tone preview and entrance sound chooser.
    pub sounds: crate::ui::settings::SoundsUi,
    /// The Discord page's lists of accounts, opened past their first few.
    pub blocked_open: bool,
    pub ignored_open: bool,
    /// Voice & Video's open list of devices: the microphones', the speakers'
    /// or the cameras'.
    pub device_open: Option<&'static str>,
}

/// The microphone's level as it's drawn, and the gate's threshold over it.
pub struct Meter {
    /// The level in dB, which falls slower than the voice does, and when it
    /// was read.
    pub level: f32,
    pub at: f64,
    /// How wide the sensitivity's bar is.
    pub width: f32,
    /// The threshold as its field has it, and whether it's being typed.
    pub typed: TextEdit,
    pub typing: bool,
}

impl Default for Meter {
    fn default() -> Self {
        Self {
            level: -100.0,
            at: 0.0,
            width: 0.0,
            typed: TextEdit::default(),
            typing: false,
        }
    }
}

/// The mic test, as Discord's: whether it runs, whether it deafened the
/// call (to undeafen as it ends), and the call as it last saw it.
#[derive(Default)]
pub struct MicTest {
    pub testing: bool,
    pub deafened: bool,
    pub saw: (bool, bool),
}
