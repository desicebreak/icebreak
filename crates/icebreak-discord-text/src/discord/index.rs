use super::*;
#[cfg(test)]
use icebreak_model::chat::sync_list;
use icebreak_model::chat::{ServerFolder, share_list};

/// Who is in a voice channel or DM call.
pub(super) fn in_voice(snapshot: &Snapshot, channel: &str) -> Vec<VoicePerson> {
    snapshot
        .voice
        .get(channel)
        .into_iter()
        .flatten()
        .map(voice_person)
        .collect()
}

pub use icebreak_discord_proto::threads::server_tag;

/// Discord's presence as Icebreak's chat names it.
pub fn presence(
    presence: icebreak_discord_proto::member_list::Presence,
) -> icebreak_model::chat::Presence {
    use icebreak_discord_proto::member_list::Presence as Discord;
    match presence {
        Discord::Online => icebreak_model::chat::Presence::Online,
        Discord::Mobile => icebreak_model::chat::Presence::Mobile,
        Discord::Idle => icebreak_model::chat::Presence::Idle,
        Discord::DoNotDisturb => icebreak_model::chat::Presence::DoNotDisturb,
        Discord::Offline => icebreak_model::chat::Presence::Offline,
    }
}

pub(super) fn voice_person(member: &icebreak_discord_api::service::VoiceMember) -> VoicePerson {
    VoicePerson {
        id: member.user_id.clone(),
        name: member.name.clone(),
        avatar: Some(member.avatar.clone()),
        muted: member.muted,
        deafened: member.deafened,
        server_muted: member.server_muted,
        speaking_blocked: member.speaking_blocked,
        server_deafened: member.server_deafened,
        streaming: member.streaming,
        video: member.video,
        elsewhere: member.elsewhere,
        joined: member.joined,
        style: member.style.map(|style| Arc::new(style.into())),
        tag: server_tag(member.tag.clone()),
    }
}

/// The servers, channels and DMs to list, in Discord's order: by category,
/// text channels before voice channels in each, and the latest DM first.
/// They stay listed while Discord reconnects; joining and sending wait for
/// the connection. Voice channels this account can see but not join are
/// listed locked, as in Discord, though their chat may be read, and
/// channels it can't send in are read-only. Channels hidden from it are
/// listed locked only with `show_hidden`.
pub fn index(snapshot: &Snapshot, show_hidden: bool) -> (Vec<Arc<ChatRoom>>, Vec<Arc<ChatServer>>) {
    let mut index = Index::default();
    index.update(snapshot, show_hidden);
    (
        index.rooms().cloned().collect(),
        index.servers().cloned().collect(),
    )
}

/// [`index`], kept between snapshots: each server's rooms are made again
/// only when the server, this account or its marks in it, who is in its voice
/// channels or its listed member count changed, so a large account's
/// thousands of channels aren't remade for every change. Rooms and servers
/// that come out the same as before are kept, so the application's lists go
/// on sharing them.
#[derive(Default)]
pub struct Index {
    /// The DMs, the latest first.
    dms: Vec<Arc<ChatRoom>>,
    /// Each DM's room and what it was made from, by DM id.
    pub(super) dm_sources: HashMap<String, IndexedDm>,
    /// Who the DMs were listed for: those a call rings leave this account out.
    pub(super) me: String,
    pub(super) servers: Vec<Indexed>,
    /// Shared voice, voice-start, and folder allocations from the last update,
    /// used to skip per-channel voice lookups and folder map rebuilds via pointer equality.
    last_voice: Option<VoiceStates>,
    last_voice_started: Option<Arc<HashMap<String, u64>>>,
    last_folders: Option<Arc<[icebreak_discord_proto::settings::Folder]>>,
}

/// One DM's room, and what it was made from.
pub(super) struct IndexedDm {
    /// Compared by address: the tracker shares a DM between snapshots while
    /// it doesn't change.
    source: Arc<Conversation>,
    pub(super) premium: u8,
    /// Who was in its call.
    pub(super) voice: Vec<VoiceMember>,
    pub(super) room: Arc<ChatRoom>,
}

