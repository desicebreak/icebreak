//! What this account may do in each room, from the room's power levels, as
//! the model's [`Permissions`]: what a room's `allowed` holds. Reading the
//! power levels takes the store, so each room's are read once and kept
//! until an `m.room.power_levels` event changes them.

use matrix_sdk::ruma::{
    RoomId,
    events::{
        MessageLikeEventType, StateEventType,
        room::power_levels::{RoomPowerLevels, RoomPowerLevelsEventContent},
    },
};

use icebreak_model::chat::{Permission, Permissions};

use super::*;

/// Each joined room's permissions, read once, and the rooms whose power
/// levels changed since.
pub(super) struct Powers {
    held: HashMap<OwnedRoomId, Permissions>,
    changes: UnboundedReceiver<OwnedRoomId>,
    handler: EventHandlerHandle,
}

impl Powers {
    pub(super) fn watch(client: &Client) -> Self {
        let (changed, changes) = tokio::sync::mpsc::unbounded_channel();
        let handler = client.add_event_handler(
            move |_: SyncStateEvent<RoomPowerLevelsEventContent>, room: Room| {
                let changed = changed.clone();
                async move {
                    let _ = changed.send(room.room_id().to_owned());
                }
            },
        );
        Self {
            held: HashMap::new(),
            changes,
            handler,
        }
    }

    /// A room whose power levels changed. Cancel safe.
    pub(super) async fn changed(&mut self) -> Option<OwnedRoomId> {
        self.changes.recv().await
    }

    /// Reads `room`'s power levels again the next time it's listed.
    pub(super) fn forget(&mut self, room: &RoomId) {
        self.held.remove(room);
    }

    /// What this account may do in `room`, read once.
    pub(super) async fn of(&mut self, room: &Room) -> Permissions {
        if let Some(held) = self.held.get(room.room_id()) {
            return *held;
        }
        let held = allowed(&room.power_levels_or_default().await, room.own_user_id());
        self.held.insert(room.room_id().to_owned(), held);
        held
    }

    /// Forgets the rooms that aren't joined any more.
    pub(super) fn keep(&mut self, joined: &HashSet<&str>) {
        self.held.retain(|room, _| joined.contains(room.as_str()));
    }

    pub(super) fn stop(self, client: &Client) {
        client.remove_event_handler(self.handler);
    }
}

/// What `me` may do in a room with `levels`, as Icebreak names it. A joined
/// room is always readable; the rest follows the levels each event or
/// action takes. A creator, or a level of 100 or more, is an administrator,
/// as the member list's [`Role::Admin`] is.
pub(super) fn allowed(levels: &RoomPowerLevels, me: &UserId) -> Permissions {
    let send = levels.user_can_send_message(me, MessageLikeEventType::RoomMessage);
    let state = |kind| levels.user_can_send_state(me, kind);
    let admin = match levels.for_user(me) {
        UserPowerLevel::Int(level) => i64::from(level) >= 100,
        _ => true,
    };
    [
        (true, Permission::ViewChannel),
        (true, Permission::ReadHistory),
        (send, Permission::SendMessages),
        (send, Permission::AttachFiles),
        (send, Permission::EmbedLinks),
        (send, Permission::SendVoiceMessages),
        (
            levels.user_can_send_message(me, MessageLikeEventType::PollStart),
            Permission::SendPolls,
        ),
        (levels.user_can_invite(me), Permission::CreateInvite),
        (levels.user_can_kick(me), Permission::Kick),
        (levels.user_can_ban(me), Permission::Ban),
        (
            levels.user_can_redact_event_of_other(me),
            Permission::ManageMessages,
        ),
        (state(StateEventType::RoomName), Permission::ManageChannels),
        (
            state(StateEventType::RoomPowerLevels),
            Permission::ManageRoles,
        ),
        (admin, Permission::Administrator),
    ]
    .into_iter()
    .filter(|(holds, _)| *holds)
    .map(|(_, permission)| permission)
    .collect()
}

#[cfg(test)]
mod tests {
    use matrix_sdk::ruma::{
        Int, events::TimelineEventType, owned_user_id, room_version_rules::AuthorizationRules,
    };

    use super::*;

    #[test]
    fn power_levels_become_permissions() {
        let (admin, moderator, member) = (
            owned_user_id!("@admin:example.org"),
            owned_user_id!("@moderator:example.org"),
            owned_user_id!("@member:example.org"),
        );
        let mut content = RoomPowerLevelsEventContent::new(&AuthorizationRules::V1);
        content.users.insert(admin.clone(), Int::from(100));
        content.users.insert(moderator.clone(), Int::from(50));
        // As a room is made: only administrators change the power levels.
        content
            .events
            .insert(TimelineEventType::RoomPowerLevels, Int::from(100));
        let levels = RoomPowerLevels::new(content.clone().into(), &AuthorizationRules::V1, []);

        let everyone = Permission::ViewChannel
            | Permission::CreateInvite
            | Permission::ReadHistory
            | Permission::SendMessages
            | Permission::AttachFiles
            | Permission::EmbedLinks
            | Permission::SendVoiceMessages
            | Permission::SendPolls;
        let held = allowed(&levels, &member);
        assert_eq!(held, everyone);
        let held = allowed(&levels, &moderator);
        assert!(held.contains(Permission::Kick) && held.contains(Permission::Ban));
        assert!(held.contains(Permission::ManageMessages));
        assert!(held.contains(Permission::ManageChannels));
        assert!(!held.contains(Permission::ManageRoles));
        assert!(!held.contains(Permission::Administrator));
        let held = allowed(&levels, &admin);
        assert!(held.contains(Permission::ManageRoles));
        assert!(held.contains(Permission::Administrator));

        // A room where only moderators speak.
        content.events_default = Int::from(50);
        let levels = RoomPowerLevels::new(content.clone().into(), &AuthorizationRules::V1, []);
        assert!(!allowed(&levels, &member).contains(Permission::SendMessages));
        assert!(allowed(&levels, &member).contains(Permission::ReadHistory));
    }
}
