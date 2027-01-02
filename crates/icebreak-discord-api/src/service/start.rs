use super::*;

impl Discord {
    /// Connects on the current Tokio runtime and keeps reconnecting until
    /// Discord rejects the token.
    pub fn start(token: String) -> Result<Self> {
        crate::media_policy::monitor();
        let (live, _) = broadcast::channel(LIVE_BACKLOG);
        let captcha_live = live.clone();
        let api = Arc::new(Api::new(token.clone())?.with_captcha(move |page| {
            let _ = captcha_live.send(Live::Captcha(page.map(str::to_owned)));
        }));
        let (requests, receiver) = mpsc::unbounded_channel();
        // Restore account settings while Icebreak connects.
        let key = crate::token::cache_key()
            .inspect_err(|error| tracing::warn!(%error, "Discord's files won't be kept"))
            .ok();
        let cache::Loaded {
            snapshot: cached,
            names,
            lists,
            client_state,
            unreads: saved_unreads,
        } = cache::load(&token, key);
        let presence = settings::presence(
            if cached.presence.is_empty() {
                "online"
            } else {
                &cached.presence
            },
            cached.custom_status.as_ref(),
            now_ms(),
            settings::Away::default(),
        );
        let names = Arc::new(RwLock::new(names));
        let mut cached = cached;
        // READY determines DM order and request previews. Publishing yesterday's
        // list first would move conversations under the pointer on startup.
        cached.conversations = Vec::new();
        cached.names = SharedNames::new(names.clone());
        let (snapshots, watcher) = watch::channel(Arc::new(cached));
        let notes = Notes::default();
        // Sharing waits for READY unless an earlier session's settings said.
        let (show_game, shown) = watch::channel(watcher.borrow().show_game);
        let activity = crate::own_activity::start(api.clone(), watcher.clone(), shown);
        // Nothing is known of a linked Spotify until READY.
        let (spotify, accounts) = watch::channel(crate::spotify::Accounts::default());
        let spotify_control = Arc::new(crate::spotify::Control::new(api.clone(), accounts.clone()));
        let music = crate::spotify::start(api.clone(), accounts);
        let shared_music = music.clone();
        tokio::spawn(cache::keep(watcher.clone(), names.clone()));
        tokio::spawn(session::run(
            token,
            receiver,
            Shared {
                snapshots,
                live: live.clone(),
                names: names.clone(),
                notes: notes.clone(),
                api: api.clone(),
                lists: MemberLists::new(
                    lists,
                    live.clone(),
                    names.clone(),
                    Presence::parse(&presence),
                ),
                presence,
                activity,
                show_game,
                music,
                spotify,
                plugin_activity: None,
                presence_filter: None,
                inactive: None,
                viewing: None,
                beside: None,
                heard: None,
                client_state,
                saved_unreads,
            },
        ));
        let kept_commands = commands::Kept::watching(live.subscribe());
        Ok(Self {
            requests,
            snapshots: watcher,
            live,
            api,
            names,
            profiles: Arc::default(),
            tag_servers: Arc::default(),
            game_search: Arc::default(),
            feed_place: Arc::default(),
            notes,
            effects: Arc::default(),
            frames: Arc::default(),
            listed_threads: Arc::default(),
            new_dms: Arc::new(Mutex::new(limits::Window::new(NEW_DMS, NEW_DM_SPAN))),
            application_icons: Arc::default(),
            mfa: Arc::default(),
            default_sounds: Arc::default(),
            commands: kept_commands,
            autocompletes: interactions::Autocompletes::default(),
            status_writes: Arc::default(),
            activity_writes: Arc::default(),
            spotify_control,
            shared_music,
            folder_writes: Arc::default(),
            favorite_writes: Arc::default(),
            signing: Arc::default(),
            // Two, so that a slow answer to an earlier search doesn't hold up
            // the one wanted.
            gif_searches: newest::Newest::new(2),
            favorite_gif_lists: newest::Newest::new(1),
        })
    }

