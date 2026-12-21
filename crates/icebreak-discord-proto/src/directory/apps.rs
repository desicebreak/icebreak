//! Where apps' commands are used, as Discord's client decides it, and the
//! apps' icons, read from the snapshot.

use icebreak_model::{commands::Place, directory::Apps, ids};

use crate::{ready::application_icon, snapshot::Snapshot};

impl Apps for Snapshot {
    fn command_place<'a>(&'a self, room: &'a str) -> Option<Place<'a>> {
        let (guild, channel) = ids::split_room(room)?;
        let account = self.account.as_ref();
        let adult = account.is_some_and(|account| account.nsfw_allowed);
        if guild == ids::DM {
            let dm = self.conversations.iter().find(|dm| dm.id == channel)?;
            return Some(Place {
                guild: None,
                channel,
                parent: None,
                recipient: if dm.group { None } else { dm.person.as_deref() },
                permissions: 0,
                roles: &[],
                nsfw: adult && account.is_some_and(|account| account.nsfw_commands_in_dms),
            });
        }
        let (server, _, me) = self.place(room)?;
        let found = server.server.channel(channel)?;
        // A thread takes its channel's command permissions, and whether
        // it's age-restricted.
        let parent = found.thread.as_ref().and(found.parent.as_deref());
        let nsfw = match parent {
            Some(parent) => server
                .server
                .channel(parent)
                .is_some_and(|parent| parent.nsfw),
            None => found.nsfw,
        };
        Some(Place {
            guild: Some(guild),
            channel,
            parent,
            recipient: None,
            permissions: server.channel_permissions(found, me, &server.marks.roles),
            roles: &server.marks.roles,
            nsfw: adult && (nsfw || server.server.age_restricted),
        })
    }

    fn app_icon(&self, app: &str, icon: &str) -> Option<String> {
        Some(application_icon(app, icon))
    }
}
