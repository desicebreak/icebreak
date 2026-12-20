//! The call this account is in, wherever the window shows it:
//! `dock.rs` above the account's card, `popups/` what opens from the
//! controls (devices, Go Live, the soundboard, someone's volume), and
//! `slider.rs` the volume track they share.

use icebreak_model::voice::Phase;
use icebreak_model::voice::{Participant, State};
use rune::{El, row, text};

use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

pub mod corner;
pub mod details;
pub mod dm;
pub mod dock;
pub mod popout;
pub mod popout_window;
pub mod popups;
pub mod roster;
pub mod slider;
pub mod stage;
pub mod stage_controls;
mod stage_layout;
pub mod stage_view;
mod tile_view;

pub use popups::Popup;

/// The call can be spoken in: connected, or getting back to it.
pub fn ready(voice: &State) -> bool {
    matches!(voice.phase, Phase::Connected | Phase::Reconnecting)
}

/// Someone heard speaking, as their tile rings green.
pub fn speaking(person: &Participant) -> bool {
    person.speaking && !person.muted && person.connected
}

/// What this account's sharing is doing, in words.
pub fn share_status(voice: &State) -> &'static str {
    use icebreak_model::voice::SharePhase;
    use icebreak_text::i18n::tr;
    match voice.sharing.as_ref().map(|sharing| sharing.phase) {
        Some(SharePhase::Choosing) => tr("Choose what to share"),
        Some(SharePhase::Starting) => tr("Starting your stream..."),
        Some(SharePhase::Live) => tr("Live"),
        None => "",
    }
}

/// Whether this account can share its screen here: connected to a call
/// whose network shares screens, outside the preview.
pub fn can_share(w: &Window) -> bool {
    let state = w.client.state();
    let voice = &state.voice;
    !state.preview
        && voice.phase == Phase::Connected
        && voice.room.as_deref().is_some_and(|room| {
            icebreak_model::network::Network::of(room)
                .info()
                .calls
                .contains(icebreak_model::capability::CallCapability::ScreenShare)
        })
}

/// What a control does, if it can.
pub type Press = Option<std::rc::Rc<dyn Fn(&mut Window)>>;

/// A control of the call: its words on a small button, lit while `on`,
/// greyed while it has no `press`.
pub fn control(look: &Look, key: impl Into<String>, label: &str, on: bool, press: Press) -> El {
    let (ground, ink) = if on {
        (look.accent, look.on_accent)
    } else {
        (look.raised, look.text)
    };
    let enabled = press.is_some();
    let mut button = row()
        .key(key.into())
        .role("button")
        .label(label)
        .focusable(enabled)
        .h(28.0)
        .px(8.0)
        .center()
        .radius(6.0)
        .fill(if enabled { ground } else { ground.alpha(0.5) })
        .child(
            text(label)
                .font(type_::SMALL)
                .color(ink)
                .truncate()
                .min_w(0.0),
        );
    if let Some(press) = press {
        button = button
            .hover(ground.mix(look.text, 0.08))
            .on_press(move |w: &mut Window| press(w));
    }
    button
}

/// `press` for [`control`].
pub fn pressing(f: impl Fn(&mut Window) + 'static) -> Press {
    Some(std::rc::Rc::new(f))
}
