//! Members and Invites in a Discord server's settings: searching its
//! members as Discord's client does, a chunk at a time, and listing,
//! revoking and pausing its invites. See "Members" and "Invites" in
//! docs/discord/server-settings.md.

use std::time::Duration;

use icebreak_discord_api::api::MembersSearch;
use icebreak_discord_proto::search::DISCORD_EPOCH;
use icebreak_discord_proto::server_settings::{FoundMember, Invite, parse_members_search};
use serde_json::{Map, Value, json};

use super::{commands::NOT_DISCORD, *};

mod members_page;

use icebreak_protocol::chat::{
    InvitesAction, JoinMethod, ListedMember, MemberSignal, MembersQuery, RoleMember, ServerInvite,
};

/// How many times Members asks again while Discord indexes the server, as
/// Discord's client does.
const INDEXING_RETRIES: usize = 3;

/// Discord's member flags for a name, bio or server tag AutoMod
/// quarantined.
const QUARANTINED: u64 = 128 | 256 | 1024;

/// Unusual DMs count for two days after Discord last saw them.
const UNUSUAL_DMS_MS: u64 = 2 * 86_400_000;

const DAY_MS: u64 = 86_400_000;

/// Searches members or acts on invites, or gives back any other command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let (server, work) = match command {
        Command::Server(ServerCommand::Members { server, query }) => (server, Ok(query)),
        Command::Server(ServerCommand::Invites { server, action }) => (server, Err(action)),
        other => return members_page::command(other, discord, events),
    };
    let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
        let why = discord.err().unwrap_or(NOT_DISCORD).to_owned();
        let _ = events.send(match work {
            Ok(query) => Event::Server(ServerEvent::MembersFound {
                server,
                query,
                result: Err(why),
            }),
            Err(action) => refused(server, action, why),
        });
        return None;
    };
    let (discord, guild, events) = (discord.clone(), guild.to_owned(), events.clone());
    tokio::spawn(async move {
        match work {
            Ok(query) => {
                let result = members(&discord, &guild, &server, &query, &events).await;
                let _ = events.send(Event::Server(ServerEvent::MembersFound {
                    server,
                    query,
                    result,
                }));
            }
            Err(action) => {
                let event = invites(&discord, &guild, server, action).await;
                let _ = events.send(event);
            }
        }
    });
    None
}

/// What an invites action answers when it fails.
fn refused(server: String, action: InvitesAction, why: String) -> Event {
    match action {
        InvitesAction::Reload => Event::Server(ServerEvent::InvitesLoaded {
            server,
            result: Err(why),
        }),
        InvitesAction::Revoke(code) => Event::Server(ServerEvent::InviteRevoked {
            server,
            code,
            result: Err(why),
        }),
        InvitesAction::Pause { .. } => Event::Server(ServerEvent::ServerPaused {
            server,
            result: Err(why),
        }),
    }
}

async fn invites(discord: &Discord, guild: &str, server: String, action: InvitesAction) -> Event {
    match action {
        InvitesAction::Reload => Event::Server(ServerEvent::InvitesLoaded {
            server,
            result: list(discord, guild).await,
        }),
        InvitesAction::Revoke(code) => {
            let result = discord
                .stepping_up(|| discord.revoke_invite(&code))
                .await
                .map_err(|error| {
                    tracing::info!(error = format!("{error:#}"), "Discord kept an invite");
                    format!("Couldn't revoke the invite: {error}")
                });
            Event::Server(ServerEvent::InviteRevoked {
                server,
                code,
                result,
            })
        }
        InvitesAction::Pause {
            invites,
            dms,
            hours,
        } => {
            let result = discord
                .stepping_up(|| discord.pause_server(guild, invites, dms, hours))
                .await
                .map_err(|error| {
                    tracing::info!(error = format!("{error:#}"), "Discord didn't pause");
                    format!("Couldn't save the security actions: {error}")
                });
            Event::Server(ServerEvent::ServerPaused { server, result })
        }
    }
}

/// A server's invites, as Invites lists them.
pub(super) async fn list(discord: &Discord, guild: &str) -> Result<Vec<ServerInvite>, String> {
    discord
        .guild_invites(guild)
        .await
        .map(|invites| invites.into_iter().map(invite).collect())
        .map_err(|error| {
            tracing::warn!(error = format!("{error:#}"), "could not fetch invites");
            format!("Discord didn't send the invites: {error}")
        })
}

