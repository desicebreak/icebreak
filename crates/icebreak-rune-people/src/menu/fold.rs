//! A menu whose submenus fold down inside it (Appearance's "Submenus": under
//! their row, not beside the menu): the row's list, a little in from the
//! rest, opening and folding up under it, sliding while "Slide submenus" is
//! on.

use rune::{El, Spring, col};

use super::{Row, item};
use icebreak_rune_kit::window::Window;

/// How far a folded list sits in from its menu's rows.
const INDENT: f32 = 12.0;
/// How long a list takes to fold open or shut.
const SLIDE: f32 = 0.12;

/// `entry`'s list, under its row `index`: its rows while `open`, none
/// (so no height) while it's folded up. Its box stays in the menu either
/// way, so the height it gains and loses can glide.
pub(super) fn list(w: &Window, entry: &Row, index: usize, open: bool, slides: bool) -> El {
    let mut fold = col().key(format!("menu/fold/{index}")).w_full().pl(INDENT);
    if slides {
        fold = fold.fold_glide(Spring::new(SLIDE, 0.0)).clip_soft(0.0);
    }
    if open {
        for (at, sub) in entry.submenu.iter().enumerate() {
            fold = fold.child(item(
                w,
                sub,
                at,
                false,
                false,
                format!("menu/sub/{index}/{at}"),
            ));
        }
    }
    fold
}
