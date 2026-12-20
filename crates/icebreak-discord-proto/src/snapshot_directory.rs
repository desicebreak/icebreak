//! The snapshot is the Discord account's [`Directory`]: an account's view
//! shares the snapshot it was built from, so the app's rare questions about
//! people and places read the service's own records and copy nothing.

use std::{any::Any, sync::Arc};

use icebreak_model::{chat::ServerPrivacy, directory::Directory, ids};

use crate::snapshot::Snapshot;

/// The guild of an app's server or room id.
fn guild(server: &str) -> Option<&str> {
    ids::split_place(server).map(|(guild, _)| guild)
}

impl Directory for Snapshot {
    fn member_name(&self, server: &str, user: &str) -> Option<String> {
        self.names
            .read()
            .name(guild(server)?, user)
            .map(str::to_owned)
    }

    fn nickname(&self, server: &str, user: &str) -> Option<String> {
        self.names
            .read()
            .nickname(guild(server)?, user)
            .map(str::to_owned)
    }

    fn member_roles(&self, server: &str, user: &str) -> Option<Arc<[String]>> {
        self.names.read().shared_roles(guild(server)?, user)
    }

    fn timed_out_until(&self, server: &str, user: &str) -> Option<u64> {
        self.names.read().timed_out_until(guild(server)?, user)
    }

    fn is_bot(&self, user: &str) -> bool {
        self.names.read().is_bot(user)
    }

    fn server_privacy(&self, server: &str) -> Option<ServerPrivacy> {
        let privacy = self.privacy.for_server(ids::split_server(server)?);
        Some(ServerPrivacy {
            direct_messages: privacy.direct_messages,
            message_requests: privacy.message_requests,
            activity_status: privacy.activity_status,
            activity_joining: privacy.activity_joining,
        })
    }

    fn group_owner(&self, room: &str) -> Option<String> {
        let (_, channel) = ids::split_place(room)?;
        let channel = channel?;
        self.conversations
            .iter()
            .find(|conversation| conversation.id == channel && conversation.group)
            .and_then(|conversation| conversation.owner.clone())
    }

    fn thread_state(&self, room: &str) -> Option<(bool, bool)> {
        let (guild, channel) = ids::split_room(room)?;
        let server = self.servers.iter().find(|server| server.id == guild)?;
        server
            .channel(channel)?
            .thread
            .as_ref()
            .map(|thread| (thread.joined, thread.archived))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
