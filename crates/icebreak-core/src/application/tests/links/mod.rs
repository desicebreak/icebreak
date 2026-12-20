//! Links Icebreak opens itself: invites, events, gifts and authorizations.

use super::*;

#[cfg(feature = "discord")]
fn invite_to(code: &str, guild: &str, channel: &str) -> chat::InvitePreview {
    chat::InvitePreview {
        code: code.into(),
        server: format!("discord:{guild}"),
        name: "Builders".into(),
        icon: None,
        room: format!("discord:{guild}:{channel}"),
        channel: "general".into(),
        channel_type: 0,
        voice: false,
        members: Some(42),
        online: Some(7),
    }
}

#[cfg(feature = "discord")]
mod event_gift_links;
#[cfg(feature = "discord")]
mod invite_links;
