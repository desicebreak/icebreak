//! What a reaction chip says when the pointer stays on it: who reacted,
//! worded as Discord's client words it, once the core has the names.

use icebreak_app_state::{Action, PickerAction};
use icebreak_model::emoji;
use icebreak_text::i18n::{self, tr};
use rune::El;

use icebreak_rune_kit::window::Window;

/// A tooltip's text: `emoji` reacted by the people in `names`, of `count`.
pub fn words(emoji: &str, names: &[String], count: usize) -> String {
    let others = count.saturating_sub(names.len());
    let more = i18n::trn("{n} other", "{n} others", others);
    let people = match (names, others) {
        ([one], 0) => one.clone(),
        ([one], _) => i18n::fill(tr("{0} and {1}"), &[&one, &more]),
        ([one, two], 0) => i18n::fill(tr("{0} and {1}"), &[&one, &two]),
        ([one, two], _) => i18n::fill(tr("{0}, {1}, and {2}"), &[&one, &two, &more]),
        ([one, two, three], 0) => i18n::fill(tr("{0}, {1}, and {2}"), &[&one, &two, &three]),
        ([one, two, three, ..], _) => {
            i18n::fill(tr("{0}, {1}, {2}, and {3}"), &[&one, &two, &three, &more])
        }
        _ => i18n::fill(tr("{} people"), &[&count]),
    };
    i18n::fill(tr("{0} reacted by {1}"), &[&emoji, &people])
}

/// `chip` of reaction `key` on `item`, telling the core when the pointer is
/// on it (which fetches the names) and showing them as its help.
pub fn on_chip(w: &Window, chip: El, item: &str, key: &str) -> El {
    let (own, hovered) = (item.to_owned(), key.to_owned());
    let chip = chip.on_hover_change(move |w: &mut Window, over, _| {
        w.dispatch(Action::Picker(PickerAction::HoverReaction(
            over.then(|| (own.clone(), hovered.clone())),
        )));
    });
    match w.client.state().reaction_tip() {
        Some((tip, reaction)) if tip.item == item && tip.key == key => {
            let names = tip.names.as_deref().unwrap_or_default();
            chip.help(words(&emoji::shortcode(key), names, reaction.count))
        }
        _ => chip,
    }
}