/// One server's rooms, and what they were made from.
pub(super) struct Indexed {
    /// Compared by address: the server and its marks are each shared
    /// between snapshots while they don't change.
    source: MarkedServer,
    pub(super) show_hidden: bool,
    pub(super) premium: u8,
    /// Who was in each of its voice channels with anyone in it, by channel
    /// id, and when its session started.
    pub(super) voice: Vec<(
        String,
        Vec<icebreak_discord_api::service::VoiceMember>,
        Option<u64>,
    )>,
    /// The member count of its channel whose list was on screen.
    pub(super) listed: Option<(String, u64)>,
    /// Its threads on screen, which list while they show.
    pub(super) viewing: Vec<String>,
    pub(super) rooms: Vec<Arc<ChatRoom>>,
    pub(super) server: Arc<ChatServer>,
}

impl Indexed {
    pub(super) fn voice<'a>(
        snapshot: &'a Snapshot,
        server: &'a icebreak_discord_proto::ready::Server,
    ) -> impl Iterator<
        Item = (
            &'a String,
            &'a Vec<icebreak_discord_api::service::VoiceMember>,
            Option<u64>,
        ),
    > {
        server.voice_channels.iter().filter_map(|channel| {
            snapshot
                .voice
                .get_key_value(&channel.id)
                .filter(|(_, members)| !members.is_empty())
                .map(|(id, members)| (id, members, snapshot.voice_started.get(id).copied()))
        })
    }

    pub(super) fn listed<'a>(
        snapshot: &'a Snapshot,
        server: &icebreak_discord_proto::ready::Server,
    ) -> Option<&'a (String, u64)> {
        snapshot
            .listed
            .as_ref()
            .filter(|(channel, _)| server.text_channels.iter().any(|text| &text.id == channel))
    }

    pub(super) fn viewing_iter<'a>(
        snapshot: &'a Snapshot,
        server: &'a icebreak_discord_proto::ready::Server,
    ) -> impl Iterator<Item = &'a str> {
        snapshot
            .viewing
            .iter()
            .filter(|viewing| server.threads.iter().any(|thread| &thread.id == *viewing))
            .map(String::as_str)
    }

    /// Whether these rooms still show `server` in `snapshot`.
    fn current(
        &self,
        snapshot: &Snapshot,
        server: &MarkedServer,
        show_hidden: bool,
        premium: u8,
        voice_unchanged: bool,
    ) -> bool {
        Arc::ptr_eq(&self.source.server, &server.server)
            && Arc::ptr_eq(&self.source.marks, &server.marks)
            && self.show_hidden == show_hidden
            && self.premium == premium
            && self.listed.as_ref() == Self::listed(snapshot, server)
            && Self::viewing_iter(snapshot, server).eq(self.viewing.iter().map(String::as_str))
            && (voice_unchanged
                || Self::voice(snapshot, server)
                    .map(Some)
                    .chain(std::iter::once(None))
                    .zip(self.voice.iter().map(Some).chain(std::iter::once(None)))
                    .all(|(now, then)| match (now, then) {
                        (Some((id, members, started)), Some((was_id, was, was_started))) => {
                            id == was_id && members == was && started == *was_started
                        }
                        (None, None) => true,
                        _ => false,
                    }))
    }

    fn build(
        snapshot: &Snapshot,
        server: &MarkedServer,
        show_hidden: bool,
        premium: u8,
        folder: Option<ServerFolder>,
    ) -> Self {
        let (made, mut listed) = server_rooms(snapshot, server, show_hidden, premium);
        listed.folder = folder;
        let mut rooms = Vec::new();
        share_list(&mut rooms, made);
        Self {
            source: server.clone(),
            show_hidden,
            premium,
            voice: Self::voice(snapshot, server)
                .map(|(id, members, started)| (id.clone(), members.clone(), started))
                .collect(),
            listed: Self::listed(snapshot, server).cloned(),
            viewing: Self::viewing_iter(snapshot, server)
                .map(str::to_owned)
                .collect(),
            rooms,
            server: Arc::new(listed),
        }
    }

    fn rebuild(
        &mut self,
        snapshot: &Snapshot,
        server: &MarkedServer,
        show_hidden: bool,
        premium: u8,
        folder: &Option<ServerFolder>,
    ) {
        let (made, mut listed) = server_rooms(snapshot, server, show_hidden, premium);
        listed.folder.clone_from(folder);
        if *self.server != listed {
            self.server = Arc::new(listed);
        }
        share_list(&mut self.rooms, made);
        self.source = server.clone();
        self.show_hidden = show_hidden;
        self.premium = premium;
        self.voice = Self::voice(snapshot, server)
            .map(|(id, members, started)| (id.clone(), members.clone(), started))
            .collect();
        self.listed = Self::listed(snapshot, server).cloned();
        self.viewing = Self::viewing_iter(snapshot, server)
            .map(str::to_owned)
            .collect();
    }
}

