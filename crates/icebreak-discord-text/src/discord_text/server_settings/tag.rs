//! Server Tag, and Boost Perks' custom invite link.

use super::bodies::guild_body;
use icebreak_discord_proto::server_settings::{TagProfile as DiscordTag, badge_packs};
use icebreak_protocol::chat::{TagChange, TagProfile};
use serde_json::json;

use super::*;

/// The tag and the server's settings, whose features say whether it may
/// have one: the profile lists only some of them.
pub(super) async fn page(discord: &Discord, guild: &str) -> anyhow::Result<ServerSettingsPage> {
    let (tag, settings) = tokio::join!(discord.guild_tag(guild), discord.guild_settings(guild));
    Ok(shown(tag?, settings?))
}

fn shown(tag: DiscordTag, settings: DiscordSettings) -> ServerSettingsPage {
    ServerSettingsPage::Tag {
        tag: TagProfile {
            tag: tag.tag,
            badge: tag.badge,
            primary: tag.primary,
            secondary: tag.secondary,
            picture: tag.picture,
            private: tag.private,
            packs: badge_packs(),
        },
        settings: guild_settings(settings),
    }
}

/// What `PATCH /guilds/{id}/profile` takes: the badge whole, and the tag
/// only when it changes.
pub(super) fn body(change: &TagChange) -> Value {
    let mut body = json!({
        "badge": change.badge,
        "badge_color_primary": format!("#{:06x}", change.primary),
        "badge_color_secondary": format!("#{:06x}", change.secondary),
    });
    if let Some(tag) = &change.tag {
        body["tag"] = json!(tag);
    }
    body
}

pub(super) async fn save(
    discord: &Discord,
    guild: &str,
    change: &TagChange,
) -> anyhow::Result<ServerSettingsPage> {
    let body = body(change);
    let tag = discord
        .stepping_up(|| discord.save_guild_tag(guild, &body))
        .await?;
    Ok(shown(tag, discord.guild_settings(guild).await?))
}

/// The custom link first: what Discord refuses most often then leaves the
/// rest of the draft unsent.
pub(super) async fn save_vanity(
    discord: &Discord,
    guild: &str,
    code: Option<&str>,
    rest: Option<&ServerSettingsChange>,
) -> anyhow::Result<ServerSettingsPage> {
    discord
        .stepping_up(|| discord.save_vanity(guild, code))
        .await?;
    let settings = match rest {
        Some(rest) => {
            let body = guild_body(rest);
            discord
                .stepping_up(|| discord.save_guild_settings(guild, &body))
                .await?
        }
        None => discord.guild_settings(guild).await?,
    };
    Ok(ServerSettingsPage::Guild(guild_settings(settings)))
}
