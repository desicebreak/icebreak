//! Server Profile as it opens, then the games its server's members play,
//! and finding others by name. See "Server Profile" in
//! docs/discord/server-settings.md.

use icebreak_discord_proto::server_settings::{
    ServerGame as DiscordGame, ServerProfile as DiscordProfile,
};
use icebreak_protocol::chat::{
    ServerGame, ServerProfile, ServerSettingsPage, ServerTrait, SettingsSection,
};

use super::{super::commands::NOT_DISCORD, *};

/// Carries out a [`ServerCommand::FindServerGames`], or gives back any other
/// command.
pub(in super::super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Server(ServerCommand::FindServerGames { server, query }) = command else {
        return Some(command);
    };
    let events = events.clone();
    let discord = match discord {
        Ok(discord) if discord::parse_server(&server).is_some() => discord.clone(),
        other => {
            let why = other.err().unwrap_or(NOT_DISCORD).to_owned();
            let _ = events.send(Event::Server(ServerEvent::ServerGamesFound {
                server,
                query,
                result: Err(why),
                whole: true,
            }));
            return None;
        }
    };
    tokio::spawn(async move {
        let send = |result, whole| {
            let _ = events.send(Event::Server(ServerEvent::ServerGamesFound {
                server: server.clone(),
                query: query.clone(),
                result,
                whole,
            }));
        };
        let searched = discord
            .search_games(&query, |found, whole| {
                send(Ok(found.into_iter().map(game).collect()), whole);
            })
            .await;
        if let Err(error) = searched {
            tracing::warn!(error = format!("{error:#}"), "could not search games");
            send(Err(format!("Couldn't search for games: {error}")), true);
        }
    });
    None
}

/// Fetches a server's profile and its members' games side by side: the page
/// opens with the profile, and the games follow when they're named.
pub(super) async fn open_profile(
    discord: &Discord,
    guild: &str,
    server: String,
    events: &UnboundedSender<Event>,
) {
    let profile = async {
        let result = discord
            .guild_profile(guild)
            .await
            .map(server_profile)
            .map_err(|error| {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not fetch server settings"
                );
                format!("Discord didn't send the server's settings: {error}")
            });
        let games = result.as_ref().ok().map(|profile| profile.games.clone());
        let _ = events.send(Event::Server(ServerEvent::ServerSettingsLoaded {
            server: server.clone(),
            section: SettingsSection::Profile,
            result: result.map(ServerSettingsPage::Profile),
        }));
        games
    };
    let (chosen, top) = tokio::join!(profile, discord.top_games(guild));
    let Some(mut ids) = chosen else {
        return;
    };
    let top = top.map_err(|error| {
        tracing::info!(error = format!("{error:#}"), "no top games");
        format!("Discord didn't say what your members play: {error}")
    });
    for id in top.iter().flatten() {
        if !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    let games = match discord.games(&ids).await {
        Ok(games) => games.into_iter().map(game).collect(),
        Err(error) => {
            tracing::warn!(error = format!("{error:#}"), "could not name games");
            vec![]
        }
    };
    let _ = events.send(Event::Server(ServerEvent::ServerGames {
        server,
        top,
        games,
    }));
}

fn game(game: DiscordGame) -> ServerGame {
    ServerGame {
        id: game.id,
        name: game.name,
        cover: game.cover,
    }
}

pub(super) fn server_profile(profile: DiscordProfile) -> ServerProfile {
    ServerProfile {
        name: profile.name,
        description: profile.description,
        icon: profile.icon,
        banner: profile.banner,
        traits: profile
            .traits
            .into_iter()
            .map(|(emoji, label)| ServerTrait { emoji, label })
            .collect(),
        games: profile.games,
        visibility: profile.visibility,
        members: profile.members,
        online: profile.online,
    }
}
