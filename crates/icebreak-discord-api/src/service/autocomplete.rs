use super::*;

impl Discord {
    /// Asks an app for its choices for the option being typed: at once, or
    /// within [`interactions::AUTOCOMPLETE_PAUSE`] of another, once typing
    /// pauses that long, as Discord's client. Only the newest is answered:
    /// this gives `None` for one a newer one replaced, before or after it
    /// was sent, and for one Discord said nothing more of within
    /// [`interactions::UNANSWERED`]. It is never sent again.
    pub async fn autocomplete(&self, run: interactions::CommandUse) -> Result<Option<Value>> {
        let (turn, at_once) = self.autocompletes.start(std::time::Instant::now());
        if !at_once {
            while let Some(due) = self.autocompletes.due()
                && due > std::time::Instant::now()
            {
                tokio::time::sleep_until(due.into()).await;
                if !self.autocompletes.newest(turn) {
                    return Ok(None);
                }
            }
            self.autocompletes.went(turn);
        }
        let session = self.session().await?;
        let mut live = self.live.subscribe();
        let interaction = interactions::Interaction::Autocomplete(run);
        self.api
            .interact(&interaction.body(&session, &[]), false)
            .await?;
        let nonce = interaction.nonce();
        let answered = async {
            loop {
                match live.recv().await {
                    Ok(Live::AutocompleteChoices {
                        nonce: answered,
                        choices,
                    }) if answered == nonce => return Ok(choices),
                    Ok(Live::InteractionFailure {
                        nonce: answered,
                        reason,
                    }) if answered == nonce => {
                        return Err(anyhow!(interactions::failure_reason(reason)));
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => {
                        std::future::pending::<()>().await;
                    }
                }
            }
        };
        let Ok(choices) = tokio::time::timeout(interactions::UNANSWERED, answered).await else {
            return Ok(None);
        };
        let choices = choices?;
        Ok(self.autocompletes.newest(turn).then_some(choices))
    }

    /// This gateway session's id, which an interaction names.
    pub(super) async fn session(&self) -> Result<String> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::Session(reply))
            .map_err(|_| anyhow!("Discord isn't connected. Restart Icebreak and try again."))?;
        answer
            .await
            .ok()
            .flatten()
            .context("Discord isn't connected yet. Try again in a moment.")
    }

    pub(super) async fn interact_with_files(
        &self,
        interaction: &interactions::Interaction,
        files: Vec<(String, PathBuf)>,
    ) -> Result<bool> {
        let session = self.session().await?;
        let uploads = self
            .upload_paths(interaction.channel(), files.into_iter().map(Into::into))
            .await?;
        // Listening before sending, so an answer that comes first is heard.
        let mut live = self.live.subscribe();
        let body = interaction.body(&session, &uploads);
        let sent = self
            .api
            .interact(&body, interaction.again_when_limited())
            .await;
        if sent.is_err() {
            self.discard(&uploads).await;
        }
        sent?;
        let nonce = interaction.nonce();
        let answered = async {
            loop {
                match live.recv().await {
                    Ok(
                        Live::InteractionSuccess { nonce: answered }
                        | Live::InteractionFailure {
                            nonce: answered, ..
                        },
                    ) if answered == nonce => return,
                    Ok(Live::InteractionModal(form) | Live::InteractionPage(form))
                        if form["nonce"] == nonce =>
                    {
                        return;
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => std::future::pending::<()>().await,
                }
            }
        };
        Ok(tokio::time::timeout(interactions::UNANSWERED, answered)
            .await
            .is_ok())
    }

    /// Closes this account's poll now.
    pub async fn end_poll(&self, channel: &str, id: &str) -> Result<()> {
        self.api.end_poll(channel, id).await
    }

    /// Users as a list of people shows them, by their names in `guild`. In
    /// a server, the nicknames and avatars of those not known there are
    /// asked for first, waiting a while for them.
    pub(super) async fn people(&self, guild: &str, users: &[serde_json::Value]) -> Vec<Reactor> {
        let in_server = server(guild);
        let unknown: Vec<String> = {
            let mut names = self.write_names();
            for user in users {
                names.learn_user(user);
            }
            users
                .iter()
                .filter_map(|user| user["id"].as_str())
                .filter(|user| in_server.is_some_and(|guild| !names.knows_member(guild, user)))
                .map(str::to_owned)
                .collect()
        };
        if !unknown.is_empty() {
            let (reply, arrived) = oneshot::channel();
            let _ = self.requests.send(Request::Members {
                guild: guild.into(),
                users: unknown,
                reply: Some(reply),
            });
            let _ = tokio::time::timeout(SEARCH_TIMEOUT, arrived).await;
        }
        let me = self.snapshots.borrow().user_id.clone();
        let names = self.read_names();
        users
            .iter()
            .filter_map(|user| {
                let id = user["id"].as_str()?;
                let username = names.username(id).unwrap_or_default().to_owned();
                Some(Reactor {
                    id: id.to_owned(),
                    name: in_server
                        .and_then(|guild| names.name(guild, id))
                        .or_else(|| names.user_name(id))
                        .map_or_else(|| username.clone(), str::to_owned),
                    username,
                    avatar: names.avatar(in_server, id),
                    me: me.as_deref() == Some(id),
                })
            })
            .collect()
    }

    /// A channel's newest `limit` messages, oldest first, to peek at: a
    /// server's channel, or with [`PRIVATE`] a DM. It reads nothing, and
    /// keeps nothing of them but their authors' names.
    pub async fn peek(&self, guild: &str, channel: &str, limit: usize) -> Result<Vec<Message>> {
        let values = self.api.newest(channel, limit).await?;
        let mut messages = self.learn_authors(guild, &values).await;
        messages.sort_by_key(Message::order);
        Ok(messages)
    }

    /// A channel's unread messages for the inbox, oldest first: the oldest
    /// `limit` after the message `after` (the last one read), or its newest
    /// `limit` without one; and whether more are unread than those. A
    /// server's channel, or with [`PRIVATE`] a DM. It reads nothing, and
    /// keeps nothing of them but their authors' names.
    pub async fn unreads(
        &self,
        guild: &str,
        channel: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<Message>, bool)> {
        // One more than shown says whether there are more.
        let values = match after {
            Some(after) => self.api.after(channel, after, limit + 1).await?,
            None => self.api.newest(channel, limit + 1).await?,
        };
        let more = values.len() > limit;
        let mut messages = self.learn_authors(guild, &values).await;
        messages.sort_by_key(Message::order);
        if more {
            if after.is_some() {
                messages.truncate(limit);
            } else {
                messages.remove(0);
            }
        }
        Ok((messages, more))
    }

    /// A channel's pinned messages, the latest pinned first: a server's
    /// channel, or with [`PRIVATE`] a DM.
    pub async fn pins(&self, guild: &str, channel: &str) -> Result<Vec<Message>> {
        let values = self.api.pins(channel).await?;
        Ok(self.learn_authors(guild, &values).await)
    }

    /// This account's recent mentions, the newest first: the messages that
    /// called on it in the past week, up to [`api::MENTIONS_PAGE`], counting
    /// @everyone and role mentions as `everyone` and `roles` say, and only
    /// those in `guild` with one; Discord's Mentions inbox. Each author is
    /// learned in the server of their message, so names, avatars and
    /// colours show there.
    pub async fn recent_mentions(
        &self,
        everyone: bool,
        roles: bool,
        guild: Option<&str>,
    ) -> Result<Vec<Message>> {
        let values = self.api.recent_mentions(everyone, roles, guild).await?;
        // A page comes from many servers, or from DMs: ask each server for
        // its authors' profiles, all at once, then wait for them.
        let mut by_guild: HashMap<String, Vec<Value>> = HashMap::new();
        for value in values {
            let guild = value["guild_id"].as_str().unwrap_or(PRIVATE).to_owned();
            by_guild.entry(guild).or_default().push(value);
        }
        let mut messages = Vec::new();
        let mut waits = Vec::new();
        for (guild, values) in by_guild {
            let (found, arrived) = self.learn(&guild, &values, true);
            messages.extend(found);
            waits.extend(arrived);
        }
        for arrived in waits {
            let _ = tokio::time::timeout(SEARCH_TIMEOUT, arrived).await;
        }
        // Discord lists them newest first; every page does, wherever it's from.
        messages.sort_by_key(|message| std::cmp::Reverse(message.order()));
        Ok(messages)
    }

    /// A page of the messages a search finds, in `sort`'s order, from the
    /// `offset`th: in the DM `channel` with [`PRIVATE`], or across a
    /// server. `text` is what the search box took, filters and all, read as
    /// [`search::Query`] reads it. Discord indexes a DM or a server the
    /// first time it's searched and answers that it is, after which this
    /// calls `indexing` and asks again, as often and as long as Discord's
    /// client does.
    pub async fn search(
        &self,
        guild: &str,
        channel: Option<&str>,
        text: &str,
        sort: search::Sort,
        offset: u32,
        indexing: &(dyn Fn() + Send + Sync),
    ) -> Result<Searched> {
        let in_server = server(guild);
        let channel = match (in_server, channel) {
            (Some(_), _) => "",
            (None, Some(channel)) => channel,
            (None, None) => bail!("Icebreak can't tell which DM to search."),
        };
        let params = self.search_query(guild, text).await.params();
        if params.is_empty() {
            bail!("Type something to search for.");
        }
        let words = params
            .iter()
            .find(|(name, _)| *name == "content")
            .map(|(_, words)| words.clone())
            .unwrap_or_default();
        let mut attempts = 0;
        loop {
            let answer = self
                .api
                .search(in_server, channel, &params, sort, offset, attempts)
                .await?;
            let mut answer = match answer {
                crate::api::Searched::Page(answer) => answer,
                crate::api::Searched::Indexing(seconds) => {
                    attempts += 1;
                    if attempts > SEARCH_ATTEMPTS {
                        return Ok(Searched::Indexing);
                    }
                    indexing();
                    let wait = seconds
                        .filter(|seconds| *seconds > 0)
                        .map_or(SEARCH_RETRY, Duration::from_secs);
                    tokio::time::sleep(wait.min(SEARCH_RETRY_MOST)).await;
                    continue;
                }
            };
            let threads = answer["threads"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|thread| {
                    Some((
                        thread["id"].as_str()?.to_owned(),
                        thread["name"].as_str()?.to_owned(),
                        thread["parent_id"].as_str().map(str::to_owned),
                    ))
                })
                .collect();
            let serde_json::Value::Array(pages) = answer["messages"].take() else {
                bail!("could not understand Discord's answer");
            };
            // Each result came with the messages around it, which Discord
            // no longer sends; the first is the one found.
            let values: Vec<_> = pages
                .into_iter()
                .filter_map(|mut page| page.get_mut(0).map(serde_json::Value::take))
                .collect();
            return Ok(Searched::Found(Found {
                total: answer["total_results"].as_u64().unwrap_or_default() as u32,
                indexing_older: answer["doing_deep_historical_index"]
                    .as_bool()
                    .unwrap_or_default(),
                words,
                threads,
                messages: self.learn_authors(guild, &values).await,
            }));
        }
    }

    /// Reads a search's text against what Icebreak knows here, as Discord's
    /// box checks it: a server's channels and threads by name, and people
    /// by username, those Icebreak doesn't know looked for among the
    /// server's members.
    pub(super) async fn search_query(&self, guild: &str, text: &str) -> search::Query {
        let in_server = server(guild);
        let channels = in_server
            .and_then(|guild| {
                let snapshot = self.snapshots.borrow();
                let server = snapshot.servers.iter().find(|server| server.id == guild)?;
                let channels = server
                    .text_channels
                    .iter()
                    .chain(&server.voice_channels)
                    .chain(server.threads.iter());
                Some(
                    channels
                        .map(|channel| (channel.name.clone(), channel.id.clone()))
                        .collect(),
                )
            })
            .unwrap_or_default();
        let mut lookup = Lookup {
            server: in_server.is_some(),
            channels,
            me: self.snapshots.borrow().user_id.clone(),
            people: None,
            asked: std::cell::RefCell::new(Vec::new()),
        };
        let now = chrono::Local::now();
        search::Query::parse(text, &lookup, &now);
        let mut people = HashMap::new();
        for who in lookup.asked.take() {
            let user = self.person_called(guild, &who).await;
            people.insert(who, user);
        }
        lookup.people = Some(people);
        search::Query::parse(text, &lookup, &now)
    }

    /// The user a search's `from:` or `mentions:` names by username: one
    /// Icebreak knows, or in a server, a member Discord finds by it.
    pub(super) async fn person_called(&self, guild: &str, who: &search::Who) -> Option<String> {
        let name = match who {
            search::Who::Username(name) | search::Who::Tag(name, _) => name,
            search::Who::Me => return self.snapshots.borrow().user_id.clone(),
            search::Who::Id(id) => return Some(id.clone()),
        };
        if let Some(user) = self.read_names().user_called(name) {
            return Some(user);
        }
        let found = self.search_members(server(guild)?, name).await.ok()?;
        let names = self.read_names();
        found.into_iter().find(|user| {
            names
                .username(user)
                .is_some_and(|known| known.eq_ignore_ascii_case(name))
        })
    }

    /// Fetches public discoverable servers for Server Discovery.
    pub async fn discover_servers(
        &self,
        category: Option<u32>,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<crate::api::DiscoveryPage> {
        self.api
            .discoverable_guilds(category, query, limit, offset)
            .await
    }

    /// Creates a new Discord server and returns its guild id.
    pub async fn create_server(&self, name: &str, icon: Option<&str>) -> Result<String> {
        self.api.create_guild(name, icon).await
    }

    /// Makes a group DM with `users`; returns its channel id. The DM list
    /// has it once Discord's CHANNEL_CREATE arrives.
    pub async fn create_group(&self, users: &[String]) -> Result<String> {
        self.api.create_group(users).await
    }

    /// Adds `users` to a group DM, one at a time, as Discord's client does.
    pub async fn add_to_group(&self, channel: &str, users: &[String]) -> Result<()> {
        for user in users {
            self.api.add_recipient(channel, user).await?;
        }
        Ok(())
    }

    /// Renames a group DM and/or changes its icon (`None` leaves a field
    /// unchanged; `Some("")` clears the custom name; `Some(None)` removes the
    /// custom icon).
    pub async fn edit_group_dm(
        &self,
        channel: &str,
        name: Option<&str>,
        icon: Option<Option<&str>>,
    ) -> Result<()> {
        let mut body = serde_json::Map::new();
        if let Some(name) = name {
            body.insert("name".into(), serde_json::Value::String(name.to_owned()));
        }
        if let Some(icon) = icon {
            body.insert(
                "icon".into(),
                match icon {
                    Some(data_uri) => serde_json::Value::String(data_uri.to_owned()),
                    None => serde_json::Value::Null,
                },
            );
        }
        if body.is_empty() {
            return Ok(());
        }
        self.api
            .edit_channel(channel, &serde_json::Value::Object(body))
            .await
    }

    /// Removes `user` from a group DM owned by this account.
    pub async fn remove_from_group(&self, channel: &str, user: &str) -> Result<()> {
        self.api.remove_recipient(channel, user).await
    }

    /// Transfers ownership of a group DM to `owner`.
    pub async fn transfer_group_ownership(&self, channel: &str, owner: &str) -> Result<()> {
        self.api
            .edit_channel(channel, &serde_json::json!({ "owner": owner }))
            .await
    }
}
