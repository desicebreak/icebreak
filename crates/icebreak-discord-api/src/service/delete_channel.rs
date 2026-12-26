use super::*;

impl Discord {
    /// Deletes a server's channel or category for good.
    pub async fn delete_channel(&self, channel: &str) -> Result<()> {
        self.api.delete_channel(channel).await
    }

    /// Sets these overwrites on a channel or category, one request each,
    /// one after another, as Channel Permissions saves them; the first
    /// Discord refuses stops the rest.
    pub async fn put_overwrites(
        &self,
        channel: &str,
        overwrites: &[ready::Overwrite],
    ) -> Result<()> {
        for overwrite in overwrites {
            self.api
                .put_overwrite(channel, &overwrite.id, &overwrite_body(overwrite))
                .await?;
        }
        Ok(())
    }

    /// Takes a role's or member's overwrite off a channel or category.
    pub async fn delete_overwrite(&self, channel: &str, id: &str) -> Result<()> {
        self.api.delete_overwrite(channel, id).await
    }

    /// Gives a channel exactly these overwrites, its category's, as Sync
    /// Now does.
    pub async fn sync_overwrites(
        &self,
        channel: &str,
        overwrites: &[ready::Overwrite],
    ) -> Result<()> {
        let overwrites: Vec<Value> = overwrites.iter().map(overwrite_body).collect();
        self.api
            .edit_channel(channel, &json!({"permission_overwrites": overwrites}))
            .await
    }

    /// Learns of a thread of a server, by id, to open in place of the
    /// channel on screen, or `beside` it: snapshots list it while it's on
    /// screen, as Discord tells a user account only of the threads it
    /// joined. One the server's snapshot or an open list of threads has
    /// opens from that; Icebreak asks Discord for the rest.
    /// `listed` is what [`Self::listed_thread`] gave for it.
    pub async fn open_thread(
        &self,
        guild: &str,
        thread: &str,
        listed: Option<Value>,
        beside: bool,
    ) -> Result<()> {
        let known = self
            .snapshots
            .borrow()
            .servers
            .iter()
            .find(|server| server.id == guild)
            .is_some_and(|server| server.threads.iter().any(|known| known.id == thread));
        let value = match (known, listed) {
            (true, _) => None,
            (false, Some(value)) => Some(value),
            (false, None) => Some(self.api.channel(thread).await?),
        };
        if let Some(value) = &value
            && (!ready::is_thread(value) || value["guild_id"] != guild)
        {
            bail!("That isn't a thread of this server.");
        }
        let _ = self.requests.send(Request::OpenThread {
            guild: guild.into(),
            id: thread.into(),
            thread: value,
            beside,
        });
        Ok(())
    }

    /// A page of a server channel's threads, as its list of threads shows
    /// them: the archived ones, [`api::THREAD_PAGE`] from the `offset`th,
    /// those with the newest messages first; or with a `name`, the active
    /// and archived ones Discord finds by it. In a forum, `tags` keeps the
    /// posts with some of them, or all with `match_all`. Their owners' names
    /// are learnt, waiting a while for them. Discord indexes a channel the
    /// first time it's searched, and asks to be asked again until it has.
    pub async fn threads(
        &self,
        guild: &str,
        channel: &str,
        name: Option<&str>,
        tags: &[String],
        match_all: bool,
        offset: u32,
    ) -> Result<ThreadPage> {
        let mut waited = Duration::ZERO;
        loop {
            let answer = self
                .api
                .search_threads(channel, name, tags, match_all, offset)
                .await?;
            if let Some(found) = answer["threads"].as_array() {
                return Ok(self.thread_page(guild, &answer, found).await);
            }
            if answer["code"].as_u64() != Some(INDEX_NOT_READY) {
                bail!("could not understand Discord's answer");
            }
            let Some(wait) = index_wait(&answer, &mut waited) else {
                break;
            };
            tokio::time::sleep(wait).await;
        }
        Err(anyhow!(
            "Discord is still getting these threads ready to search. Try again in a moment."
        ))
    }