fn invite(invite: Invite) -> ServerInvite {
    let voice = invite.voice;
    ServerInvite {
        code: invite.code,
        // Invites name the inviter by username, as Discord's list does.
        inviter: invite.inviter.map(|user| RoleMember {
            id: user.id,
            name: user.username,
            username: None,
            avatar: user.avatar,
        }),
        channel: invite
            .channel
            .map(|(_, name)| if voice { name } else { format!("#{name}") })
            .unwrap_or_default(),
        uses: invite.uses,
        max_uses: invite.max_uses,
        expires: invite.expires,
        roles: invite.roles,
        bypass: invite.bypass,
        created: invite.created,
        temporary: invite.temporary,
    }
}

/// A chunk of members for `query`, asking again while Discord indexes the
/// server.
pub(super) async fn members(
    discord: &Discord,
    guild: &str,
    server: &str,
    query: &MembersQuery,
    events: &UnboundedSender<Event>,
) -> Result<(Vec<ListedMember>, Option<u64>), String> {
    let body = search_body(query, icebreak_text::clock::now_ms());
    for attempt in 0..=INDEXING_RETRIES {
        let found = discord
            .members_search(guild, &body)
            .await
            .map_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "could not search members");
                format!("Discord didn't send the members: {error}")
            })?;
        match found {
            MembersSearch::Found(found) => {
                let (members, total) = parse_members_search(&found);
                let now = icebreak_text::clock::now_ms();
                return Ok((
                    members
                        .into_iter()
                        .map(|member| listed(member, now))
                        .collect(),
                    total,
                ));
            }
            MembersSearch::Indexing(wait) if attempt < INDEXING_RETRIES => {
                let _ = events.send(Event::Server(ServerEvent::MembersIndexing {
                    server: server.to_owned(),
                    query: query.clone(),
                }));
                tokio::time::sleep(Duration::from_secs_f64(wait.clamp(0.0, 60.0))).await;
            }
            MembersSearch::Indexing(_) => break,
        }
    }
    Err("Discord is still indexing the server's members. Try again in a while.".to_owned())
}

/// Discord's `members-search` body for `query` at `now`: names and ids
/// typed, split at commas, and the filters in its `and_query`, but for the
/// signals, any of which matches, in its `or_query`.
pub(super) fn search_body(query: &MembersQuery, now: u64) -> Value {
    let mut and = Map::new();
    let text = query.text.trim();
    // Discord's client ignores a single character.
    if text.chars().count() > 1 {
        let (ids, names): (Vec<&str>, Vec<&str>) = text
            .split(',')
            .map(str::trim)
            .filter(|term| !term.is_empty())
            .partition(|term| {
                (17..=19).contains(&term.len()) && term.bytes().all(|byte| byte.is_ascii_digit())
            });
        if !names.is_empty() {
            and.insert("usernames".into(), json!({ "or_query": names }));
        }
        if !ids.is_empty() {
            and.insert("user_id".into(), json!({ "or_query": ids }));
        }
    }
    let filter = &query.filter;
    let since = |days: u16| now.saturating_sub(u64::from(days) * DAY_MS);
    if let Some(days) = filter.joined_days {
        and.insert(
            "guild_joined_at".into(),
            json!({ "range": { "gte": since(days) } }),
        );
    }
    if let Some(days) = filter.created_days {
        // The first id Discord gives an account made then.
        let first = since(days).saturating_sub(DISCORD_EPOCH) << 22;
        let ids = and.entry("user_id").or_insert_with(|| json!({}));
        ids["range"] = json!({ "gte": first.to_string() });
    }
    if !filter.sources.is_empty() {
        and.insert(
            "join_source_type".into(),
            json!({ "or_query": filter.sources }),
        );
    }
    if !filter.roles.is_empty() {
        and.insert("role_ids".into(), json!({ "or_query": filter.roles }));
    }
    if !filter.invites.is_empty() {
        and.insert(
            "source_invite_code".into(),
            json!({ "or_query": filter.invites }),
        );
    }
    if filter.rejoined {
        and.insert("did_rejoin".into(), json!(true));
    }
    if filter.pending {
        and.insert("is_pending".into(), json!(true));
    }
    let mut or = Map::new();
    if !filter.signals.is_empty() {
        let signals: Map<String, Value> = filter
            .signals
            .iter()
            .map(|signal| match signal {
                MemberSignal::UnusualDms => (
                    "unusual_dm_activity_until".to_owned(),
                    json!({ "range": { "gte": now.saturating_sub(UNUSUAL_DMS_MS) } }),
                ),
                MemberSignal::TimedOut => (
                    "communication_disabled_until".to_owned(),
                    json!({ "range": { "gte": now } }),
                ),
                MemberSignal::Spammer => ("unusual_account_activity".to_owned(), json!(true)),
                MemberSignal::Quarantined => {
                    ("automod_quarantined_username".to_owned(), json!(true))
                }
            })
            .collect();
        or.insert("safety_signals".into(), Value::Object(signals));
    }
    let mut body = json!({"or_query": or, "and_query": and, "limit": query.chunk()});
    if query.sort != 0 {
        body["sort"] = json!(query.sort);
    }
    if let Some((joined, user)) = &query.after {
        body["after"] = json!({"guild_joined_at": joined, "user_id": user});
    }
    body
}

