//! The star on a GIF in a message, which keeps it among the favourite GIFs
//! the picker shows.

use icebreak_app_state::{Action, PickerAction};
use icebreak_model::chat::Attachment;
use icebreak_rune_kit::{icons, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, row};

/// What pressing the star would do, in Discord's words.
pub(super) fn label(w: &Window, url: &str) -> &'static str {
    if w.client.state().is_favorite_gif(url) {
        tr("Remove from Favorites")
    } else {
        tr("Add to Favorites")
    }
}

/// Asks for the favourites, which say whether a GIF is one, unless they came.
pub(super) fn want(w: &mut Window) {
    if w.client.state().favorite_gifs.is_none() {
        w.dispatch(Action::Picker(PickerAction::LoadFavoriteGifs));
    }
}

/// Adds the GIF at `index` of `item` to the favourites, or takes it out.
pub(super) fn toggle(w: &mut Window, item: &str, index: usize) {
    w.dispatch(Action::Picker(PickerAction::FavoriteMessageGif {
        item: item.to_owned(),
        index,
    }));
}

/// `shown`, a file's picture or video, with the star in its corner while the
/// pointer is on it if it's a GIF. Under a finger the menu a long press opens
/// has it instead.
pub(super) fn over(w: &Window, item: &str, index: usize, file: &Attachment, shown: El) -> El {
    let Some(gif) = file.gif.as_ref().filter(|_| !w.fingers()) else {
        return shown;
    };
    let look = &w.look;
    let label = label(w, &gif.url);
    let kept = w.client.state().is_favorite_gif(&gif.url);
    let target = item.to_owned();
    let star = row()
        .key(format!("gif-star/{item}/{index}"))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .absolute(6.0, 6.0)
        .size(32.0, 32.0)
        .center()
        .radius(6.0)
        .fill(look.panel)
        .hover(look.active)
        .group_opacity(0.0, 1.0)
        .child(icons::draw(
            if kept {
                &icons::STAR_FILLED
            } else {
                &icons::STAR
            },
            20.0,
            if kept { look.accent } else { look.text },
        ))
        .on_press(move |w: &mut Window| toggle(w, &target, index));
    row()
        .hover_group()
        .on_hover_change(|w: &mut Window, inside, _: &mut rune::Tx| {
            if inside {
                want(w);
            }
        })
        .child(shown)
        .child(star)
}
