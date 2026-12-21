//! The linked account's Discord calls, as the voice thread joins them.

use icebreak_discord_api::service::Discord;
use icebreak_protocol::backend::{CallContext, CallProvider, LocalBoxFuture};

use crate::discord;

/// The calls of the account `Discord` connects.
pub struct DiscordCalls(pub Discord);

impl CallProvider for DiscordCalls {
    fn owns(&self, room: &str) -> bool {
        discord::parse_room(room).is_some()
    }

    fn call<'a>(
        &'a self,
        room: &'a str,
        context: CallContext<'a>,
    ) -> LocalBoxFuture<'a, anyhow::Result<()>> {
        Box::pin(async move {
            let (guild, channel) =
                discord::parse_room(room).ok_or_else(|| anyhow::anyhow!("not a Discord call"))?;
            icebreak_discord_voice::discord_voice::call(
                &self.0,
                guild,
                channel,
                context.state,
                context.commands,
                context.snapshots,
                context.remembered,
            )
            .await
        })
    }
}
