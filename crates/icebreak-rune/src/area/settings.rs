//! Settings: the catalog, search and reset, and the pages without a theme.
//! What Settings keeps between frames lives here; the pages that use it
//! are under `view/settings/`.

use icebreak_core::{camera::Camera, discord_audio::GateMeter, picture::Feed};
use rune::{El, Pixels, TextEdit, Tx};

use super::Layer;
use crate::{
    view::settings::{Card, Key},
    window::Window,
};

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
    /// Voice: the Discord gate's meter while the page shows, which plays
    /// the microphone back while the mic test runs.
    pub gate: Option<GateMeter>,
    pub mic_test: MicTest,
    /// Voice: the camera being tried, its last picture, and why it
    /// couldn't start.
    pub camera: Option<(Camera, Feed)>,
    pub camera_frame: Option<Pixels>,
    pub camera_note: String,
    /// Advanced: the log as last read, or why it couldn't be.
    pub logs: Option<Result<String, String>>,
    /// Game Activity's editors and what they last said.
    pub games: crate::view::settings::GamesUi,
    /// The Sounds page's call tone preview and entrance sound chooser.
    pub sounds: crate::view::settings::SoundsUi,
    /// The Discord page's lists of accounts, opened past their first few.
    pub blocked_open: bool,
    pub ignored_open: bool,
}

/// The mic test, as Discord's: whether it runs, whether it deafened the
/// call (to undeafen as it ends), and the call as it last saw it.
#[derive(Default)]
pub struct MicTest {
    pub testing: bool,
    pub deafened: bool,
    pub saw: (bool, bool),
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer != Layer::Overlay || !w.settings.open {
        return false;
    }
    let ui = &mut w.areas.settings;
    if !ui.query.text.is_empty() {
        ui.query.replace_text("");
        return true;
    }
    ui.more.take().is_some()
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    crate::view::settings::sync(w, tx)
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(_w: &Window, _out: &mut Vec<El>) {}
