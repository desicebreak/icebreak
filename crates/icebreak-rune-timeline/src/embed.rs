//! An article or bot card. Attachments reference their embed by index.

use icebreak_model::chat::{Attachment, ChatMessage, Embed, Placement};
use icebreak_text::{
    i18n::{self, tr},
    links,
};
use rune::{El, col, el, row, text};

use super::attachment;
use icebreak_rune_kit::markdown;
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub(crate) fn group_attachments(
    attachments: &[icebreak_model::chat::Attachment],
    embeds: usize,
) -> Vec<(Vec<usize>, Option<usize>)> {
    let mut grouped = vec![(Vec::new(), None); embeds];
    for (i, file) in attachments.iter().enumerate() {
        match file.placement {
            Placement::Embed(at) => {
                if let Some((files, _)) = grouped.get_mut(at) {
                    files.push(i);
                }
            }
            Placement::Thumbnail(at) => {
                if let Some((_, thumbnail)) = grouped.get_mut(at) {
                    *thumbnail = Some(i);
                }
            }
            _ => {}
        }
    }
    grouped
}

pub fn view(w: &Window, message: &ChatMessage, index: usize, embed: &Embed) -> El {
    view_inner(w, message, index, embed, None)
}

pub(crate) fn view_grouped(
    w: &Window,
    message: &ChatMessage,
    index: usize,
    embed: &Embed,
    files: &[usize],
    thumbnail: Option<usize>,
) -> El {
    view_inner(w, message, index, embed, Some((files, thumbnail)))
}

/// A card's width, and that of one with a large picture, which ends where the
/// picture does: its edge, its margins and the most a picture takes.
const WIDTH: f32 = 480.0;
const PICTURE_WIDTH: f32 = 4.0 + 2.0 * PADDING + 400.0;
const PADDING: f32 = 12.0;