/// A found member as Members lists them, with their name here.
fn listed(member: FoundMember, now: u64) -> ListedMember {
    let user = member.user;
    let name = member
        .nick
        .or(user.global_name)
        .unwrap_or_else(|| user.username.clone());
    let joined_by = match member.join_source {
        1 => JoinMethod::Bot,
        2 => JoinMethod::Integration(member.integration),
        3 => JoinMethod::Discovery,
        4 => JoinMethod::Hub,
        5 => member
            .invite_code
            .map_or(JoinMethod::Unknown, JoinMethod::Invite),
        6 => member
            .invite_code
            .map_or(JoinMethod::Unknown, JoinMethod::Vanity),
        7 => JoinMethod::Manual(member.invite_code),
        8 => JoinMethod::LinkedChannel,
        _ => JoinMethod::Unknown,
    };
    ListedMember {
        person: RoleMember {
            id: user.id,
            username: (name != user.username).then_some(user.username),
            name,
            avatar: user.avatar,
        },
        roles: member.roles,
        joined: member.joined_at,
        timed_out_until: member.timed_out_until,
        unusual_dms: member.unusual_dms_until + UNUSUAL_DMS_MS >= now
            && member.unusual_dms_until != 0,
        spammer: member.spammer,
        bot: member.bot,
        quarantined: member.flags & QUARANTINED != 0,
        joined_by,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_sends_names_and_ids_as_discords_client_does() {
        let query = |text: &str| MembersQuery {
            text: text.into(),
            ..Default::default()
        };
        assert_eq!(
            search_body(&query(""), 0),
            json!({"or_query": {}, "and_query": {}, "limit": 250})
        );
        assert_eq!(
            search_body(&query(" a "), 0),
            search_body(&query(""), 0),
            "one character"
        );
        let body = search_body(
            &MembersQuery {
                text: "mal, 1400000000000000901,".into(),
                sort: 2,
                after: Some((1_700_000_000_000, "5".into())),
                limit: 500,
                ..Default::default()
            },
            0,
        );
        assert_eq!(
            body,
            json!({
                "or_query": {},
                "and_query": {
                    "usernames": {"or_query": ["mal"]},
                    "user_id": {"or_query": ["1400000000000000901"]},
                },
                "limit": 500,
                "sort": 2,
                "after": {"guild_joined_at": 1_700_000_000_000u64, "user_id": "5"},
            })
        );
    }

    #[test]
    fn filters_narrow_a_search_as_discord_documents_them() {
        let now = DISCORD_EPOCH + 40 * DAY_MS;
        let body = search_body(
            &MembersQuery {
                text: "1400000000000000901".into(),
                filter: Box::new(icebreak_protocol::chat::MembersFilter {
                    joined_days: Some(7),
                    created_days: Some(30),
                    sources: vec![5, 6],
                    roles: vec!["77".into()],
                    signals: vec![MemberSignal::TimedOut, MemberSignal::Spammer],
                    invites: vec!["carol1".into()],
                    rejoined: true,
                    pending: true,
                }),
                ..Default::default()
            },
            now,
        );
        assert_eq!(
            body,
            json!({
                "or_query": {"safety_signals": {
                    "communication_disabled_until": {"range": {"gte": now}},
                    "unusual_account_activity": true,
                }},
                "and_query": {
                    "user_id": {
                        "or_query": ["1400000000000000901"],
                        "range": {"gte": ((10 * DAY_MS) << 22).to_string()},
                    },
                    "guild_joined_at": {"range": {"gte": now - 7 * DAY_MS}},
                    "join_source_type": {"or_query": [5, 6]},
                    "role_ids": {"or_query": ["77"]},
                    "source_invite_code": {"or_query": ["carol1"]},
                    "did_rejoin": true,
                    "is_pending": true,
                },
                "limit": 250,
            })
        );
    }
}