    pub(super) async fn thread_page(
        &self,
        guild: &str,
        answer: &Value,
        found: &[Value],
    ) -> ThreadPage {
        let threads = self.listed_page(guild, answer, found);
        // A forum's posts come with their first messages.
        let forum = {
            let snapshot = self.snapshots.borrow();
            let parent = threads.first().and_then(|thread| thread.parent.as_deref());
            snapshot
                .servers
                .iter()
                .find(|server| server.id == guild)
                .and_then(|server| server.channel(parent?))
                .is_some_and(|parent| parent.forum.is_some())
        };
        let starters = match forum {
            true => {
                let first = answer["first_messages"].as_array();
                let posts = threads.iter().map(|thread| {
                    let message = first
                        .into_iter()
                        .flatten()
                        .find(|message| message["channel_id"].as_str() == Some(thread.id.as_str()));
                    (thread.id.as_str(), message)
                });
                self.starters(guild, posts)
            }
            false => vec![],
        };
        let people = threads
            .iter()
            .filter_map(|thread| thread.thread.as_ref()?.owner.as_deref())
            .chain(
                starters
                    .iter()
                    .filter_map(|(_, starter)| Some(starter.as_ref()?.author.as_str())),
            );
        self.ask_members(guild, people).await;
        ThreadPage {
            threads,
            more: answer["has_more"].as_bool().unwrap_or(false),
            starters,
        }
    }

    /// The first messages of a forum's posts, by id, at most
    /// [`api::POSTS_PER_ASK`] of them, as their cards show them; the names
    /// of those who wrote them come first, if they come soon.
    pub async fn posts(&self, guild: &str, forum: &str, posts: &[&str]) -> Result<Starters> {
        let posts = &posts[..posts.len().min(api::POSTS_PER_ASK)];
        let answer = self.api.post_data(forum, posts).await?;
        let Some(found) = answer["threads"].as_object() else {
            bail!("could not understand Discord's answer");
        };
        {
            let mut names = self.write_names();
            for data in found.values() {
                if data["owner"].is_object() {
                    names.learn_member(guild, &data["owner"]);
                }
            }
        }
        let starters = self.starters(
            guild,
            posts.iter().map(|post| {
                let message =
                    Some(&found[*post]["first_message"]).filter(|first| first.is_object());
                (*post, message)
            }),
        );
        let authors = starters
            .iter()
            .filter_map(|(_, starter)| Some(starter.as_ref()?.author.as_str()));
        self.ask_members(guild, authors).await;
        Ok(starters)
    }