    /// Asks the linked Spotify's player something, or tells it to do
    /// something, with the token Discord lends: the token stays here.
    pub async fn spotify(
        &self,
        command: crate::spotify::Command,
    ) -> Result<Value, crate::spotify::Refusal> {
        self.spotify_control.run(&command).await
    }

    /// The song this session shares as "Listening to Spotify", as it changes.
    pub fn shared_music(&self) -> watch::Receiver<Option<Arc<Value>>> {
        self.shared_music.clone()
    }

    /// The devices signed in to this account, as Discord's Devices page lists
    /// them: `GET /auth/sessions` (docs.discord.food, authentication, Get
    /// Auth Sessions), `{ user_sessions: [...] }`.
    pub async fn auth_sessions(&self) -> Result<Value> {
        self.api.auth_sessions().await
    }

    /// Discord's affinity scores for this account, read-only: who it is most
    /// likely to talk to, or which servers it uses most (docs.discord.food,
    /// resources/user). `{ user_affinities: [...] }` or `{ guild_affinities:
    /// [...] }`, as Discord answers.
    pub async fn affinities(&self, which: Affinities) -> Result<Value> {
        self.api.affinities(which.path()).await
    }

    /// Changes this account's bio and pronouns, as the profile editor does:
    /// `PATCH /users/@me/profile` (docs.discord.food, resources/user, Modify
    /// User Profile).
    pub async fn set_bio_and_pronouns(
        &self,
        bio: Option<&str>,
        pronouns: Option<&str>,
    ) -> Result<()> {
        let mut body = serde_json::json!({});
        if let Some(bio) = bio {
            body["bio"] = serde_json::json!(bio);
        }
        if let Some(pronouns) = pronouns {
            body["pronouns"] = serde_json::json!(pronouns);
        }
        self.api.modify_profile_me(&body).await.map(drop)
    }

    pub fn snapshots(&self) -> watch::Receiver<Arc<Snapshot>> {
        self.snapshots.clone()
    }

    pub fn reconnect(&self) {
        if matches!(&self.snapshots.borrow().status, Status::Offline(_)) {
            let _ = self.requests.send(Request::Reconnect);
        }
    }

    /// Message events for every channel, from now on.
    pub fn live(&self) -> broadcast::Receiver<Live> {
        self.live.subscribe()
    }

    /// The apps' commands for a channel: its server's index, or the DM
    /// with a bot's, merged with this account's own. Discord's client asks
    /// for no other DM's or group DM's. Each index is fetched when first
    /// asked for, which the person typing `/` or opening a menu with Apps
    /// does, and kept until Discord's client would count it out of date
    /// ([`commands::Stale`]). A DM's that can't be had leaves the account's
    /// own.
    pub async fn command_index(
        &self,
        guild: Option<&str>,
        channel: &str,
    ) -> Result<Arc<commands::CommandIndex>> {
        let fetch = |resource: String| async move { self.api.command_index(&resource).await };
        let place = match guild {
            Some(guild) => {
                let owner = commands::Owner::Guild(guild.to_owned());
                Some(self.commands.get(owner, None, fetch).await?)
            }
            None => match self.dm_bot(channel) {
                Some(bot) => {
                    let owner = commands::Owner::Channel(channel.to_owned());
                    self.commands
                        .get(owner, Some(&bot), fetch)
                        .await
                        .inspect_err(|error| tracing::debug!(%error, "no command index for a DM"))
                        .ok()
                }
                None => None,
            },
        };
        let own = self
            .commands
            .get(commands::Owner::User, None, fetch)
            .await?;
        Ok(match place {
            // The account's own come first: a command in both is theirs,
            // as Discord's client takes it.
            Some(place) => Arc::new(own.merged(&place)),
            None => own,
        })
    }

    /// The bot a one-to-one DM is with, if it's with one.
    pub(super) fn dm_bot(&self, channel: &str) -> Option<String> {
        let person = self
            .snapshots
            .borrow()
            .conversations
            .iter()
            .find(|dm| dm.id == channel && !dm.group)?
            .person
            .clone()?;
        self.read_names().is_bot(&person).then_some(person)
    }

