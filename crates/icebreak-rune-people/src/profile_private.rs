//! What a private profile says of itself. Discord marks one with `private`
//! on `GET /users/{id}/profile` and leaves out its bio, pronouns, badges and
//! connections for anyone who isn't a friend.

use icebreak_app_state::AppState;
use icebreak_model::chat::Profile;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    profile_look::{Offer, offer, own},
};
use icebreak_text::i18n::{self, tr};
use rune::{El, row, text};

/// The bar's height, which the card's banner goes under.
const BAR: f32 = 32.0;

/// Whether it's private to this account: one's own hides nothing from it.
pub(super) fn is(state: &AppState, profile: &Profile) -> bool {
    profile.private && !own(state, profile)
}

/// The bar over the banner.
pub(super) fn bar(look: &Look) -> El {
    let words = tr("Private Profile");
    row()
        .key("profile/private")
        .label(words)
        .w_full()
        .h(BAR)
        .gap(6.0)
        .center()
        .fill(look.raised)
        .child(icons::draw(&icons::LOCK, 14.0, look.text))
        .child(text(words).font(type_::NAME).color(look.text))
}

/// That some of it is hidden, and what shows more of it.
pub(super) fn note(state: &AppState, look: &Look, profile: &Profile) -> El {
    let words = if offer(state, profile) == Offer::Add {
        tr("{}'s profile is private, so some info is hidden. Add them as a friend to see more.")
    } else {
        tr("{}'s profile is private, so some info is hidden.")
    };
    row()
        .key("profile/private-note")
        .w_full()
        .padding(12.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(i18n::fill(words, &[&profile.name]))
                .font(type_::MENU)
                .color(look.secondary)
                .wrap()
                .shrink()
                .min_w(0.0),
        )
}
