use icebreak_model::retry::Tries;

use super::{steady::Steady, *};

impl Discord {
    /// Downloads a file from Discord's CDN, or a picture kept on disk, in
    /// its turn, trying a few times.
    pub async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        self.fetch(url, limit, true, Some(Tries::few())).await
    }

    /// Downloads a file as [`Self::download`] does, for as long as it takes:
    /// each try has a turn of its own, so none waits behind it.
    pub async fn download_patiently(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        self.fetch(url, limit, true, Some(Tries::while_wanted()))
            .await
    }

    /// Downloads a file someone opened and waits for, ahead of the pictures
    /// downloading. While Discord is out of reach it's tried until it comes;
    /// dropping it stops it. An error means Discord doesn't have the file,
    /// or that Icebreak doesn't take it.
    pub async fn download_wanted(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        self.fetch(url, limit, false, Some(Tries::while_wanted()))
            .await
    }

    /// Downloads a file once, without waiting behind the pictures
    /// downloading: for a caller that keeps turns and tries of its own, as
    /// avatars and icons do.
    pub async fn download_now(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        self.fetch(url, limit, false, None).await
    }

    async fn fetch(
        &self,
        url: &str,
        limit: usize,
        queued: bool,
        tries: Option<Tries>,
    ) -> Result<Vec<u8>> {
        // An activity names a game's icon by the game until Discord says
        // which picture it is.
        let icon;
        let url = match activity::icon_application(url) {
            Some(application) => {
                icon = self
                    .application_icon(application)
                    .await?
                    .context("the application has no icon")?;
                icon.as_str()
            }
            None => url,
        };
        let kept = cache::picture_file(url);
        if let Some(target) = kept.clone()
            && let Some(data) = cache::read_kept(target, limit).await
        {
            tracing::trace!(%url, bytes = data.len(), "read a Discord picture from cache");
            return Ok(data);
        }
        tracing::trace!(%url, queued, "fetching a Discord picture from network");
        let get = |url: String| async move {
            if queued {
                self.api.download(&url, limit).await
            } else {
                self.api.download_now(&url, limit).await
            }
        };
        let data = match tries {
            Some(tries) => self.steadily(url, tries, get).await?,
            None => get(url.to_owned()).await?,
        };
        if let Some(target) = kept {
            cache::keep_at_detached(target, &data);
        }
        Ok(data)
    }

    /// The address of an application's icon, asked of Discord once.
    pub(super) async fn application_icon(&self, application: &str) -> Result<Option<String>> {
        let lock = || {
            self.application_icons
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        };
        if let Some(known) = lock().get(application) {
            return Ok(known.clone());
        }
        let found = self.api.public_applications(&[application]).await?;
        let icon = found
            .as_array()
            .into_iter()
            .flatten()
            .find(|found| found["id"] == application)
            .and_then(activity::icon_url);
        lock().insert(application.to_owned(), icon.clone());
        Ok(icon)
    }

    /// Downloads a file from Discord's CDN into `file`, empty so far, as it
    /// arrives, returning its size, as a GIF favourite's is kept. It's tried
    /// a few times.
    pub async fn download_into(
        &self,
        url: &str,
        file: &mut std::fs::File,
        limit: u64,
    ) -> Result<u64> {
        use std::io::Seek;
        let mut steady = Steady::new(url, Tries::few());
        loop {
            match self.api.download_into(&steady.url, file, limit).await {
                Ok(size) => return Ok(size),
                Err(error) => steady.after(self, error).await?,
            }
            file.set_len(0)?;
            file.rewind()?;
        }
    }

    /// Asks Discord's CDN for a file's bytes from `from`, up to `to`, as
    /// [`Api::download_part`] does; a video plays while it downloads. It's
    /// asked for until Discord answers; the bytes may still stop partway.
    pub async fn download_part(
        &self,
        url: &str,
        from: u64,
        to: Option<u64>,
        limit: u64,
    ) -> Result<
        api::FilePart<
            impl futures_util::Stream<Item = Result<impl std::ops::Deref<Target = [u8]> + Send + use<>>>
            + Send
            + Unpin
            + use<>,
        >,
    > {
        self.steadily(url, Tries::while_wanted(), |url| async move {
            self.api.download_part(&url, from, to, limit).await
        })
        .await
    }

    /// Changes whenever a name, avatar or role that messages show changes.
    pub fn names_version(&self) -> u64 {
        self.read_names().version()
    }

    /// Reads the shared [`Names`] table under a single read lock, for callers
    /// that perform many lookups together.
    pub fn with_names<R>(&self, read: impl FnOnce(&Names) -> R) -> R {
        read(&self.read_names())
    }

    /// A user's name in a server: their nickname, display name or username.
    pub fn name(&self, guild: &str, user: &str) -> Option<String> {
        self.read_names().name(guild, user).map(str::to_owned)
    }

    /// The name and avatar shown together on a post or its reply quote.
    /// A webhook supplies both with the message, even when its ID is known.
    pub fn author(
        &self,
        guild: Option<&str>,
        id: &str,
        name: &str,
        webhook: Option<&message::Webhook>,
    ) -> (String, String) {
        if let Some(webhook) = webhook {
            return (name.to_owned(), webhook.avatar(id));
        }
        let names = self.read_names();
        (
            names
                .name(guild.unwrap_or(PRIVATE), id)
                .unwrap_or(name)
                .to_owned(),
            names.avatar(guild.and_then(server), id),
        )
    }

    pub fn message_author(&self, guild: Option<&str>, message: &Message) -> (String, String) {
        self.author(
            guild,
            &message.author_id,
            &message.author,
            message.webhook.as_deref(),
        )
    }

    /// Where a user is signed in, as the last presence Discord sent about
    /// them said.
    pub fn platforms(&self, user: &str) -> Option<icebreak_discord_proto::message::Platforms> {
        self.read_names().platforms(user)
    }

    /// A user's username, such as `ann`.
    pub fn username(&self, user: &str) -> Option<String> {
        self.read_names().username(user).map(str::to_owned)
    }

    /// The address of a user's avatar, in a server or in DMs.
    pub fn avatar(&self, guild: Option<&str>, user: &str) -> String {
        self.read_names().avatar(guild.and_then(server), user)
    }

    /// When a user joined a server, in Unix milliseconds, if Discord has said.
    pub fn joined_at(&self, guild: &str, user: &str) -> Option<u64> {
        self.read_names().joined_at(guild, user)
    }

    /// When a member's timeout ends, in Unix milliseconds, if they're timed
    /// out as far as Icebreak knows; it may have ended already.
    pub fn timed_out_until(&self, guild: &str, user: &str) -> Option<u64> {
        self.read_names().timed_out_until(guild, user)
    }

    /// The server tag a user wears beside their name, if they do.
    pub fn server_tag(&self, user: &str) -> Option<icebreak_discord_proto::message::Tag> {
        self.read_names().server_tag(user).cloned()
    }

    /// The address of the decoration a user wears around their avatar, in a
    /// server or in DMs.
    pub fn decoration(&self, guild: Option<&str>, user: &str) -> Option<Arc<str>> {
        self.read_names().decoration(guild.and_then(server), user)
    }

    /// The nameplate a user equips, in a server or in DMs.
    pub fn nameplate(
        &self,
        guild: Option<&str>,
        user: &str,
    ) -> Option<icebreak_discord_proto::collectibles::Nameplate> {
        self.read_names().nameplate(guild.and_then(server), user)
    }

    /// The display name style a user draws their name with, in a server or
    /// in DMs.
    pub fn style(
        &self,
        guild: Option<&str>,
        user: &str,
    ) -> Option<icebreak_discord_proto::collectibles::Style> {
        self.read_names().style(guild.and_then(server), user)
    }

    /// A member's roles in a server by id, as far as they're known, shared
    /// with what learned them.
    pub fn roles(&self, guild: &str, user: &str) -> Arc<[String]> {
        self.read_names()
            .shared_roles(guild, user)
            .unwrap_or_default()
    }

    /// The ids of up to ten server members whose names start with `query`, whose
    /// names, avatars and roles are known once it answers.
    pub async fn search_members(&self, guild: &str, query: &str) -> Result<Vec<String>> {
        let (reply, found) = oneshot::channel();
        self.requests
            .send(Request::Search {
                guild: guild.into(),
                query: query.into(),
                reply,
            })
            .map_err(|_| anyhow!("Discord is offline."))?;
        tokio::time::timeout(SEARCH_TIMEOUT, found)
            .await
            .map_err(|_| anyhow!("Discord didn't answer the search."))?
            .map_err(|_| anyhow!("Discord disconnected during the search."))
    }

    /// Opens the DM with `user`, or finds the one already open; returns its channel
    /// id. The DM list has it once Discord's CHANNEL_CREATE arrives.
    pub async fn open_dm(&self, user: &str) -> Result<String> {
        self.dm_with(user).await
    }

    /// The DM with `user`: the one already listed, or one Discord opens,
    /// which may be new. Discord limits how many new DMs with people (not
    /// bots) an account starts, and flags one that starts many as a spammer.
    pub(super) async fn dm_with(&self, user: &str) -> Result<String> {
        let listed = self
            .snapshots
            .borrow()
            .conversations
            .iter()
            .find(|conversation| {
                !conversation.group && conversation.person.as_deref() == Some(user)
            })
            .map(|conversation| conversation.id.clone());
        if let Some(dm) = listed {
            return Ok(dm);
        }
        let person = !self.read_names().is_bot(user);
        if person && let Some(wait) = self.lock_new_dms().full(Instant::now()) {
            bail!(
                "You started {NEW_DMS} new DMs in the last few minutes, and Discord treats more as spam. Try again in {} min.",
                wait.as_secs().div_ceil(60)
            );
        }
        let dm = self.api.open_dm(user).await?;
        if person {
            self.lock_new_dms().push(Instant::now());
        }
        Ok(dm)
    }

    pub(super) fn lock_new_dms(&self) -> std::sync::MutexGuard<'_, limits::Window> {
        self.new_dms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// People to start a DM with whose names start with `query`, friends first; with
    /// an empty query, the friends alone.
    pub fn find_people(&self, query: &str) -> Vec<Person> {
        let snapshot = self.snapshots.borrow().clone();
        find_people(&snapshot, &self.read_names(), query)
    }

    /// The RGB colour of a member's name in a server: their highest coloured
    /// role's, once their roles are known.
    /// Someone's presence in server `guild`, as Discord's client asks for
    /// it when it opens their profile there: the member list has it only for
    /// the rows it has loaded, so a card opened from a message had no
    /// status. Asked over the gateway with the member (Request Guild
    /// Members with `presences`), waiting a while; none in a DM, or when
    /// Discord doesn't say.
    pub async fn member_presence(&self, guild: &str, user: &str) -> Option<MemberPresence> {
        let guild = server(guild)?;
        let (reply, answer) = oneshot::channel();
        let _ = self.requests.send(Request::Presence {
            guild: guild.into(),
            user: user.into(),
            reply,
        });
        let presence = tokio::time::timeout(SEARCH_TIMEOUT, answer)
            .await
            .ok()?
            .ok()??;
        let (activity, activities) =
            icebreak_discord_proto::member_list::parse_activities(&presence["activities"]);
        Some(MemberPresence {
            presence: Presence::parse(&presence),
            activity,
            activities,
        })
    }

    pub fn color(&self, server: &Server, user: &str) -> Option<u32> {
        server.color(self.read_names().roles(&server.id, user))
    }

    /// Where a member's name's gradient ends in a server, when their
    /// highest coloured role's name is one; see [`Server::gradient`].
    pub fn gradient(&self, server: &Server, user: &str) -> Option<(u32, Option<u32>)> {
        server.gradient(self.read_names().roles(&server.id, user))
    }

    /// What a tag in a message shows as, when the names known say.
    pub fn tag_text(&self, server: Option<&Server>, tag: &str) -> Option<String> {
        self.read_names().tag_text(server, tag)
    }

    /// The members known to hold `role` in a server, by user id.
    pub fn members_with_role(&self, guild: &str, role: &str) -> Vec<String> {
        self.read_names().members_with_role(guild, role)
    }

    /// Discord Markdown for Icebreak, with mentions, custom emoji and times as text.
    pub fn render(&self, server: Option<&Server>, content: &str) -> String {
        self.read_names().render(server, content)
    }

    pub(super) fn read_names(&self) -> std::sync::RwLockReadGuard<'_, Names> {
        self.names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn write_names(&self) -> std::sync::RwLockWriteGuard<'_, Names> {
        self.names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Asks Discord to join a voice channel, muted like every Icebreak call at
    /// first, and waits for the voice server it assigns.
    pub async fn join(&self, guild: &str, channel: &str) -> Result<VoiceServer> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::Join {
                guild: guild.into(),
                channel: channel.into(),
                reply,
            })
            .map_err(|_| anyhow!("Discord isn't connected. Restart Icebreak and try again."))?;
        answer
            .await
            .map_err(|_| anyhow!("Discord disconnected while joining voice."))?
    }

    /// Who the voice server of this account's call in `channel` of `guild`
    /// says is connected, by Discord user id, as [`icebreak_discord_voice_net::voice::Call::connected`]
    /// gives them; none once the call ends. The gateway's voice states may
    /// miss some, who snapshots then list in that channel too.
    pub fn heard_in_call(&self, guild: &str, channel: &str, users: &[u64]) {
        let heard = (!users.is_empty()).then(|| tracker::Heard {
            guild: guild.to_owned(),
            channel: channel.to_owned(),
            users: users.iter().map(u64::to_string).collect(),
        });
        let _ = self.requests.send(Request::Heard(heard));
    }

    pub fn leave(&self, guild: &str) {
        let _ = self.requests.send(Request::Leave {
            guild: guild.into(),
        });
    }

    /// Shows a note from Clyde in `channel`, as Discord's client's
    /// `sendBotMessage` does: an ephemeral message made here, which Discord
    /// never hears of. It shows until dismissed or Icebreak closes.
    pub fn bot_message(&self, channel: &str, content: &str) {
        let data = json!({
            "id": message::nonce(),
            "type": 0,
            "flags": message::EPHEMERAL,
            "channel_id": channel,
            "content": content,
            "author": {"id": "1", "username": "Clyde", "discriminator": "0000", "bot": true},
        });
        self.write_names().learn_message(None, &data);
        if let Some(message) = message::parse(&data) {
            let _ = self.live.send(Live::Created(message));
        }
    }

    /// Shows others whether this account is muted or deafened, and whether
    /// its camera is on.
    pub fn set_self(&self, guild: &str, channel: &str, mute: bool, deaf: bool, video: bool) {
        let _ = self.requests.send(Request::SelfState {
            guild: guild.into(),
            channel: channel.into(),
            mute,
            deaf,
            video,
        });
    }

    /// Starts sharing to the voice channel this account is in, and waits for
    /// the server Discord assigns the stream.
    pub async fn go_live(&self, guild: &str, channel: &str) -> Result<StreamServer> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::GoLive {
                guild: guild.into(),
                channel: channel.into(),
                reply,
            })
            .map_err(|_| anyhow!("Discord isn't connected. Restart Icebreak and try again."))?;
        answer
            .await
            .map_err(|_| anyhow!("Discord disconnected while starting the stream."))?
    }

    /// Starts watching a stream in the voice channel this account is in.
    pub async fn watch(&self, stream_key: &str) -> Result<StreamServer> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::Watch {
                stream_key: stream_key.into(),
                reply,
            })
            .map_err(|_| anyhow!("Discord isn't connected. Restart Icebreak and try again."))?;
        answer
            .await
            .map_err(|_| anyhow!("Discord disconnected while opening the stream."))?
    }

    /// Ends this account's stream, or stops watching someone else's.
    pub fn end_stream(&self, stream_key: &str) {
        let _ = self.requests.send(Request::EndStream {
            stream_key: stream_key.into(),
        });
    }

    pub fn pause_stream(&self, stream_key: &str, paused: bool) {
        let _ = self.requests.send(Request::PauseStream {
            stream_key: stream_key.into(),
            paused,
        });
    }

    /// Asks for these servers' soundboard sounds, which come as
    /// [`Live::SoundboardSounds`], one for each.
    pub fn request_soundboard(&self, guilds: Vec<String>) {
        if !guilds.is_empty() {
            let _ = self.requests.send(Request::Soundboard { guilds });
        }
    }

    /// Discord's own soundboard sounds, asked for the first time only.
    pub async fn default_sounds(&self) -> Result<Arc<[soundboard::Sound]>> {
        let mut kept = self.default_sounds.lock().await;
        if let Some(sounds) = kept.as_ref() {
            return Ok(sounds.clone());
        }
        let sounds: Arc<[soundboard::Sound]> = self.api.default_soundboard_sounds().await?.into();
        *kept = Some(sounds.clone());
        Ok(sounds)
    }
}
