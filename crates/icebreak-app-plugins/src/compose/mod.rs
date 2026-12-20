//! The send path's interception: the composer's draft, an edit's text, a typing
//! indicator and an upload, before any of them becomes a message.
//!
//! A chain that answers at once leaves no trace; one that holds clears the
//! composer and lets the answer finish the send, so nobody waits on a plugin.
//! Nothing here runs while no plugin intercepts, which is the first check each
//! function makes.

use super::*;
use icebreak_app_state::state::plugins::compose::{PendingKind, PendingSend};

mod actions;
mod uploads;

pub use actions::PluginsComposeActions;
pub use uploads::PluginsComposeUploads;
trait PluginsComposeHelpers {
    /// What the room a draft goes to allows: link previews (Embed Links) and
    /// files (Attach Files), as Discord's client asks of a channel; a DM
    /// allows both.
    fn plugins_room_facts(&self, draft: &mut Draft);
    /// Sends what the chain made of a picked sticker: the sticker, if the
    /// answer kept it, and the text it answered with, the link in its place,
    /// as a message of its own; the composer's text and files stay.
    fn plugins_sticker_answer(
        &mut self,
        room: String,
        draft: Draft,
        compose: Option<Compose>,
    ) -> Vec<AppEffect>;
}

impl PluginsComposeHelpers for Application {
    fn plugins_room_facts(&self, draft: &mut Draft) {
        let room = Some(draft.room.as_str());
        draft.embed_links =
            Some(self.may_use_external_in(room, icebreak_app_state::chat::Permission::EmbedLinks));
        draft.attach_files =
            Some(self.may_use_external_in(room, icebreak_app_state::chat::Permission::AttachFiles));
    }

    fn plugins_sticker_answer(
        &mut self,
        room: String,
        draft: Draft,
        mut compose: Option<Compose>,
    ) -> Vec<AppEffect> {
        if let (Some(answered), Some(Compose::Reply { ping, .. })) =
            (draft.reply_ping, &mut compose)
        {
            *ping = answered;
        }
        let (reply, quiet_reply) = match &compose {
            Some(Compose::Reply { item, ping, .. }) => (Some(item.clone()), !ping),
            _ => (None, false),
        };
        let mut effects = Vec::new();
        if !draft.body.trim().is_empty() {
            effects = self.send_composed(room.clone(), draft.body, compose, Vec::new());
            if self.state.sending.is_some() {
                self.sent_draft = Some(icebreak_app_state::SentDraft::Separate);
            }
        }
        if let Some(id) = draft.stickers.and_then(|mut ids| ids.pop()) {
            effects.push(AppEffect::Backend(Command::Discord(
                icebreak_app_state::chat::DiscordCommand::SendSticker {
                    room,
                    id,
                    reply,
                    quiet_reply,
                },
            )));
        }
        effects
    }
}
