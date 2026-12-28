//! The card a click on an emoji in a message, or on its sticker, opens: what
//! it is and the server it's from. What it says is the core's
//! (`icebreak_app_conversation::emoji_card`).

use icebreak_app_conversation::{emoji_for, sticker};
use icebreak_app_state::{
    Action, Navigation, OverlayAction,
    emoji_card::{Card, EMOJI_FROM, STICKER_FROM, Target},
};
use rune::{Align, El, Side, col, el, row, text};

use crate::{
    look::type_,
    motion,
    pictures::{self, Kind},
    ui::areas::menus::EmojiCard,
    widgets::server_icon,
    window::Window,
};

const WIDTH: f32 = 300.0;
const FACE: f32 = 48.0;
/// The card's gap under what was clicked, and above it without room.
const GAP: f32 = 4.0;
/// About half a line: a press is noted as a point, and the card stands clear
/// of the emoji around it.
const REACH: f32 = 12.0;

/// What the card is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Emoji(Target),
    /// Attachment `index` of message `item`.
    Sticker {
        item: String,
        index: usize,
    },
}

/// Opens `subject`'s card where the window was last pressed, and asks how
/// many are online in the server it's from.
pub fn open(w: &mut Window, subject: Subject) {
    let Some(card) = card(w, &subject) else {
        return;
    };
    if let Some(server) = card.server {
        w.dispatch(Action::PreviewServer(server.id));
    }
    let at = w.areas.profile.card.pressed.unwrap_or_default();
    w.areas.menus.emoji_card = Some(EmojiCard { subject, at });
}

fn card(w: &Window, subject: &Subject) -> Option<Card> {
    let app = &w.client.app;
    match subject {
        Subject::Emoji(target) => Some(emoji_for(app, target)),
        Subject::Sticker { item, index } => sticker(app, item, *index),
    }
}

/// Lets go of a card whose message went. True when it did.
pub fn sync(w: &mut Window) -> bool {
    let gone = w
        .areas
        .menus
        .emoji_card
        .as_ref()
        .is_some_and(|open| card(w, &open.subject).is_none());
    if gone {
        w.areas.menus.emoji_card = None;
    }
    gone
}

fn face(w: &Window, subject: &Subject, card: &Card) -> Option<El> {
    let state = w.client.state();
    let picture = match subject {
        Subject::Emoji(Target::Unicode(emoji)) => {
            let style = rune::TextStyle::new(FACE * 0.8, 400.0);
            return Some(
                el().size(FACE, FACE)
                    .center()
                    .child(text(emoji).font(style)),
            );
        }
        Subject::Emoji(Target::Custom(_)) => {
            let picture = state.pictures.get(card.picture.as_deref()?)?;
            pictures::image_as(picture, Kind::Emoji)
        }
        Subject::Sticker { item, index } => {
            let file = state.message(item)?.attachments.get(*index)?;
            pictures::image_as(file.preview.as_ref()?, Kind::Sticker)
        }
    };
    Some(picture?.size(FACE, FACE))
}

/// The open card, for a layer that closes it.
pub fn view(w: &Window, open: &EmojiCard) -> Option<El> {
    let look = &w.look;
    let card = card(w, &open.subject)?;
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0);
    if !card.name.is_empty() {
        words = words.child(
            text(card.name.as_str())
                .key("card/emoji/name")
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
    }
    words = words.child(
        text(card.description.as_str())
            .font(type_::SMALL)
            .color(look.secondary)
            .wrap(),
    );
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .children(face(w, &open.subject, &card))
        .child(words);
    let mut body = col()
        .key("card/emoji/card")
        .w(WIDTH)
        .padding(12.0)
        .gap(10.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(head);
    if let Some(server) = &card.server {
        let from = match open.subject {
            Subject::Emoji(_) => EMOJI_FROM,
            Subject::Sticker { .. } => STICKER_FROM,
        };
        let counts = server.counts();
        let mut names = col().grow(1.0).min_w(0.0).child(
            text(server.name.as_str())
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
        if !counts.is_empty() {
            names = names.child(
                text(counts)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            );
        }
        let id = server.id.clone();
        body = body
            .child(el().w_full().h(1.0).fill(look.line))
            .child(text(from).font(type_::SMALL).color(look.muted))
            .child(
                row()
                    .key("card/emoji/server")
                    .role("button")
                    .label(server.name.as_str())
                    .focusable(true)
                    .w_full()
                    .min_h(w.tap(44.0))
                    .px(6.0)
                    .gap(10.0)
                    .items_center()
                    .radius(6.0)
                    .hover(look.hover)
                    .child(server_icon(w, server.icon.as_deref(), &server.name, 32.0))
                    .child(names)
                    .on_press(move |w: &mut Window| {
                        w.areas.menus.emoji_card = None;
                        w.dispatch(Action::Overlay(OverlayAction::Navigate(
                            Navigation::Server(id.clone()),
                        )));
                    }),
            );
    }
    let (x, y) = open.at;
    Some(motion::menu(body).anchored_rect_fit(
        [x - REACH, y - REACH, 2.0 * REACH, 2.0 * REACH],
        Side::Bottom,
        Align::Start,
        GAP,
    ))
}