fn folder_map(
    folders: &[icebreak_discord_proto::settings::Folder],
) -> HashMap<&str, &icebreak_discord_proto::settings::Folder> {
    if folders.is_empty() {
        HashMap::new()
    } else {
        folders
            .iter()
            .flat_map(|folder| folder.servers.iter().map(move |id| (id.as_str(), folder)))
            .collect()
    }
}

fn folder_for(
    folders: &HashMap<&str, &icebreak_discord_proto::settings::Folder>,
    server_id: &str,
) -> Option<ServerFolder> {
    folders.get(server_id).map(|folder| ServerFolder {
        id: format!("{FOLDER_PREFIX}{}", folder.id),
        name: folder.name.clone(),
        color: folder.color,
    })
}

impl Index {
    /// The DMs, then each server's rooms, as listed from the last snapshot.
    pub fn rooms(&self) -> impl Iterator<Item = &Arc<ChatRoom>> + Clone {
        self.dms
            .iter()
            .chain(self.servers.iter().flat_map(|indexed| &indexed.rooms))
    }

    /// The servers, as listed from the last snapshot.
    pub fn servers(&self) -> impl Iterator<Item = &Arc<ChatServer>> + Clone {
        self.servers.iter().map(|indexed| &indexed.server)
    }

    /// Lists `snapshot`, making again only the servers that changed; see
    /// [`Self::rooms`] and [`Self::servers`].
    pub fn update(&mut self, snapshot: &Snapshot, show_hidden: bool) {
        let premium = snapshot
            .account
            .as_ref()
            .map_or(0, |account| account.premium_type);
        let me = snapshot.user_id.as_deref().unwrap_or_default();
        // What a server's rooms allow is this account's: another's, or
        // the account becoming known, makes them again.
        if self.me != me {
            self.servers.clear();
        }
        let dm_voice_unchanged = self
            .last_voice
            .as_ref()
            .is_some_and(|voice| VoiceStates::ptr_eq(voice, &snapshot.voice));
        let voice_unchanged = dm_voice_unchanged
            && self
                .last_voice_started
                .as_ref()
                .is_some_and(|started| Arc::ptr_eq(started, &snapshot.voice_started));
        let folders_unchanged = self
            .last_folders
            .as_ref()
            .is_some_and(|folders| Arc::ptr_eq(folders, &snapshot.folders));
        let mut folders = (!folders_unchanged).then(|| folder_map(&snapshot.folders));
        let same_order = self.servers.len() == snapshot.servers.len()
            && self
                .servers
                .iter()
                .zip(&snapshot.servers)
                .all(|(indexed, server)| indexed.source.id == server.id);
        if same_order {
            for (indexed, server) in self.servers.iter_mut().zip(&snapshot.servers) {
                if folders_unchanged {
                    if !indexed.current(snapshot, server, show_hidden, premium, voice_unchanged) {
                        let folder = indexed.server.folder.clone();
                        indexed.rebuild(snapshot, server, show_hidden, premium, &folder);
                    }
                } else {
                    let folder = folder_for(
                        folders
                            .as_ref()
                            .expect("folder map built when folders changed"),
                        &server.id,
                    );
                    if !indexed.current(snapshot, server, show_hidden, premium, voice_unchanged) {
                        indexed.rebuild(snapshot, server, show_hidden, premium, &folder);
                    } else if indexed.server.folder != folder {
                        // A folder changes without its servers.
                        Arc::make_mut(&mut indexed.server).folder = folder;
                    }
                }
            }
        } else {
            let mut old: Vec<Option<Indexed>> = self.servers.drain(..).map(Some).collect();
            let matches: Vec<Option<usize>> = {
                let mut by_id: HashMap<&str, usize> = old
                    .iter()
                    .enumerate()
                    .filter_map(|(i, item)| Some((item.as_ref()?.source.id.as_str(), i)))
                    .collect();
                snapshot
                    .servers
                    .iter()
                    .map(|server| by_id.remove(server.id.as_str()))
                    .collect()
            };
            self.servers.reserve(snapshot.servers.len());
            for (server, matched) in snapshot.servers.iter().zip(matches) {
                let indexed = match matched.and_then(|i| old[i].take()) {
                    Some(mut indexed) => {
                        if folders_unchanged {
                            if !indexed.current(
                                snapshot,
                                server,
                                show_hidden,
                                premium,
                                voice_unchanged,
                            ) {
                                let folder = indexed.server.folder.clone();
                                indexed.rebuild(snapshot, server, show_hidden, premium, &folder);
                            }
                        } else {
                            let folder = folder_for(
                                folders
                                    .as_ref()
                                    .expect("folder map built when folders changed"),
                                &server.id,
                            );
                            if !indexed.current(
                                snapshot,
                                server,
                                show_hidden,
                                premium,
                                voice_unchanged,
                            ) {
                                indexed.rebuild(snapshot, server, show_hidden, premium, &folder);
                            } else if indexed.server.folder != folder {
                                Arc::make_mut(&mut indexed.server).folder = folder;
                            }
                        }
                        indexed
                    }
                    None => {
                        let folders = folders.get_or_insert_with(|| folder_map(&snapshot.folders));
                        let folder = folder_for(folders, &server.id);
                        Indexed::build(snapshot, server, show_hidden, premium, folder)
                    }
                };
                self.servers.push(indexed);
            }
        }
        self.update_dms(snapshot, premium, me, dm_voice_unchanged);
        self.last_voice = Some(snapshot.voice.clone());
        self.last_voice_started = Some(Arc::clone(&snapshot.voice_started));
        self.last_folders = Some(Arc::clone(&snapshot.folders));
    }

