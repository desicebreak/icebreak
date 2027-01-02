//! Server administration around the sidebar: the DM filter, the voice
//! channels' Show All, the Events list under a server's name and the Server
//! Boosts dialog.

use icebreak_app_state::{Navigation, OverlayAction};
use rune::{El, TextEdit, Tx, WakeKey};

use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer == Layer::Overlay && w.areas.server_admin.boosts_open {
        w.areas.server_admin.boosts_open = false;
        return true;
    }
    false
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let place = &w.client.state().navigation;
    let ui = &mut w.areas.server_admin;
    if ui.filtered_in.as_ref() != Some(place) {
        ui.filtered_in = Some(place.clone());
        ui.filter = TextEdit::new("");
        ui.events_open = false;
        ui.boosts_open = false;
    }
    let voice_all = matches!(place, Navigation::Server(id) if ui.voice_all.contains(id));
    // With the quick switcher doing the DM search, the list isn't filtered.
    let query = if w.prefs.dm_search_switcher() {
        ""
    } else {
        ui.filter.text.as_str()
    };
    let mut changed = w.lists.options(query, voice_all);
    changed |= mfa_wait(w, tx);
    crate::server_settings::ban_record::follow(w, tx);
    changed |= crate::server_settings::live::sync(w, tx);
    verification_answers(w);
    changed
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    if w.areas.server_admin.boosts_open
        && let Some(dialog) = crate::boosts::dialog(w)
    {
        out.push(dialog);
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
    use icebreak_app_state::Action;
    use icebreak_protocol::chat::VerificationAnswer;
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
            .dispatch(Action::Overlay(OverlayAction::SetVerificationText {
                index,
                text,
            }));
    }
}
