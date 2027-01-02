//! What pulling a message to the left does (`icebreak_rune_kit::mobile`'s
//! `pull.rs` moves it): Reply, and farther Edit on this account's own, or Add
//! Reaction. What letting go does shows in the room the message leaves.

use icebreak_model::chat::ChatMessage;
use icebreak_rune_composer::picker::{PickerTarget, WindowPicker2};
use icebreak_rune_kit::{icons, mobile::Reach, window::Window};
use rune::{Drag, El, Icon, Tx, col, el, row};

use crate::message_menu::WindowMessageMenu2;

const ROUND: f32 = 32.0;

#[derive(Clone, Copy, PartialEq)]
enum Does {
    Reply,
    Edit,
    React,
}

impl Does {
    fn icon(self) -> &'static Icon {
        match self {
            Self::Reply => &icons::REPLY,
            Self::Edit => &icons::PENCIL,
            Self::React => &icons::SMILE_PLUS,
        }
    }

    fn run(self, w: &mut Window, item: &str, tx: &mut Tx) {
        match self {
            Self::Reply => {
                w.message_key_act(item, "R", tx);
            }
            Self::Edit => {
                w.message_key_act(item, "E", tx);
            }
            Self::React => w.open_emoji_picker_for(PickerTarget::React(item.to_owned())),
        }
    }
}

/// What a message offers: the first thing, and one farther on.
fn offers(w: &Window, message: &ChatMessage) -> Option<(Does, Option<Does>)> {
    if message.deleted || w.editing.as_ref() == Some(&message.item) {
        return None;
    }
    let more = if message.can_edit {
        Some(Does::Edit)
    } else {
        crate::actions::can_add_reaction(w, message).then_some(Does::React)
    };
    match (message.can_reply, more) {
        (true, more) => Some((Does::Reply, more)),
        (false, Some(more)) => Some((more, None)),
        (false, None) => None,
    }
}

/// `line`, a message's, which a finger pulls to the left.
pub(crate) fn pulls(w: &Window, message: &ChatMessage, line: El) -> El {
    if !w.touch() {
        return line;
    }
    let Some((near, far)) = offers(w, message) else {
        return line;
    };
    let item = message.item.clone();
    let holder = el().w_full().claims_drag_axis(true).on_drag(
        move |w: &mut Window, drag: &mut Drag, tx: &mut Tx| {
            let does = match w.pull_drag(&item, far.is_some(), drag, tx) {
                Reach::Nothing => return,
                Reach::Near => near,
                Reach::Far => far.unwrap_or(near),
            };
            does.run(w, &item, tx);
        },
    );
    // The same elements pulled or not, so that what the message plays or has
    // selected goes on.
    let line = col().w_full().child(line);
    let Some(reach) = w.pulled(&message.item) else {
        return holder.child(line);
    };
    let look = &w.look;
    let does = if reach == Reach::Far {
        far.unwrap_or(near)
    } else {
        near
    };
    let (ground, ink) = if reach == Reach::Nothing {
        (look.raised, look.secondary)
    } else {
        (look.accent, look.on_accent)
    };
    let sign = row()
        .key("message/pull")
        .pin(None, Some(0.0), Some(12.0), Some(0.0))
        .items_center()
        .child(
            row()
                .size(ROUND, ROUND)
                .center()
                .radius(ROUND / 2.0)
                .fill(ground)
                .child(icons::draw(does.icon(), 18.0, ink)),
        );
    holder
        .clip_rounded(0.0)
        .child(w.at_pull(line.fill(look.chat).paint_order(1)))
        .child(sign)
}
