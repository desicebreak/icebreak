//! The open room's background work: typing, the people directory, DMs,
//! read receipts, members and the room list's index.
use super::*;

/// Whether a call room is offered as one. Not on phones, where the call's
/// audio doesn't run yet: the room is listed and read as any other.
const CALLS: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// Says who else is typing in the open room until it closes.
pub(super) fn watch_typing(active: &mut OpenRoom, room: &Room, events: &UnboundedSender<Event>) {
    let (room, events) = (room.clone(), events.clone());
    active.tasks.spawn(async move {
        let (_guard, mut typing) = room.subscribe_to_typing_notifications();
        let id = room.room_id().to_string();
        loop {
            let users = match typing.recv().await {
                Ok(users) => users,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            };
            let mut names = Vec::new();
            for user in users {
                let name = match room.get_member_no_sync(&user).await {
                    Ok(Some(member)) => member.name().to_owned(),
                    _ => user.localpart().to_owned(),
                };
                names.push(name);
            }
            names.sort();
            let _ = events.send(Event::Room(RoomEvent::Typing {
                room: id.clone(),
                names,
            }));
        }
    });
}

/// Looks for people to start a DM with in the homeserver's user directory; a full
/// Matrix id is offered even when the directory doesn't list it.
pub(super) fn find_people(client: &Client, query: String, events: &UnboundedSender<Event>) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        let _ = events.send(Event::People(PeopleEvent::People {
            query,
            discord: false,
            people: vec![],
        }));
        return;
    }
    let (client, events) = (client.clone(), events.clone());
    tokio::spawn(async move {
        let me = client.user_id().map(ToOwned::to_owned);
        let mut people: Vec<Contact> = match client.search_users(&query, 10).await {
            Ok(found) => found
                .results
                .into_iter()
                .filter(|user| Some(&user.user_id) != me.as_ref())
                .map(|user| Contact {
                    name: user
                        .display_name
                        .unwrap_or_else(|| user.user_id.localpart().to_owned()),
                    detail: user.user_id.to_string(),
                    id: user.user_id.to_string(),
                    avatar: None,
                    discord: false,
                })
                .collect(),
            Err(error) => {
                tracing::debug!(%error, "could not search the Matrix user directory");
                vec![]
            }
        };
        if let Ok(user) = UserId::parse(&query)
            && Some(&user) != me.as_ref()
            && !people.iter().any(|person| person.id == user.as_str())
        {
            people.insert(
                0,
                Contact {
                    name: user.localpart().to_owned(),
                    detail: user.to_string(),
                    id: user.to_string(),
                    avatar: None,
                    discord: false,
                },
            );
        }
        let _ = events.send(Event::People(PeopleEvent::People {
            query,
            discord: false,
            people,
        }));
    });
}

/// Opens the DM with someone, starting an encrypted one if there's none yet.
pub(super) fn start_dm(client: &Client, id: String, events: &UnboundedSender<Event>) {
    let (client, events) = (client.clone(), events.clone());
    tokio::spawn(async move {
        let result = match UserId::parse(&id) {
            Ok(user) => match client.get_dm_room(&user) {
                Some(room) => Ok(room.room_id().to_string()),
                None => client
                    .create_dm(&user)
                    .await
                    .map(|room| room.room_id().to_string())
                    .map_err(|error| {
                        tracing::warn!(%error, "could not start a Matrix DM");
                        "Could not start the DM. Check the Matrix id and your connection.".into()
                    }),
            },
            Err(_) => Err("That isn't a Matrix id, such as @name:example.org.".into()),
        };
        let _ = events.send(Event::People(PeopleEvent::DmStarted(result)));
    });
}

/// Marks a room read with a receipt on its newest event, which the
/// homeserver names, as the room may not be open. The receipt also clears
/// the room's unread flag.
pub(super) fn mark_read(client: &Client, room: &str) {
    let Some(room) = OwnedRoomId::try_from(room)
        .ok()
        .and_then(|id| client.get_room(&id))
    else {
        return;
    };
    tokio::spawn(async move {
        let mut options = MessagesOptions::backward();
        options.limit = UInt::from(1u32);
        let newest = match room.messages(options).await {
            Ok(messages) => messages
                .chunk
                .iter()
                .find_map(|event| event.event_id().map(ToOwned::to_owned)),
            Err(error) => {
                tracing::debug!(%error, "could not find a room's newest event to mark it read");
                None
            }
        };
        if let Some(event) = newest
            && let Err(error) = room
                .send_single_receipt(ReceiptType::Read, ReceiptThread::Unthreaded, event)
                .await
        {
            tracing::debug!(%error, "could not mark a room read");
        }
    });
}

/// Tells the room this account is typing, or stopped; matrix-sdk sends it only
/// when the room needs to hear it again.
pub(super) fn typing_notice(client: &Client, room: &str, typing: bool) {
    let Some(room) = OwnedRoomId::try_from(room)
        .ok()
        .and_then(|id| client.get_room(&id))
    else {
        return;
    };
    tokio::spawn(async move {
        if let Err(error) = room.typing_notice(typing).await {
            tracing::debug!(%error, "could not send a typing notice");
        }
    });
}

