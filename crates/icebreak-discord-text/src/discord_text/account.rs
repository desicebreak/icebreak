//! Commands about the account rather than a channel: finding people,
//! profiles, role members, member search, friends, the status, calls
//! ringing, message requests, a channel's pins and search, recent mentions,
//! group DMs, notification settings and invites.

use super::{
    channels::SEARCH_PAUSE,
    channels::SharedPreviews,
    commands::NOT_DISCORD,
    render::{chat_badges, chat_profile, found_in, hits_in, mentioned, with_previews},
    *,
};
use icebreak_model::chat::{
    InvitePreview, JoinedServer, Muting, NotificationChange, NotifyLevel, SearchSort, Searched,
};
use icebreak_protocol::chat::{
    EventPreview, GiftPreview, MemberChange, OAuthGuild, OAuthPreview, RelationshipChange,
};

mod call_requests;
mod find_people;
mod group_dms;
mod join_servers;
mod own_status;
mod person;
mod previews;
pub(super) mod saved;
mod server_calls;
mod thread_search;
mod voice_invites;

use call_requests::call_requests;
use find_people::find_people;
use group_dms::group_dms;
use join_servers::join_servers;
use own_status::own_status;
use person::change_person;
use previews::{
    activity_feed, event_preview, gift_preview, invite_preview, oauth_preview, post_starters,
    to_chat_verification, to_discord_verification_field,
};
pub(super) use previews::{emojis, places_used};
use server_calls::{
    from_dialog, leave, manage_channel, mute, notification_change, set_server_privacy,
    voice_regions,
};
use thread_search::thread_search;
use voice_invites::voice_invites;

/// Carries out a command about the account, or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    searches: &Arc<std::sync::atomic::AtomicU64>,
    previews: &SharedPreviews,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let command = find_people(command, discord, searches, events)?;
    let command = own_status(command, discord, events)?;
    let command = call_requests(command, discord, previews, events)?;
    let command = saved::command(command, discord, events)?;
    let command = thread_search(command, discord, previews, events)?;
    let command = group_dms(command, discord, events)?;
    let command = voice_invites(command, discord, events)?;
    let command = join_servers(command, discord, events)?;
    if let Command::Room(RoomCommand::OpenThread { room, beside }) = command {
        let place =
            discord::parse_room(&room).map(|(guild, thread)| (guild.to_owned(), thread.to_owned()));
        match (discord, place) {
            (Ok(discord), Some((guild, thread))) => {
                let (discord, events) = (discord.clone(), events.clone());
                // Now, before the list of threads it was in may close.
                let listed = discord.listed_thread(&thread);
                tokio::spawn(async move {
                    let result = discord
                        .open_thread(&guild, &thread, listed, beside)
                        .await
                        .map_err(|error| {
                            tracing::warn!(error = format!("{error:#}"), "could not open a thread");
                            format!("Couldn't open the thread: {error}")
                        });
                    let _ = events.send(Event::Room(RoomEvent::ThreadOpened { room, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::ThreadOpened {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let command @ (Command::Server(ServerCommand::LeaveServer { .. })
    | Command::People(PeopleCommand::LeaveGroup { .. })) = command
    {
        leave(command, discord, events);
        return None;
    }
    if let Command::Server(ServerCommand::SetServerPrivacy { server, privacy }) = command {
        set_server_privacy(server, privacy, discord, events);
        return None;
    }
    if let command @ (Command::Server(ServerCommand::CreateChannel { .. })
    | Command::Server(ServerCommand::ChannelSettings { .. })
    | Command::Room(RoomCommand::EditThread { .. })
    | Command::Server(ServerCommand::EditChannel { .. })
    | Command::Server(ServerCommand::DeleteChannel { .. })) = command
    {
        manage_channel(command, discord, events);
        return None;
    }
    if let command @ (Command::People(PeopleCommand::Relationship { .. })
    | Command::People(PeopleCommand::Note { .. })
    | Command::People(PeopleCommand::SetNote { .. })
    | Command::People(PeopleCommand::SetNickname { .. })
    | Command::People(PeopleCommand::CloseDm { .. })
    | Command::Room(RoomCommand::Mute { .. })
    | Command::Room(RoomCommand::ThreadNotifications { .. })
    | Command::Room(RoomCommand::Notifications { .. })
    | Command::Server(ServerCommand::FolderNotifications { .. })
    | Command::Room(RoomCommand::PinChannel { .. })
    | Command::Server(ServerCommand::MoveChannels { .. })
    | Command::Room(RoomCommand::FollowChannel { .. })
    | Command::Server(ServerCommand::ShowAllChannels { .. })
    | Command::Room(RoomCommand::JoinThread { .. })
    | Command::People(PeopleCommand::Member { .. })) = command
    {
        change_person(command, discord, events);
        return None;
    }
    Some(command)
}