    /// Posts' first messages as their cards show them, learning their
    /// authors' names.
    pub(super) fn starters<'a>(
        &self,
        guild: &str,
        posts: impl Iterator<Item = (&'a str, Option<&'a Value>)>,
    ) -> Starters {
        let mut names = self.write_names();
        posts
            .map(|(post, message)| {
                let starter = message.and_then(|message| {
                    names.learn_message(Some(guild), message);
                    forum::Starter::of(message)
                });
                (post.to_owned(), starter)
            })
            .collect()
    }

    /// The Activity panel's feed, asked from where the last answer left off.
    pub async fn activity_feed(&self) -> Result<activity_feed::Feed> {
        let token = self.lock_feed_place().token.clone();
        let value = self.api.activity_feed(token.as_deref()).await?;
        let feed = activity_feed::parse(&value);
        *self.lock_feed_place() = FeedPlace {
            token: feed.refresh_token.clone(),
            stale_after_ms: feed.stale_after_ms,
        };
        Ok(feed)
    }

    /// How long to wait before asking again once Discord says the feed went
    /// stale: as it says then, else as the feed said.
    pub fn activity_feed_stale_wait(&self, refresh_after_ms: Option<u64>) -> Duration {
        Duration::from_millis(
            refresh_after_ms
                .or(self.lock_feed_place().stale_after_ms)
                .unwrap_or(0),
        )
    }

    /// Who of `users` a channel's Activity panel may show, with the name and
    /// picture it shows them by: those in its server who can see it, as
    /// Discord's client filters its feed. None for a server that doesn't
    /// show the panel.
    pub async fn activity_people(
        &self,
        guild: &str,
        channel: &str,
        users: &[Arc<str>],
    ) -> Vec<activity_feed::Person> {
        let shown = {
            let snapshot = self.snapshots.borrow();
            snapshot
                .servers
                .iter()
                .find(|server| server.id == guild)
                .is_some_and(|server| {
                    activity_feed::shown_in(server.activity_feed, server.member_count)
                })
        };
        if !shown {
            return Vec::new();
        }
        self.ask_members(guild, users.iter().map(|user| &**user))
            .await;
        let snapshot = self.snapshots.borrow().clone();
        let Some(server) = snapshot.servers.iter().find(|server| server.id == guild) else {
            return Vec::new();
        };
        let Some(open) = server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .find(|found| found.id == channel)
        else {
            return Vec::new();
        };
        let names = self.read_names();
        users
            .iter()
            .filter(|user| names.knows_member(guild, user))
            .filter(|user| {
                server.channel_permissions(open, user, names.roles(guild, user))
                    & ready::permission::VIEW_CHANNEL
                    != 0
            })
            .filter_map(|user| {
                Some(activity_feed::Person {
                    id: user.clone(),
                    name: names.name(guild, user)?.into(),
                    avatar: names.avatar(Some(guild), user).into(),
                })
            })
            .collect()
    }

    /// Learns the names of these members of a server, asking the gateway
    /// for those Icebreak doesn't know yet.
    pub async fn learn_members(&self, guild: &str, users: &[String]) {
        self.ask_members(guild, users.iter().map(String::as_str))
            .await;
    }

    /// Asks Discord for the server profiles of those of `people` Icebreak
    /// doesn't know there, waiting a while for them.
    pub(super) async fn ask_members<'a>(&self, guild: &str, people: impl Iterator<Item = &'a str>) {
        let unknown: HashSet<String> = {
            let names = self.read_names();
            people
                .filter(|person| !names.knows_member(guild, person))
                .map(str::to_owned)
                .collect()
        };
        if unknown.is_empty() {
            return;
        }
        let (reply, arrived) = oneshot::channel();
        let (asked, started) = (unknown.len(), std::time::Instant::now());
        let _ = self.requests.send(Request::Members {
            guild: guild.into(),
            users: unknown.into_iter().collect(),
            reply: Some(reply),
        });
        let answer = tokio::time::timeout(SEARCH_TIMEOUT, arrived).await;
        tracing::debug!(
            asked,
            found = ?answer.map(|found| found.map_or(0, |found| found.len())),
            ms = started.elapsed().as_millis(),
            "asked Discord for members"
        );
    }

    /// The threads of a page Discord gave, this account's thread members
    /// in them and its access set, without those it may not see; kept to
    /// open from while the list is open.
    pub(super) fn listed_page(
        &self,
        guild: &str,
        answer: &Value,
        found: &[Value],
    ) -> Vec<ready::Channel> {
        let snapshot = self.snapshots.borrow().clone();
        let server = snapshot.servers.iter().find(|server| server.id == guild);
        let me = snapshot.user_id.as_deref().unwrap_or_default();
        let members = answer["members"].as_array();
        let mut threads = Vec::with_capacity(found.len());
        let mut listed = self.lock_listed();
        for value in found {
            let Some(mut thread) = ready::parse_thread(value) else {
                continue;
            };
            if let Some(member) = members
                .into_iter()
                .flatten()
                .find(|member| member["id"].as_str() == Some(thread.id.as_str()))
                && let Some(details) = thread.thread.as_deref_mut()
            {
                details.join(member);
            }
            if let Some(server) = server
                && server.access(&thread, me, &server.marks.roles) == ready::Access::Hidden
            {
                continue;
            }
            listed.insert(thread.id.clone(), value.clone());
            threads.push(thread);
        }
        threads
    }

    /// Starts a thread in a server's text or announcement channel, from
    /// one of its messages or from none, as Discord's client does: a
    /// private one, an announcement thread in an announcement channel, else
    /// a public one, archiving after the channel's default quiet, or three
    /// days. `location` is where in the client it started, such as
    /// "Message". Returns the thread's id; it lists once Discord's
    /// THREAD_CREATE and THREAD_MEMBERS_UPDATE come.
    pub async fn start_thread(
        &self,
        guild: &str,
        channel: &str,
        message: Option<&str>,
        name: &str,
        private: bool,
        location: &str,
    ) -> Result<String> {
        let (announcement, archive_after) = {
            let snapshot = self.snapshots.borrow();
            let parent = snapshot
                .servers
                .iter()
                .find(|server| server.id == guild)
                .and_then(|server| server.channel(channel))
                .ok_or_else(|| anyhow!("Icebreak doesn't know that channel."))?;
            (parent.announcement, parent.archive_after)
        };
        let kind = match (private, announcement) {
            (true, false) => ready::PRIVATE_THREAD,
            (true, true) => bail!("An announcement channel has no private threads."),
            (false, true) => ready::ANNOUNCEMENT_THREAD,
            (false, false) => ready::PUBLIC_THREAD,
        };
        let body = json!({
            "name": name,
            "type": kind,
            "auto_archive_duration": match archive_after {
                0 => DEFAULT_ARCHIVE,
                minutes => minutes,
            },
            "location": location,
        });
        let thread = self.api.create_thread(channel, message, &body).await?;
        thread["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// A thread an open list of threads found, by id, as Discord gave it,
    /// to open with [`Self::open_thread`]; ask before the list closes.
    pub fn listed_thread(&self, thread: &str) -> Option<Value> {
        self.lock_listed().get(thread).cloned()
    }

    /// Forgets the threads a list of threads found, as it closes.
    pub fn forget_listed_threads(&self) {
        let mut listed = self.lock_listed();
        listed.clear();
        listed.shrink_to_fit();
    }

    pub(super) fn lock_listed(&self) -> std::sync::MutexGuard<'_, HashMap<String, Value>> {
        self.listed_threads
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Shows a thread of a server beside the channel on screen, or with
    /// none, stops; snapshots list it meanwhile.
    pub fn beside(&self, guild: &str, thread: Option<&str>) {
        let _ = self.requests.send(Request::Beside {
            guild: guild.into(),
            thread: thread.map(str::to_owned),
        });
    }

    /// Joins a thread, or leaves it with `join` false; `location` is the
    /// menu it was chosen from, as Discord's client names it, such as
    /// "Context Menu". Snapshots show it once Discord's
    /// THREAD_MEMBERS_UPDATE comes; one left stays open, as in Discord's
    /// client.
    pub async fn join_thread(&self, thread: &str, join: bool, location: &str) -> Result<()> {
        self.api.thread_member(thread, join, location).await
    }

    /// Leaves a server this account doesn't own. Snapshots drop it once its
    /// GUILD_DELETE comes.
    pub async fn leave_server(&self, guild: &str) -> Result<()> {
        self.api.leave_guild(guild).await
    }

    /// Leaves a group DM, `silent`ly or not; see [`Api::leave_group`].
    /// Snapshots drop it once its CHANNEL_DELETE comes.
    pub async fn leave_group(&self, channel: &str, silent: bool) -> Result<()> {
        self.api.leave_group(channel, silent).await
    }

    /// Changes the voice server region of an active private call.
    pub async fn set_call_region(&self, channel: &str, region: &str) -> Result<()> {
        self.api.set_call_region(channel, region).await
    }

    /// Declines a call ringing this account; the call goes on without it.
    pub async fn decline(&self, channel: &str) -> Result<()> {
        let me = self.snapshots.borrow().user_id.clone().unwrap_or_default();
        self.api.stop_ringing(channel, &me).await
    }

    /// Uploads the preview Discord shows of this account's live stream: a
    /// JPEG as a data URI.
    pub async fn stream_preview(&self, stream_key: &str, thumbnail: &str) -> Result<()> {
        self.api.stream_preview(stream_key, thumbnail).await
    }
}
