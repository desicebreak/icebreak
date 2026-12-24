//! How a server's channels and categories are laid out, what each is, and
//! what the channel list follows and pins, read from the snapshot's
//! servers.

use std::collections::HashSet;

use icebreak_model::{
    chat::{
        BrowsedChannel, BrowsedKind, ChannelFacts, ChannelLayout, ChannelOverwrite, FollowChange,
        LayoutEntry, LayoutKind, ListFollow, ThreadRights, plain_snippet,
    },
    directory::Channels,
};

use crate::ids::room_id;
use crate::{
    marked::MarkedChannel,
    ready::{Access, Overwrite, permission},
    snapshot::Snapshot,
};

impl Channels for Snapshot {
    fn channel_layout(&self, place: &str) -> Option<ChannelLayout<'_>> {
        let (server, _, _) = self.place(place)?;
        let settings = &server.marks.notifications;
        let mut entries = Vec::with_capacity(
            server.categories.len() + server.text_channels.len() + server.voice_channels.len(),
        );
        for (id, category) in server.categories.iter() {
            entries.push(LayoutEntry {
                id,
                kind: LayoutKind::Category,
                parent: None,
                position: category.position,
                hidden: false,
                pinned: settings.of(id).pinned(),
            });
        }
        let channels = server
            .text_channels()
            .map(|channel| (LayoutKind::Text, channel))
            .chain(
                server
                    .voice_channels()
                    .map(|channel| (LayoutKind::Voice, channel)),
            );
        for (kind, MarkedChannel { channel, marks }) in channels {
            entries.push(LayoutEntry {
                id: &channel.id,
                kind,
                parent: channel.parent.as_deref(),
                position: channel.position,
                hidden: marks.access == Access::Hidden,
                pinned: settings.of(&channel.id).pinned(),
            });
        }
        Some(ChannelLayout {
            server: &server.id,
            follows_only: server.follows_only(),
            entries,
        })
    }

    fn channel_facts(&self, room: &str) -> Option<ChannelFacts> {
        let (server, Some(id), _) = self.place(room)? else {
            return None;
        };
        let channel = server.server.channel(id)?;
        let text = server.text_channels.iter().any(|known| known.id == id);
        Some(ChannelFacts {
            text,
            announcement: channel.announcement,
            forum: channel.forum.is_some(),
            parent: channel
                .parent
                .as_deref()
                .map(|parent| room_id(&server.id, parent)),
            thread_tags: channel.thread.as_ref().map(|thread| thread.tags.clone()),
        })
    }

    fn overwrites(&self, room: &str) -> Option<Vec<ChannelOverwrite>> {
        let (server, Some(id), _) = self.place(room)? else {
            return None;
        };
        let overwrites = match server.server.channel(id) {
            Some(channel) => &channel.overwrites,
            None => &server.categories.get(id)?.overwrites,
        };
        Some(
            overwrites
                .iter()
                .map(|overwrite| ChannelOverwrite {
                    id: overwrite.id.clone(),
                    member: overwrite.member,
                    allow: overwrite.allow,
                    deny: overwrite.deny,
                })
                .collect(),
        )
    }

    fn overwritten(&self, room: &str, overwrites: &[ChannelOverwrite]) -> Option<u64> {
        let (server, Some(_), me) = self.place(room)? else {
            return None;
        };
        let overwrites: Vec<_> = overwrites
            .iter()
            .map(|overwrite| Overwrite {
                id: overwrite.id.clone(),
                member: overwrite.member,
                allow: overwrite.allow,
                deny: overwrite.deny,
            })
            .collect();
        Some(server.overwritten(&overwrites, me, &server.marks.roles))
    }

    fn held_bits(&self, place: &str) -> Option<u64> {
        let (server, _, me) = self.place(place)?;
        Some(server.server_permissions(me, &server.marks.roles))
    }

    fn thread_rights(&self, room: &str) -> Option<ThreadRights> {
        let (server, Some(id), me) = self.place(room)? else {
            return None;
        };
        let channel = server.server.channel(id)?;
        let thread = channel.thread.as_ref()?;
        let held = server.channel_permissions(channel, me, &server.marks.roles);
        let manages = held & permission::MANAGE_THREADS != 0;
        let owns = thread.owner.as_deref() == Some(me);
        let edit = !thread.archived && (manages || owns && !thread.locked);
        let tags = edit
            && channel
                .parent
                .as_deref()
                .and_then(|parent| server.server.channel(parent))
                .and_then(|parent| parent.forum.as_deref())
                .is_some_and(|forum| forum.tags.iter().any(|tag| manages || !tag.moderated));
        // Discord checks both send permissions for an unlocked thread,
        // even for someone who hasn't joined it.
        let send = permission::SEND_MESSAGES | permission::SEND_MESSAGES_IN_THREADS;
        let reopens = if thread.locked {
            manages
        } else {
            held & send == send
        };
        Some(ThreadRights {
            edit,
            tags,
            close: edit,
            reopen: thread.archived && reopens,
            delete: manages,
        })
    }

    fn list_follow(&self, room: &str) -> Option<ListFollow> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        if !server.follows_only() {
            return None;
        }
        let known = server.server.channel(channel);
        if known.is_some_and(|known| known.thread.is_some()) {
            return None;
        }
        let settings = &server.marks.notifications;
        let category = known.and_then(|known| known.parent.as_deref());
        Some(
            if category.is_some_and(|category| settings.of(category).followed()) {
                ListFollow::ByCategory
            } else if settings.of(channel).followed() {
                ListFollow::Followed
            } else {
                ListFollow::NotFollowed
            },
        )
    }

    fn follow_flags(&self, room: &str, follow: bool) -> Option<u64> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        Some(server.marks.notifications.of(channel).follow_flags(follow))
    }

    fn pin_flags(&self, room: &str, pin: bool) -> Option<u64> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        Some(server.marks.notifications.of(channel).pin_flags(pin))
    }

    fn show_all_change(&self, server: &str, show: bool) -> Option<(u64, Vec<(String, u64)>)> {
        let (known, None, _) = self.place(server)? else {
            return None;
        };
        let settings = &known.marks.notifications;
        let flags = settings.show_all_flags(show);
        let follow = if show || settings.follows_any() {
            vec![]
        } else {
            known
                .text_channels()
                .chain(known.voice_channels())
                .filter(|channel| channel.marks.access != Access::Hidden)
                .map(|channel| {
                    let flags = settings.of(&channel.id).follow_flags(true);
                    (channel.id.clone(), flags)
                })
                .collect()
        };
        Some((flags, follow))
    }

    fn browse_follow(&self, room: &str, follow: bool) -> Option<FollowChange> {
        let (known, Some(channel), _) = self.place(room)? else {
            return None;
        };
        let settings = &known.marks.notifications;
        if settings.follows_only() {
            return Some(FollowChange::Channel(
                settings.of(channel).follow_flags(follow),
            ));
        }
        let follow: Vec<(String, u64)> = if settings.follows_any() {
            vec![(
                channel.to_owned(),
                settings.of(channel).follow_flags(follow),
            )]
        } else {
            // Follow the visible channels outside the cleared channel or
            // category.
            known
                .text_channels()
                .chain(known.voice_channels())
                .filter(|known| {
                    known.marks.access != Access::Hidden
                        && known.id != channel
                        && (follow || known.parent.as_deref() != Some(channel))
                })
                .map(|known| known.channel.id.as_str())
                .chain(follow.then_some(channel))
                .map(|id| (id.to_owned(), settings.of(id).follow_flags(true)))
                .collect()
        };
        Some(FollowChange::Server {
            flags: settings.show_all_flags(false),
            follow,
        })
    }

    fn browse_rows(&self, server: &str) -> Option<Vec<BrowsedChannel>> {
        let (known, None, _) = self.place(server)? else {
            return None;
        };
        let settings = &known.marks.notifications;
        let names = self.names.read();
        // Show All Channels on with none followed: Discord's client shows
        // every box ticked, as turning it off would follow them.
        let all = !settings.follows_only() && !settings.follows_any();
        let mut channels: Vec<_> = known
            .text_channels()
            .map(|channel| (false, channel))
            .chain(known.voice_channels().map(|channel| (true, channel)))
            .filter(|(_, channel)| channel.marks.access != Access::Hidden)
            .map(|(voice, channel)| (voice, channel.channel))
            .collect();
        channels.sort_by(|(av, a), (bv, b)| {
            (known.category_order_ref(a), *av, a.position, a.id.as_str()).cmp(&(
                known.category_order_ref(b),
                *bv,
                b.position,
                b.id.as_str(),
            ))
        });
        let mut rows = Vec::with_capacity(channels.len());
        let mut heading: Option<&str> = None;
        for (voice, channel) in channels {
            let category = channel
                .parent
                .as_deref()
                .filter(|parent| known.categories.contains_key(*parent));
            let by_category = category.is_some_and(|category| settings.of(category).followed());
            if let Some(category) = category
                && heading != Some(category)
            {
                heading = Some(category);
                rows.push(BrowsedChannel {
                    id: room_id(&known.id, category),
                    name: known.categories[category].name.clone(),
                    topic: String::new(),
                    kind: BrowsedKind::Category,
                    followed: all || by_category,
                    by_category: false,
                });
            }
            rows.push(BrowsedChannel {
                id: room_id(&known.id, &channel.id),
                name: channel.name.clone(),
                topic: channel
                    .topic
                    .as_deref()
                    .map(|topic| plain_snippet(&names.render(Some(known), topic)))
                    .unwrap_or_default(),
                kind: if voice {
                    BrowsedKind::Voice
                } else if channel.forum.is_some() {
                    BrowsedKind::Forum
                } else if channel.announcement {
                    BrowsedKind::Announcement
                } else {
                    BrowsedKind::Text
                },
                followed: all || by_category || settings.of(&channel.id).followed(),
                by_category,
            });
        }
        Some(rows)
    }

    fn invite_channel(&self, server: &str) -> Option<String> {
        let (server, None, me) = self.place(server)? else {
            return None;
        };
        let wanted = permission::VIEW_CHANNEL | permission::CREATE_INSTANT_INVITE;
        let first = |channels: &'_ [crate::ready::Channel]| {
            channels
                .iter()
                .filter(|channel| {
                    server.channel_permissions(channel, me, &server.marks.roles) & wanted == wanted
                })
                .min_by_key(|channel| (channel.position, &channel.id))
                .map(|channel| room_id(&server.id, &channel.id))
        };
        first(&server.text_channels).or_else(|| first(&server.voice_channels))
    }

    fn channels_of_types(&self, place: &str, types: &[u64]) -> Option<HashSet<&str>> {
        let (server, _, _) = self.place(place)?;
        Some(
            server
                .text_channels
                .iter()
                .chain(&server.voice_channels)
                .chain(server.threads.iter())
                .filter(|channel| {
                    channel
                        .channel_type
                        .is_some_and(|kind| types.contains(&u64::from(kind)))
                })
                .map(|channel| channel.id.as_str())
                .collect(),
        )
    }
}
