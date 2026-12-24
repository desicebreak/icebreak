//! An article or bot card. Attachments reference their embed by index.

use icebreak_model::chat::{ChatMessage, Embed, Placement};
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

fn view_inner(
    w: &Window,
    message: &ChatMessage,
    index: usize,
    embed: &Embed,
    precomputed: Option<(&[usize], Option<usize>)>,
) -> El {
    let look = &w.look;
    let key = format!("embed/{}/{index}", message.item);
    let mut card = col().grow(1.0).shrink().min_w(0.0).padding(12.0).gap(6.0);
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
                .color(rgb(0x70b5ff))
                .on_press(move |w: &mut Window| markdown::follow(w, &url));
        }
        card = card.child(title);
    }
    if !embed.description.is_empty() {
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
    match precomputed {
        Some((files, thumb_index)) => {
            for &i in files {
                if let Some(file) = message.attachments.get(i) {
                    card = card.child(attachment::view(w, &message.item, i, file));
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
                        card = card.child(attachment::view(w, &message.item, i, file));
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
    if !embed.footer.is_empty() {
        card = card.child(
            text(&embed.footer)
                .font(type_::SMALL)
                .color(look.muted)
                .wrap(),
        );
    }
    let mut frame = row()
        .key(&key)
        .w(480.0)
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
    if message.can_suppress_embeds {
        frame = frame.child(col().padding(2.0).child(
            icebreak_rune_kit::chrome::dialogs::suppress_button(w, &message.item),
        ));
    }
    frame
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
