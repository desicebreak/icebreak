//! A small note under the composer when the message about to go to Discord
//! uses what only Icebreak draws, such as a table: Discord's own app shows it
//! as typed.

use icebreak_model::chat::ChatRoom;
use icebreak_text::{discord_markdown, i18n::tr};
use rune::{El, text};

use icebreak_rune_kit::{look::type_, window::Window};

pub(super) fn hint(w: &Window, room: &ChatRoom) -> Option<El> {
    if room.network.info().markup != icebreak_model::network::Markup::ChatMarkdown
        || !icebreak_rune_kit::markdown::extras(w)
        || !discord_markdown::uses_extras(&w.composer.text)
    {
        return None;
    }
    Some(
        text(tr("Shows as plain text in Discord's app"))
            .key("composer/extras-hint")
            .font(type_::SMALL)
            .color(w.look.muted)
            .px(16.0)
            .pb(2.0),
    )
}