/// Read the open room's joined members in the background. The first read fetches
/// the full list from the homeserver, because sync loads members lazily.
pub(super) fn load_members(open: &mut OpenRoom, events: &UnboundedSender<Event>) {
    if let Some(previous) = open.members.take() {
        previous.abort();
    }
    let room = open.timeline.room().clone();
    let events = events.clone();
    open.members = Some(open.tasks.spawn(async move {
        let members = room
            .members(RoomMemberships::JOIN)
            .await
            .map(|members| {
                let mut members: Vec<_> = members
                    .iter()
                    .map(|member| ChatMember {
                        bot: false,
                        id: member.user_id().to_string(),
                        name: member
                            .display_name()
                            .map_or_else(|| member.user_id().to_string(), ToOwned::to_owned),
                        username: None,
                        role: match member.power_level() {
                            UserPowerLevel::Int(level) => match i64::from(level) {
                                100.. => Role::Admin,
                                50.. => Role::Moderator,
                                _ => Role::Member,
                            },
                            // A room creator's level is infinite.
                            _ => Role::Admin,
                        },
                        avatar: None,
                        group: None,
                        group_icon: None,
                        role_icon: None,
                        presence: None,
                        color: None,
                        activity: None,
                        activities: Default::default(),
                        roles: Default::default(),
                        timed_out_until: None,
                        tag: None,
                        decoration: None,
                        nameplate: None,
                        style: None,
                        boosting_since: None,
                        color_end: None,
                    })
                    .collect();
                sort_members(&mut members);
                members
            })
            .map_err(|_| "Could not load the member list. Open the channel again to retry.");
        let _ = events.send(Event::People(PeopleEvent::Members {
            room: room.room_id().to_string(),
            members,
        }));
    }));
}

pub(super) async fn room_index(client: &Client, powers: &mut Powers) -> RoomIndex {
    let mut result = Vec::new();
    let mut servers = Vec::new();
    let mut children = HashMap::new();
    for space in client
        .joined_rooms()
        .into_iter()
        .filter(|room| room.is_space())
    {
        let links = space
            .get_state_events_static::<SpaceChildEventContent>()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|raw| {
                let event = raw.deserialize().ok()?;
                if event.as_sync()?.as_original()?.content.via.is_empty() {
                    return None;
                }
                Some(event.state_key().to_string())
            })
            .collect::<Vec<_>>();
        children.insert(space.room_id().to_string(), links);
        servers.push(ChatServer {
            id: space.room_id().to_string(),
            name: space
                .cached_display_name()
                .map(|name| name.to_string())
                .unwrap_or_else(|| space.room_id().to_string()),
            channels: Vec::new(),
            discord: false,
            muted: false,
            unavailable: false,
            icon: None,
            folder: None,
            hide_muted: false,
            community: false,
            pinned: Vec::new(),
            ..Default::default()
        });
    }
    for room in client
        .joined_rooms()
        .into_iter()
        .filter(|room| !room.is_space())
    {
        let direct = room.is_direct().await.unwrap_or(false);
        // A DM's other person, when it's with exactly one Matrix user.
        let targets = room.direct_targets();
        let person = match (direct, targets.len()) {
            (true, 1) => targets
                .iter()
                .map(ToString::to_string)
                .find(|target| target.starts_with('@')),
            _ => None,
        };
        result.push(ChatRoom {
            id: room.room_id().to_string(),
            network: Network::Matrix,
            capabilities: Network::Matrix.capabilities(),
            name: room
                .cached_display_name()
                .map(|name| name.to_string())
                .unwrap_or_else(|| room.room_id().to_string()),
            direct,
            voice: CALLS && room.is_call(),
            encrypted: room.encryption_state().is_encrypted(),
            members: room.joined_members_count(),
            // Counted on this device from read receipts. For a room that isn't open,
            // sync often delivers only the newest event, so this shows that something
            // is unread rather than how much; encrypted mentions are found the same way.
            unread: room.num_unread_messages(),
            mentions: room.num_unread_mentions(),
            muted: false,
            last_read: room
                .read_receipts()
                .latest_active
                .map(|receipt| format!("e:{}", receipt.event_id)),
            locked: false,
            join_locked: false,
            read_only: false,
            can_attach: true,
            reacts: Reacts::Any,
            voice_limit: None,
            slowmode: 0,
            slowed: false,
            timed_out_until: None,
            category: String::new(),
            category_id: None,
            request: false,
            person,
            people: vec![],
            ringing: vec![],
            recipients: Vec::new(),
            call_region: None,
            incoming: false,
            avatar: None,
            group_avatars: None,
            named: false,
            upload_limit: MAX_ATTACHMENT_BYTES,
            presence: None,
            activity: None,
            activities: Default::default(),
            parent: None,
            forum: false,
            mark: Default::default(),
            unlisted: false,
            tag: None,
            decoration: None,
            nameplate: None,
            style: None,
            official: false,
            empty: false,
            preview: None,
            voice_started: None,
            allowed: powers.of(&room).await,
        });
    }
    result.sort_by(|a, b| {
        b.direct
            .cmp(&a.direct)
            .then_with(|| a.voice.cmp(&b.voice))
            .then_with(|| cmp_ignore_case(&a.name, &b.name))
    });
    let joined: HashSet<_> = result.iter().map(|room| room.id.as_str()).collect();
    powers.keep(&joined);
    for server in &mut servers {
        let mut visited = HashSet::new();
        let mut pending = vec![server.id.clone()];
        while let Some(id) = pending.pop() {
            if !visited.insert(id.clone()) {
                continue;
            }
            if let Some(links) = children.get(&id) {
                pending.extend(links.iter().cloned());
            } else if joined.contains(id.as_str()) {
                server.channels.push(id);
            }
        }
        server.channels.sort();
    }
    servers.sort_by(|a, b| cmp_ignore_case(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
    RoomIndex {
        rooms: result,
        servers,
    }
}

fn cmp_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}