    /// Tells Discord a server's channel is on screen, so its messages arrive
    /// live. With a text `channel`, its member list arrives as [`Live::Members`].
    /// DMs arrive live anyway; with [`PRIVATE`] as the server, a group DM's
    /// members arrive the same way.
    pub fn view(&self, guild: &str, channel: Option<&str>) {
        let _ = self.requests.send(Request::View {
            guild: guild.into(),
            channel: channel.map(str::to_owned),
        });
    }

    /// Has a server's messages arrive live for a channel loaded ahead of its
    /// opening, without it being on screen. DMs' do anyway.
    pub fn follow(&self, guild: &str) {
        if guild != PRIVATE {
            let _ = self.requests.send(Request::Follow(guild.into()));
        }
    }

    /// Says which rows of the channel's member list on screen are in view,
    /// `first` to `last` of [`Rows`], so Discord sends them and those near,
    /// as [`Live::Members`].
    pub fn member_rows(&self, guild: &str, channel: &str, first: usize, last: usize) {
        let _ = self.requests.send(Request::MemberRows {
            guild: guild.into(),
            channel: channel.into(),
            first,
            last,
        });
    }

    /// Marks a channel read in Icebreak, and on Discord too with `sync`.
    pub fn mark_read(&self, guild: &str, channel: &str, sync: bool) {
        let _ = self.requests.send(Request::MarkRead {
            guild: guild.into(),
            channel: channel.into(),
            sync,
        });
    }

    /// Marks a channel unread in Icebreak after the message `last`, with
    /// `mentions` of those after it calling on this account, and on Discord
    /// too with `sync`, as Mark Unread in Discord's client does.
    pub fn mark_unread(&self, channel: &str, last: u64, mentions: u64, sync: bool) {
        let _ = self.requests.send(Request::MarkUnread {
            channel: channel.into(),
            last,
            mentions,
            sync,
        });
    }

    /// A page of a channel's messages.
    pub async fn history(&self, guild: &str, channel: &str, span: Span<'_>) -> Result<Page> {
        let around = match span {
            Span::Around(id) => id.parse::<u64>().ok(),
            _ => None,
        };
        let values = self.api.messages(channel, span).await?;
        // The open channel shows them again once their authors arrive.
        let (mut messages, _) = self.learn(guild, &values, false);
        messages.sort_by_key(Message::order);
        let ids = || {
            values
                .iter()
                .filter_map(|value| value["id"].as_str()?.parse::<u64>().ok())
        };
        // Discord sends up to half a page from before the snowflake and
        // half from it on. Its client takes fewer than that before it, less
        // one, as the channel's start, and fewer from it on as its newest.
        let (full, newest) = match around {
            Some(around) => {
                let before = ids().filter(|&id| id < around).count();
                (
                    before + 1 >= PAGE.div_ceil(2),
                    values.len() - before < PAGE / 2,
                )
            }
            None => (values.len() >= PAGE, false),
        };
        Ok(Page {
            messages,
            oldest: ids().min(),
            full,
            newest,
        })
    }

    /// The quote of the message `id` a reply answers, learning its author,
    /// or none once it's gone.
    pub async fn original(&self, guild: &str, channel: &str, id: &str) -> Result<Option<Reply>> {
        let Some(original) = self.api.message(channel, id).await? else {
            return Ok(None);
        };
        self.learn(guild, std::slice::from_ref(&original), false);
        Ok(Some(Reply::of(&original)))
    }

    /// Messages from a server's channel, or with [`PRIVATE`] a DM, learning
    /// their authors. Messages fetched over HTTP carry no server profiles,
    /// so the nicknames, server avatars and roles of authors not known yet
    /// are asked for; they arrive as [`Live::Names`], and with `wait` the
    /// receiver returned, if any, hears when.
    pub(super) fn learn(
        &self,
        guild: &str,
        values: &[serde_json::Value],
        wait: bool,
    ) -> (Vec<Message>, Option<oneshot::Receiver<Vec<String>>>) {
        let server = server(guild);
        let mut unknown = HashSet::new();
        {
            let mut names = self.write_names();
            for value in values {
                names.learn_message(server, value);
                if let (Some(guild), Some(author)) = (server, value["author"]["id"].as_str())
                    && !value["webhook_id"].is_string()
                    && !names.knows_member(guild, author)
                {
                    unknown.insert(author.to_owned());
                }
            }
        }
        let mut arrived = None;
        if !unknown.is_empty() {
            let reply = wait.then(|| {
                let (reply, receiver) = oneshot::channel();
                arrived = Some(receiver);
                reply
            });
            let _ = self.requests.send(Request::Members {
                guild: guild.into(),
                users: unknown.into_iter().collect(),
                reply,
            });
        }
        (values.iter().filter_map(message::parse).collect(), arrived)
    }

