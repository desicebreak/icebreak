//! The dialogs a server's, category's or channel's menu opens: the invite
//! link, Join a Server, Create a Server, making, copying or deleting a
//! channel, leaving, Edit Group, Sync permissions and a server's privacy.
//! What each shows and does is the core's; the window keeps only what's
//! being chosen or typed (`area::servers::Ui`, `ServersUi`).

mod channel;
mod create;
mod group;
mod invite;
mod join;
mod leave;
mod privacy;

use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

pub use channel::channel_modal;
pub use create::create_modal;
pub use group::group_edit_modal;
pub use invite::invite_modal;
pub use join::join_modal;
pub use leave::leave_modal;
pub use privacy::{move_sync_modal, privacy_modal};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    window::Window,
};

/// Dialog widths: the invite's and the channel's, and Join a Server's.
pub(super) const WIDE: f32 = 460.0;
pub(super) const NARROW: f32 = 440.0;

/// A dialog's frame over a dimmed window: the title with a close button,
/// the body, and the buttons at the foot. Clicking outside closes it.
pub(super) fn frame(
    w: &Window,
    prefix: &str,
    width: f32,
    title: &str,
    close: fn(&mut Window),
    body: Vec<El>,
    buttons: Vec<El>,
) -> El {
    let look = &w.look;
    let mut modal = col()
        .key(format!("{prefix}modal"))
        .w(width)
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(title.to_owned())
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(icons::icon_button(
                    look,
                    format!("{prefix}close"),
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    close,
                )),
        );
    for part in body {
        modal = modal.child(part);
    }
    if !buttons.is_empty() {
        modal = modal.child(
            row()
                .w_full()
                .justify_end()
                .items_center()
                .gap(8.0)
                .children(buttons),
        );
    }
    backdrop(&format!("{prefix}backdrop"), modal, close)
}

pub(super) fn backdrop(key: &str, modal: El, dismiss: fn(&mut Window)) -> El {
    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key(key)
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(0.55))
                .on_press(dismiss),
        )
        .child(el().w_full().h_full().center().child(modal))
}

/// Choices side by side, the chosen one filled; each press runs `pick`
/// with its index.
pub(super) fn choices(
    look: &Look,
    key: &str,
    labels: &[&str],
    chosen: usize,
    pick: fn(&mut Window, usize),
) -> El {
    let mut bar = row().w_full().gap(6.0).flex_wrap();
    for (index, label) in labels.iter().enumerate() {
        bar = bar.child(small_button(
            look,
            format!("{key}/{index}"),
            *label,
            if index == chosen {
                Kind::Primary
            } else {
                Kind::Plain
            },
            move |w| pick(w, index),
        ));
    }
    bar
}

/// A checkbox: a box, filled with a tick when on.
pub fn checkbox(look: &Look, on: bool) -> El {
    let mut face =
        el().size(18.0, 18.0)
            .radius(4.0)
            .center()
            .fill(if on { look.accent } else { look.field });
    if on {
        face = face.child(rune::icon(&icons::CHECK, 14.0).color(look.on_accent));
    }
    face
}
