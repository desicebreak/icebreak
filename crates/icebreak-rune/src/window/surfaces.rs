//! Which dialogs, cards and panels stand over the conversation. Rune plays
//! an entrance only for what a press in the window brought; many of these
//! come with Discord's reply to one, so their coming and going asks for it.
//! What else the backend brings, as messages and rooms, still shows at once.

use icebreak_rune_kit::window::Window;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::toasts;
use rune::Tx;

/// Plays the entrance or the exit of a surface that came or went since the
/// last frame.
pub(super) fn follow(w: &mut Window, tx: &mut Tx) {
    let now = standing(w);
    if std::mem::replace(&mut w.surfaces, now) != now {
        tx.animated();
    }
}

/// A bit for each surface that stands, and how many toasts do.
pub(super) fn standing(w: &Window) -> u64 {
    let state = w.client.state();
    let calls = &w.areas.calls;
    let stands = [
        state.switcher.is_some(),
        state.new_dm.is_some(),
        state.poll_draft.is_some(),
        state.create_server.is_some(),
        state.join.is_some(),
        state.leave.is_some(),
        state.channel_dialog.is_some(),
        state.interaction_modal.is_some(),
        state.select_menu.is_some(),
        state.server_settings.is_some(),
        state.channel_settings.is_some(),
        state.invite.is_some(),
        state.person_dialog.is_some(),
        !state.mfa.is_empty(),
        state.switch_voice.is_some(),
        state.forwarding.is_some(),
        state.viewer.is_some(),
        state.profile.is_some(),
        w.areas.profile.card.shown,
        state.role.is_some(),
        state.reactions.is_some(),
        state.pins.is_some(),
        state.search.is_some(),
        state.aside.is_some(),
        state.add_people.is_some(),
        state.oauth.is_some(),
        state.gift.is_some(),
        icebreak_rune_settings::problems::stands(w),
        calls.ring_began.is_some(),
        calls.share.as_ref().is_some_and(|share| share.listed()),
    ];
    let bits = stands
        .iter()
        .fold(0, |bits, stands| bits << 1 | u64::from(*stands));
    // Only plugins show toasts, and a phone has none.
    #[cfg(feature = "plugins")]
    let bits = bits | (toasts::waiting(w) as u64) << 32;
    bits
}
