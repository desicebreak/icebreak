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

pub fn view(w: &Window, message: &ChatMessage, index: usize, embed: &Embed) -> El {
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
