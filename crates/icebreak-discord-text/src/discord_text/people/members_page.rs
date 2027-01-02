//! What Members in a Discord server's settings does to several members at
//! once: pruning, banning, giving a role, and whether the channel list
//! shows Members. See "Members" in docs/discord/server-settings.md.

use super::*;
use icebreak_protocol::chat::{MembersAction, MembersOutcome};

/// Carries out a [`ServerCommand::MembersAction`], or gives back any other
/// command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Server(ServerCommand::MembersAction { server, action }) = command else {
        return Some(command);
    };
    let events = events.clone();
    let done = move |server, action, result| {
        let _ = events.send(Event::Server(ServerEvent::MembersDone {
            server,
            action,
            result,
        }));
    };
    let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
        done(
            server,
            action,
            Err(discord.err().unwrap_or(NOT_DISCORD).to_owned()),
        );
        return None;
    };
    let (discord, guild) = (discord.clone(), guild.to_owned());
    tokio::spawn(async move {
        let result = act(&discord, &guild, &action).await.map_err(|error| {
            tracing::info!(
                error = format!("{error:#}"),
                "Discord refused it on Members"
            );
            format!("That didn't work: {error}")
        });
        done(server, action, result);
    });
    None
}

async fn act(
    discord: &Discord,
    guild: &str,
    action: &MembersAction,
) -> anyhow::Result<MembersOutcome> {
    Ok(match action {
        MembersAction::PruneCount(query) => MembersOutcome::Pruned(Some(
            discord.prune_count(guild, query.days, &query.roles).await?,
        )),
        MembersAction::Prune(query) => MembersOutcome::Pruned(
            discord
                .stepping_up(|| discord.prune(guild, query.days, &query.roles))
                .await?,
        ),
        MembersAction::Ban {
            users,
            delete_seconds,
            reason,
        } => {
            discord
                .stepping_up(|| discord.bulk_ban(guild, users, *delete_seconds, reason))
                .await?;
            MembersOutcome::Done
        }
        MembersAction::GiveRole { role, users } => {
            discord
                .stepping_up(|| discord.give_role(guild, role, users))
                .await?;
            MembersOutcome::Done
        }
        MembersAction::ShowInChannels(on) => {
            let settings = discord
                .stepping_up(|| discord.show_members_in_channels(guild, *on))
                .await?;
            MembersOutcome::Settings(Box::new(super::super::server_settings::guild_settings(
                settings,
            )))
        }
    })
}