    /// [`Self::learn`], waiting a while for the authors' server profiles,
    /// for messages shown once rather than kept up to date.
    pub(super) async fn learn_authors(
        &self,
        guild: &str,
        values: &[serde_json::Value],
    ) -> Vec<Message> {
        let (messages, arrived) = self.learn(guild, values, true);
        if let Some(arrived) = arrived {
            let _ = tokio::time::timeout(SEARCH_TIMEOUT, arrived).await;
        }
        messages
    }

    /// Who reacted to the message `id` with `emoji`, in the API's form: up
    /// to `limit`, by user id, after the user `after`, named as
    /// [`Self::people`] names them.
    pub async fn reactors(
        &self,
        guild: &str,
        channel: &str,
        id: &str,
        emoji: &str,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Reactor>> {
        let users = self.api.reactors(channel, id, emoji, after, limit).await?;
        Ok(self.people(guild, &users).await)
    }

    /// Who voted for `answer` of the poll of the message `id`, as
    /// [`Self::reactors`] lists who reacted.
    pub async fn voters(
        &self,
        guild: &str,
        channel: &str,
        id: &str,
        answer: u64,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Reactor>> {
        let users = self.api.voters(channel, id, answer, after, limit).await?;
        Ok(self.people(guild, &users).await)
    }

    /// Votes for `answers` of a message's poll; none takes the vote back.
    pub async fn vote(&self, channel: &str, id: &str, answers: &[u64]) -> Result<()> {
        self.api.vote(channel, id, answers).await
    }

    /// Uses a bot's message component or submits its form in this gateway
    /// session, as the person just did. Discord takes the request at once
    /// and tells the app's answer over the gateway, as
    /// [`Live::InteractionSuccess`], [`Live::InteractionFailure`] or
    /// [`Live::InteractionModal`]; this waits for it, up to
    /// [`interactions::UNANSWERED`], and says whether it came. It is never
    /// sent again.
    pub async fn interact(&self, interaction: &interactions::Interaction) -> Result<bool> {
        self.interact_with_files(interaction, Vec::new()).await
    }

    /// Runs an app's command as the person just sent it, with the paths
    /// to its files, in the order its `files` names them, uploaded first
    /// as Discord's client does. Like [`Self::interact`], this waits for
    /// the app's answer; the answer's message then comes as any other,
    /// naming the [`Live::InteractionCreated`] id in its
    /// `interaction_metadata`.
    pub async fn run_command(
        &self,
        run: interactions::CommandUse,
        files: Vec<PathBuf>,
    ) -> Result<bool> {
        if files.len() != run.files.len() {
            bail!("Icebreak lost a file of this command. Choose it again.");
        }
        let files = run.files.iter().cloned().zip(files).collect();
        self.interact_with_files(&interactions::Interaction::Command(run), files)
            .await
    }

    /// Submits a bot's form as the person just did, with the paths to
    /// the files its file uploads carry, in the order its `files` names
    /// them, uploaded first. Like [`Self::interact`], this waits for the
    /// app's answer.
    pub async fn submit_form(
        &self,
        form: &interactions::Interaction,
        files: Vec<PathBuf>,
    ) -> Result<bool> {
        let interactions::Interaction::Modal { files: names, .. } = form else {
            bail!("Only a form carries files.");
        };
        if files.len() != names.len() {
            bail!("Icebreak lost a file of this form. Choose it again.");
        }
        let files = names.iter().cloned().zip(files).collect();
        self.interact_with_files(form, files).await
    }
}
