//! What Discord's links name: its web links, the `discord:` app links and
//! the same paths under `icebreak:`, as the places they lead to; see
//! `icebreak_discord_proto::link`.

use icebreak_discord_proto::link::{self, Route};
use icebreak_protocol::backend::{LinkTarget, Linked};

use crate::discord::{room_id, server_id};

/// The schemes the desktop hands over: `icebreak:` is Icebreak's own and
/// belongs to no network.
pub(super) const SCHEMES: &[&str] = &["discord"];

/// The place a link names, when Icebreak can open it itself.
pub(super) fn open(link: &str) -> Option<Linked> {
    let (route, written) = link::parse_written(link)?;
    Some(Linked {
        target: target(route)?,
        written,
    })
}

fn target(route: Route) -> Option<LinkTarget> {
    Some(match route {
        Route::Invite { code } => LinkTarget::Invite(code),
        Route::Authorize { query } => LinkTarget::OAuth(query),
        Route::Gift { code } => LinkTarget::Gift(code),
        Route::Event { guild, event } => LinkTarget::Event {
            server: server_id(&guild),
            event,
        },
        Route::DirectMessages => LinkTarget::DirectMessages,
        Route::Server { guild } => LinkTarget::Server(server_id(&guild)),
        Route::Channel { guild, channel } => LinkTarget::Room {
            id: room_id(&guild, &channel),
            item: None,
        },
        Route::Message {
            guild,
            channel,
            message,
        } => LinkTarget::Room {
            id: room_id(&guild, &channel),
            item: Some(format!("d:{message}")),
        },
        Route::User { user } => LinkTarget::Profile(user),
        // A plugin's sign-in coming back is the plugins', not a network's.
        Route::PluginSignIn { .. } => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_the_place_in_icebreaks_ids() {
        let named = |text: &str| open(text).map(|linked| linked.target);
        assert_eq!(
            named("https://discord.com/channels/1/2/3"),
            Some(LinkTarget::Room {
                id: room_id("1", "2"),
                item: Some("d:3".into()),
            })
        );
        assert_eq!(
            named("https://discord.gg/abc"),
            Some(LinkTarget::Invite("abc".into()))
        );
        assert_eq!(
            named("https://discord.com/channels/@me"),
            Some(LinkTarget::DirectMessages)
        );
        assert_eq!(named("https://example.com/"), None);
        assert_eq!(
            named("icebreak://plugin-oauth/com.example.r?provider=p&state=s&token=t"),
            None
        );
    }
}