fn view_inner(
    w: &Window,
    message: &ChatMessage,
    index: usize,
    embed: &Embed,
    precomputed: Option<(&[usize], Option<usize>)>,
) -> El {
    let look = &w.look;
    let key = format!("embed/{}/{index}", message.item);
    let mut card = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .padding(PADDING)
        .gap(6.0);
    if !embed.provider.is_empty() {
        card = card.child(
            text(&embed.provider)
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    if !embed.author.is_empty() {
        card = card.child(
            text(&embed.author)
                .font(type_::NAME)
                .color(look.text)
                .wrap(),
        );
    }
    if !embed.title.is_empty() {
        let mut title = text(&embed.title)
            .font(type_::TITLE)
            .color(look.text)
            .wrap()
            .w_full();
        if links::openable(&embed.url) {
            // A title that reads as another site's address says so, here and
            // in the question before leaving.
            let url = icebreak_rune_kit::link_tip::titled(&embed.title, &embed.url);
            title = title
                .key(format!("{key}/title"))
                .role("link")
                .focusable(true)
                .help(icebreak_rune_kit::link_tip::element_tip(&url))
                .color(look.link())
                .on_press(move |w: &mut Window| markdown::follow(w, &url));
        }
        card = card.child(title);
    }
    // A video's own words stay behind its title, as in Discord's client.
    if !embed.description.is_empty() && !embed.video {
        card = card.child(markdown::field(
            w,
            format!("{key}/description"),
            &embed.description,
        ));
    }
    let mut fields = embed.fields.iter().enumerate().peekable();
    while let Some((i, field)) = fields.next() {
        let cell = |i: usize, field: &icebreak_model::chat::EmbedField| {
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(markdown::field(w, format!("{key}/{i}/name"), &field.name))
                .child(markdown::field(w, format!("{key}/{i}/value"), &field.value))
        };
        let mut line = row().w_full().gap(8.0).child(cell(i, field));
        if field.inline {
            for _ in 1..3 {
                let Some((i, field)) = fields.next_if(|(_, f)| f.inline) else {
                    break;
                };
                line = line.child(cell(i, field));
            }
        }
        card = card.child(line);
    }
    let mut thumbnail = None;
    let above = card.children.len();
    match precomputed {
        Some((files, thumb_index)) => {
            for &i in files {
                if let Some(file) = message.attachments.get(i) {
                    card = card.child(large(w, message, embed, i, file));
                }
            }
            if let Some(i) = thumb_index
                && let Some(file) = message.attachments.get(i)
            {
                thumbnail = Some(col().w(92.0).padding(6.0).child(attachment::view(
                    w,
                    &message.item,
                    i,
                    file,
                )));
            }
        }
        None => {
            for (i, file) in message.attachments.iter().enumerate() {
                match file.placement {
                    Placement::Embed(at) if at == index => {
                        card = card.child(large(w, message, embed, i, file));
                    }
                    Placement::Thumbnail(at) if at == index => {
                        thumbnail = Some(col().w(92.0).padding(6.0).child(attachment::view(
                            w,
                            &message.item,
                            i,
                            file,
                        )));
                    }
                    _ => {}
                }
            }
        }
    }
    let pictured = card.children.len() > above;
    if !embed.footer.is_empty() {
        card = card.child(
            text(&embed.footer)
                .font(type_::SMALL)
                .color(look.muted)
                .wrap(),
        );
    }
    let closes = message.can_suppress_embeds;
    if closes && above > 0 {
        // The card's first line leaves room for the button in its corner.
        let first = std::mem::replace(&mut card.children[0], el());
        card.children[0] = row().w_full().pr(16.0).child(first.grow(1.0).min_w(0.0));
    }
    let mut frame = row()
        .key(&key)
        .w(if pictured { PICTURE_WIDTH } else { WIDTH })
        .max_w_full()
        .radius(6.0)
        .fill(look.raised)
        .child(
            el().w(4.0)
                .self_stretch()
                .fill(embed.color.map_or(look.faint, rgb)),
        )
        .child(card);
    if let Some(thumbnail) = thumbnail {
        frame = frame.child(thumbnail);
    }
    if closes {
        let button = icebreak_rune_kit::chrome::dialogs::suppress_button(w, &message.item);
        frame = frame.child(button.pin(None, Some(4.0), Some(4.0), None));
    }
    frame
}

/// A card's large picture. A video's poster has a play button over it, and
/// both open the video where it plays.
fn large(w: &Window, message: &ChatMessage, embed: &Embed, index: usize, file: &Attachment) -> El {
    let shown = attachment::view(w, &message.item, index, file);
    if !embed.video || file.video || !links::openable(&embed.url) {
        return shown;
    }
    let url = embed.url.clone();
    let play = icebreak_rune_kit::widgets::play_mark();
    // Over the picture, whose own press would open it in the viewer.
    let over = row()
        .key(format!("embed/{}/{index}/play", message.item))
        .role("button")
        .label(tr("Play"))
        .focusable(true)
        .w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .center()
        .on_press(move |w: &mut Window| markdown::follow(w, &url))
        .child(play);
    if w.compact() {
        // The picture is as wide as its column there.
        return el().w_full().child(shown).child(over);
    }
    row().child(el().child(shown).child(over))
}

/// What a message whose only content is a card says while link previews are
/// off.
pub fn hidden_card(message: &ChatMessage) -> Option<String> {
    let embed = message.embeds.first()?;
    let pictures = message.attachments.iter().any(|attachment| {
        matches!(
            attachment.placement,
            Placement::Message | Placement::Sticker
        )
    });
    if !message.body.trim().is_empty() || pictures {
        return None;
    }
    Some(if embed.title.is_empty() {
        tr("A card, hidden while link previews are off.").to_owned()
    } else {
        i18n::fill(
            tr("A card, \"{}\", hidden while link previews are off."),
            &[&embed.title],
        )
    })
}
