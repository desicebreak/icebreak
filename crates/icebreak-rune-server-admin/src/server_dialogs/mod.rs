//! The dialogs a server's, category's or channel's menu opens: the invite
//! link, Join a Server, Create a Server, making, copying or deleting a
//! channel, leaving, Edit Group, Sync permissions, a server's privacy, a
//! folder's settings and a new event.
//! What each shows and does is the core's; the window keeps only what's
//! being chosen or typed (`area::servers::Ui`, `ServersUi`).

mod channel;
mod create;
mod event;
mod folder;
mod group;
mod invite;
mod invite_friends;
mod join;
mod leave;
mod privacy;

use icebreak_rune_kit::chrome::modal::backdrop;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

pub use channel::channel_modal;
pub use create::create_modal;
pub use event::{blank as blank_event, event_modal};
pub use folder::folder_modal;
pub use group::group_edit_modal;
pub use invite::invite_modal;
pub use join::join_modal;
pub use leave::leave_modal;
pub use privacy::{move_sync_modal, privacy_modal};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{
    look::{Look, type_},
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
        .w(w.card_width(width))
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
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
    modal = w.scrolling(modal, prefix.trim_end_matches('/'), body);
    if !buttons.is_empty() {
        let mut foot = row()
            .w_full()
            .justify_end()
            .items_center()
            .gap(8.0)
            .children(buttons);
        if w.compact() {
            foot = foot.flex_wrap();
        }
        modal = modal.child(foot);
    }
    backdrop(
        prefix.trim_end_matches('/'),
        w.clear(modal).modal(true, close),
        close,
    )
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
