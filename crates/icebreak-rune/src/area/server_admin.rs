//! Server administration around the sidebar: the DM filter, the voice
//! channels' Show All, the Events list under a server's name and the Server
//! Boosts dialog.

use std::collections::HashSet;

use icebreak_core::application::Navigation;
use rune::{El, TextEdit, Tx, WakeKey};

use super::Layer;
use crate::window::Window;

/// What this area keeps between frames.
pub struct Ui {
    /// The DM list's filter, which goes when the rail goes elsewhere.
    pub filter: TextEdit,
    /// A channel or category being dragged in the sidebar.
    pub arranging: Option<crate::view::arrange::Arranging>,
    filtered_in: Option<Navigation>,
    /// The servers whose list shows all their voice channels, by id.
    pub voice_all: HashSet<String>,
    /// The open server's Events list shows under its row.
    pub events_open: bool,
    /// The open server's Server Boosts dialog shows.
    pub boosts_open: bool,
    /// The member list's Activity panel shows all its cards.
    pub activity_open: bool,
    /// Seconds left of the warning before a backup code, and which
    /// prompt's warning that counts, by its id and when it showed.
    pub mfa_left: u32,
    /// The open verification form's text answers, and what the core was told.
    pub answers: Vec<TextEdit>,
    answers_told: Vec<String>,
    /// Peeking at a room with Alt held.
    pub peek: crate::view::peek::Peeking,
    mfa_wait: Option<(u64, f64)>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            filter: TextEdit::new(""),
            filtered_in: None,
            voice_all: HashSet::new(),
            events_open: false,
            boosts_open: false,
            activity_open: false,
            mfa_left: 0,
            answers: Vec::new(),
            answers_told: Vec::new(),
            peek: Default::default(),
            arranging: None,
            mfa_wait: None,
        }
    }
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer == Layer::Overlay && w.areas.server_admin.boosts_open {
        w.areas.server_admin.boosts_open = false;
        return true;
    }
    false
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let place = w.client.state().navigation.clone();
    let ui = &mut w.areas.server_admin;
    if ui.filtered_in.as_ref() != Some(&place) {
        ui.filtered_in = Some(place.clone());
        ui.filter = TextEdit::new("");
        ui.events_open = false;
        ui.boosts_open = false;
    }
    let voice_all = matches!(&place, Navigation::Server(id) if ui.voice_all.contains(id));
    // With the quick switcher doing the DM search, the list isn't filtered.
    let query = if w.prefs.flag("dm_search_switcher", false) {
        String::new()
    } else {
        ui.filter.text.clone()
    };
    let mut changed = w.lists.options(&query, voice_all);
    changed |= mfa_wait(w, tx);
    changed |= crate::view::peek::sync(w, tx);
    verification_answers(w);
    changed
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    if w.areas.server_admin.boosts_open
        && let Some(dialog) = crate::view::boosts::dialog(w)
    {
        out.push(dialog);
    }
    if let Some(peek) = crate::view::peek::view(w) {
        out.push(peek);
    }
}

/// How long Discord's warning before a backup code holds its button back.
const MFA_WAIT: f64 = 10.0;
const MFA_TICK: WakeKey = WakeKey::new(0x006d_6661_7469_636b);

/// Counts the warning's wait down a second at a time while one shows;
/// true when the seconds left changed.
fn mfa_wait(w: &mut Window, tx: &mut Tx) -> bool {
    let warning = w
        .client
        .state()
        .mfa
        .first()
        .filter(|prompt| prompt.warning())
        .map(|prompt| prompt.id);
    let ui = &mut w.areas.server_admin;
    let left = match warning {
        None => {
            ui.mfa_wait = None;
            0
        }
        Some(id) => {
            let now = tx.clock();
            let started = match ui.mfa_wait {
                Some((shown, started)) if shown == id => started,
                _ => {
                    ui.mfa_wait = Some((id, now));
                    now
                }
            };
            let left = (MFA_WAIT - (now - started)).ceil().max(0.0) as u32;
            if left > 0 {
                tx.wake_after_key(MFA_TICK, std::time::Duration::from_secs(1));
            }
            left
        }
    };
    std::mem::replace(&mut ui.mfa_left, left) != left
}

/// Keeps the verification form's text answers and the core's in step:
/// what is typed goes to the core, once per change.
fn verification_answers(w: &mut Window) {
    use icebreak_core::{application::Action, chat::VerificationAnswer};
    let fields: Vec<String> = match w
        .client
        .state()
        .onboarding()
        .filter(|screen| screen.on_verification())
        .and_then(|screen| screen.verification.as_ref())
    {
        Some(form) => form
            .fields
            .iter()
            .map(|field| match &field.answer {
                Some(VerificationAnswer::Text(text)) => text.clone(),
                _ => String::new(),
            })
            .collect(),
        None => Vec::new(),
    };
    let ui = &mut w.areas.server_admin;
    if ui.answers.len() != fields.len() {
        ui.answers = fields
            .iter()
            .map(|text| TextEdit::new(text.as_str()))
            .collect();
        ui.answers_told = fields;
        return;
    }
    let mut typed = Vec::new();
    for (index, edit) in ui.answers.iter().enumerate() {
        if edit.text != ui.answers_told[index] {
            ui.answers_told[index].clone_from(&edit.text);
            typed.push((index, edit.text.clone()));
        }
    }
    for (index, text) in typed {
        w.client
            .dispatch(Action::SetVerificationText { index, text });
    }
}
