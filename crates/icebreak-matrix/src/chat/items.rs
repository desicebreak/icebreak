//! Timeline items: their keys, who reacted to them and the room one is in.
use super::*;

pub fn item_key(id: &TimelineEventItemId) -> String {
    match id {
        TimelineEventItemId::EventId(id) => format!("e:{id}"),
        TimelineEventItemId::TransactionId(id) => format!("t:{id}"),
    }
}

pub(super) fn parse_item(key: &str) -> Option<TimelineEventItemId> {
    if let Some(id) = key.strip_prefix("e:") {
        OwnedEventId::try_from(id)
            .ok()
            .map(TimelineEventItemId::EventId)
    } else {
        key.strip_prefix("t:")
            .filter(|id| !id.is_empty())
            .map(|id| TimelineEventItemId::TransactionId(OwnedTransactionId::from(id)))
    }
}

fn matches_item(id: &TimelineEventItemId, key: &str) -> bool {
    match id {
        TimelineEventItemId::EventId(id) => key.strip_prefix("e:") == Some(id.as_str()),
        TimelineEventItemId::TransactionId(id) => key.strip_prefix("t:") == Some(id.as_str()),
    }
}

/// Who reacted to `item` with `key`, in the order they reacted: up to
/// `limit` of them, after the one with id `after`. The timeline holds them
/// all, so only their names are looked up.
pub(super) async fn reactors(
    timeline: &Timeline,
    item: &str,
    key: &str,
    after: Option<&str>,
    limit: u32,
) -> Vec<Reactor> {
    let senders: Vec<OwnedUserId> = {
        let items = timeline.items().await;
        let Some(event) = items
            .iter()
            .filter_map(|item| item.as_event())
            .find(|event| matches_item(&event.identifier(), item))
        else {
            return Vec::new();
        };
        let Some(senders) = event.reactions().get(key) else {
            return Vec::new();
        };
        let start = after
            .and_then(|after| senders.keys().position(|sender| sender.as_str() == after))
            .map_or(0, |at| at + 1);
        senders
            .keys()
            .skip(start)
            .take(limit as usize)
            .cloned()
            .collect()
    };
    let own = timeline.room().own_user_id().to_owned();
    let own = Some(&*own);
    let mut people = Vec::with_capacity(senders.len());
    for sender in senders {
        let name = match timeline.room().get_member_no_sync(&sender).await {
            Ok(Some(member)) => member.name().to_owned(),
            _ => sender.localpart().to_owned(),
        };
        people.push(Reactor {
            id: sender.to_string(),
            name,
            username: sender.to_string(),
            avatar: String::new(),
            me: own == Some(&*sender),
        });
    }
    people
}

pub(super) fn active_timeline<'a>(open: Option<&'a OpenRoom>, room: &str) -> Option<&'a Timeline> {
    open.filter(|open| open.id() == room)
        .map(|open| open.timeline.as_ref())
}

/// Icebreak sends only from a cross-signed device, into joined encrypted rooms.
pub(super) async fn writable<'a>(
    session: &Session,
    open: Option<&'a OpenRoom>,
    room: &str,
) -> Result<&'a Timeline, &'static str> {
    if !session.device_is_trusted().await.unwrap_or(false) {
        return Err(
            "Verify this device before sending. Use your recovery key or another Matrix client.",
        );
    }
    let timeline =
        active_timeline(open, room).ok_or("Open this conversation again, then retry.")?;
    let room: &Room = timeline.room();
    if room.state() != matrix_sdk::RoomState::Joined || !room.encryption_state().is_encrypted() {
        return Err("Sending is available only in joined, encrypted rooms.");
    }
    Ok(timeline)
}