    /// Lists the DMs of `snapshot`, making again only those that changed.
    fn update_dms(&mut self, snapshot: &Snapshot, premium: u8, me: &str, voice_unchanged: bool) {
        if self.me != me {
            self.dm_sources.clear();
            me.clone_into(&mut self.me);
        }
        self.dms.clear();
        for dm in &snapshot.conversations {
            let room = match self.dm_sources.get_mut(dm.id.as_str()) {
                Some(indexed)
                    if Arc::ptr_eq(&indexed.source, dm)
                        && indexed.premium == premium
                        && (voice_unchanged
                            || indexed.voice
                                == snapshot.voice.get(&dm.id).map_or(&[][..], Vec::as_slice)) =>
                {
                    indexed.room.clone()
                }
                Some(indexed) => {
                    let voice = snapshot.voice.get(&dm.id).map_or(&[][..], Vec::as_slice);
                    // A call starting changes the DM but not its room.
                    let room = dm_room(snapshot, dm, premium, me);
                    if *indexed.room != room {
                        indexed.room = Arc::new(room);
                    }
                    indexed.source = dm.clone();
                    indexed.premium = premium;
                    voice.clone_into(&mut indexed.voice);
                    indexed.room.clone()
                }
                None => {
                    let voice = snapshot.voice.get(&dm.id).map_or(&[][..], Vec::as_slice);
                    let room = Arc::new(dm_room(snapshot, dm, premium, me));
                    let indexed = IndexedDm {
                        source: dm.clone(),
                        premium,
                        voice: voice.to_vec(),
                        room: room.clone(),
                    };
                    self.dm_sources.insert(dm.id.clone(), indexed);
                    room
                }
            };
            self.dms.push(room);
        }
        // Each DM closed leaves one more indexed than listed.
        if self.dm_sources.len() > self.dms.len() {
            let open: HashSet<&str> = snapshot
                .conversations
                .iter()
                .map(|dm| dm.id.as_str())
                .collect();
            self.dm_sources.retain(|id, _| open.contains(id.as_str()));
        }
    }

    /// [`Self::update`], into lists that change only where they differ.
    #[cfg(test)]
    pub(super) fn update_into(
        &mut self,
        snapshot: &Snapshot,
        show_hidden: bool,
        rooms: &mut Vec<Arc<ChatRoom>>,
        servers: &mut Vec<Arc<ChatServer>>,
    ) -> bool {
        self.update(snapshot, show_hidden);
        sync_list(rooms, self.rooms()) | sync_list(servers, self.servers())
    }
}
