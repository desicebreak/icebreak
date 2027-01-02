//! State the window keeps between frames for `area/calls`.

use crate::ui::call::Details;
use crate::ui::call::DeviceList;
use crate::ui::call::Focus;
use crate::ui::call::Popup;
use crate::ui::call::Share;
use crate::ui::call::Size;
use icebreak_audio::meter::InputMeter;
use icebreak_audio::noise::Suppressor;
use icebreak_audio::ring::Ringer;
use icebreak_model::voice::StreamAudio;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::time::Instant;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The popup open from a control, and the choices open beside a device
    /// menu.
    pub popup: Option<Popup>,
    pub listing: Option<DeviceList>,
    /// The soundboard slider's position while it is being adjusted.
    pub soundboard_volume: Option<u32>,
    /// What the soundboard is searched for.
    pub sound_search: rune::TextEdit,
    /// The frame rate typed in place of a preset.
    pub fps_typed: rune::TextEdit,
    /// The microphone's level while the input menu shows it.
    pub meter: Option<InputMeter>,
    /// The share menu's choices, once its sources are listed.
    pub share: Option<Share>,
    /// The control the open popup is above, by its key, where that isn't its
    /// own.
    pub popup_above: Option<&'static str>,
    /// What the stream shared the sound of last, which turning its sound
    /// back on shares again.
    pub last_stream_audio: Option<StreamAudio>,
    /// Someone's volume menu, from a right click on them.
    pub person: Option<crate::ui::call::Menu>,
    /// The DM call whose region picker is open.
    pub region_picker: Option<String>,
    /// Since when the call has been connected, by its room.
    pub since: Option<(String, Instant)>,
    /// The noise suppression the dock's toggle turns back on.
    pub noise_last: Suppressor,
    /// The connection's details, while they show.
    pub details: Details,
    /// The tile shown large, and the tiles shown.
    pub focus: Option<Focus>,
    pub hide_own_camera: bool,
    pub hide_non_video: bool,
    /// The large tile over the whole window, and how much closer it is.
    pub full: bool,
    pub zoom: f32,
    /// While it is, whether that put the window full screen on the desktop,
    /// and so takes it back after.
    pub filled: Option<bool>,
    /// The window is full screen on the desktop, as last drawn.
    pub window_full: Cell<bool>,
    /// How far its picture's middle is from the tile's while it's closer, and
    /// how far the drag in progress has moved it.
    pub zoom_at: [f32; 2],
    pub zoom_pulled: [f32; 2],
    /// The voice channels whose strip of members under a large tile is
    /// hidden, kept while Icebreak runs.
    pub members_hidden: HashSet<String>,
    /// The tiles popped out of the stage.
    pub popped: Vec<Focus>,
    /// Which of them stay on top of other windows.
    pub on_top: Vec<Focus>,
    /// The window each pops out into.
    pub windows: Vec<(Focus, rune::WindowHandle)>,
    /// The corner's picture: the window's corner it sits in, its width as the
    /// grip left it, and the room the window has for it.
    pub corner_left: bool,
    pub corner_top: bool,
    pub corner_width: Option<f32>,
    pub area: Option<Size>,
    /// Whose camera this account has disabled, by user id.
    pub disabled_video: BTreeSet<String>,
    /// The stage's size as the window last laid it out.
    pub stage_seen: Option<Size>,
    /// A call ringing this account, while it rings, and since when.
    pub ringer: Option<Ringer>,
    pub ring_began: Option<Instant>,
    /// The voice channel in the sidebar the pointer is on, whose people
    /// show on a card.
    pub roster: Option<String>,
    /// Last displayed whole call duration seconds, to redraw only on second ticks.
    pub last_call_secs: Option<u64>,
    /// Last displayed mic meter state (lit segments out of 24, failed flag).
    pub last_meter: Option<(u8, bool)>,
    /// Last quantized incoming-call pulse alpha (0..=255).
    pub last_ring_alpha: Option<u8>,
    /// `Prefs::revision()` when `disabled_video` was last synced from TOML.
    pub disabled_video_rev: Option<u64>,
}

impl Ui {
    /// Fits the large tile's picture to it again.
    pub fn fit(&mut self) {
        self.zoom = 1.0;
        self.zoom_at = [0.0; 2];
    }
}
