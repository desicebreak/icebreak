use super::*;

impl Api {
    /// A user's profile, with what they share with this account, and their
    /// profile in `guild`.
    pub async fn profile(&self, user: &str, guild: Option<&str>) -> Result<Value> {
        let mut path = format!(
            "/users/{user}/profile?with_mutual_guilds=true&with_mutual_friends=true&with_mutual_friends_count=false"
        );
        if let Some(guild) = guild {
            let _ = write!(path, "&guild_id={guild}");
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// The feed behind the member list's Activity panel, from where
    /// `refresh_token` left off; see [`icebreak_discord_proto::activity_feed`].
    pub async fn activity_feed(&self, refresh_token: Option<&str>) -> Result<Value> {
        let mut path =
            "/content-inventory/users/@me?for_game_profile=false&feature=inbox".to_owned();
        if let Some(token) = refresh_token {
            let _ = write!(path, "&refresh_token={}", encode(token));
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// A user's levelling badges, with their levels and how far along they
    /// are: `{"badges": [...]}`. The tooltips of a profile's badges show it.
    pub async fn badges(&self, user: &str) -> Result<Value> {
        self.json(self.request(Method::GET, &format!("/users/{user}/badges")))
            .await
    }

    /// What someone's activity carries beyond their presence, by its
    /// session and application (`0` for none, as Discord's client sends),
    /// as the client asks for it when a Rich Presence button whose address
    /// the presence didn't carry is clicked: `{button_urls}`, or none when
    /// Discord answers 204, having none.
    pub async fn activity_metadata(
        &self,
        user: &str,
        session: &str,
        application: &str,
    ) -> Result<Option<Value>> {
        let path = format!(
            "/users/{user}/sessions/{}/activities/{}/metadata",
            encode(session),
            encode(application)
        );
        let response = self.execute(self.request(Method::GET, &path)).await?;
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        read_json(response, JSON_LIMIT).await.map(Some)
    }

    /// A shop product, such as the profile effect of a SKU, as the client
    /// fetches it to show the effect.
    pub async fn collectibles_product(&self, sku: &str) -> Result<Value> {
        self.json(self.request(Method::GET, &format!("/collectibles-products/{sku}")))
            .await
    }

    /// What someone did lately, as the client fetches it for their profile's
    /// Activity tab: `{entries: [{content_type, extra, ...}]}`.
    pub async fn outbox(&self, user: &str) -> Result<Value> {
        let path = format!("/content-inventory/users/{user}/outbox");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Games by their ids, at most [`icebreak_discord_proto::widgets::GAMES_AT_ONCE`], as the
    /// client fetches them for a profile's widgets: `[{id, name, media: {icon,
    /// cover}, ...}]`, without those Discord doesn't know.
    pub async fn games(&self, ids: &[&str]) -> Result<Value> {
        let query: Vec<_> = ids.iter().map(|id| format!("game_ids={id}")).collect();
        let path = format!("/games?{}", query.join("&"));
        self.json(self.request(Method::GET, &path)).await
    }

    /// What the apps someone linked keep of them, which a game's widget
    /// shows: `{identities: [{application_id, profile: {data}}]}`.
    pub async fn application_identities(&self, user: &str) -> Result<Value> {
        let path = format!("/users/{user}/application-identities?with_profiles=true");
        self.json(self.request(Method::GET, &path)).await
    }

    /// The layouts an app published for its widget: `[{status, surfaces,
    /// resolved_assets}]`.
    pub async fn widget_configs(&self, application: &str) -> Result<Value> {
        let path = format!("/applications/{application}/widget-configs");
        self.json(self.request(Method::GET, &path)).await
    }

    /// A wishlist, its owner's or anyone's, as the client fetches it for a
    /// profile: `{id, user_id, wishlist_items: [{sku_id, sku_name, sku, ...}]}`.
    pub async fn wishlist(&self, id: &str) -> Result<Value> {
        let path = format!("/wishlists/{id}?source=user_profile");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Applications' public objects, with their names and icons, as the
    /// client fetches them for activities: `[{id, name, icon, ...}]`.
    pub async fn public_applications(&self, ids: &[&str]) -> Result<Value> {
        let query: Vec<_> = ids
            .iter()
            .map(|id| format!("application_ids={id}"))
            .collect();
        let path = format!("/applications/public?{}", query.join("&"));
        self.json(self.request(Method::GET, &path)).await
    }

    /// The apps' commands under `resource`, `guilds/{id}`, `channels/{id}`
    /// or `users/@me`: `{applications, application_commands, version}`, or
    /// None while Discord is still building it and answers 202, as its
    /// client then asks again a while later. See [`crate::commands`].
    pub async fn command_index(&self, resource: &str) -> Result<Option<Value>> {
        let path = format!("/{resource}/application-command-index");
        let response = self.execute(self.request(Method::GET, &path)).await?;
        if response.status() == StatusCode::ACCEPTED {
            return Ok(None);
        }
        read_json(response, JSON_LIMIT).await.map(Some)
    }

    /// The message that each of up to 25 message requests is waiting with,
    /// as Discord's requests list shows it: `[{channel_id, message_preview}]`.
    pub async fn request_previews(&self, channels: &[String]) -> Result<Value> {
        let query: Vec<_> = channels
            .iter()
            .map(|channel| format!("channel_ids={channel}"))
            .collect();
        let path = format!(
            "/users/@me/message-requests/supplemental-data?{}",
            query.join("&")
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// Accepts a message request, which makes it an ordinary DM.
    pub async fn accept_request(&self, channel: &str) -> Result<()> {
        let path = format!("/channels/{channel}/recipients/@me");
        // 2 is ACCEPTED.
        let body = json!({"consent_status": 2});
        self.empty(with_json(self.request(Method::PUT, &path), &body))
            .await
    }

    /// Ignores a message request: it leaves this account's DMs, and the
    /// sender isn't told.
    pub async fn ignore_request(&self, channel: &str) -> Result<()> {
        let path = format!("/channels/{channel}/recipients/@me");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Uploads a file to Discord's storage, as the official client does
    /// before sending a message with it.
    pub async fn upload(&self, channel: &str, filename: &str, data: Vec<u8>) -> Result<Upload> {
        self.upload_body(channel, filename, data.len() as u64, data.into())
            .await
    }

    /// Streams a local file, reporting each chunk supplied to the HTTP client.
    pub(crate) async fn upload_file(
        &self,
        channel: &str,
        filename: &str,
        path: &Path,
        expected: Option<u64>,
        progress: impl Fn(u64) + Send + 'static,
    ) -> Result<Upload> {
        let file = tokio::fs::File::open(path)
            .await
            .with_context(|| format!("Icebreak could not open {filename}."))?;
        let size = file.metadata().await?.len();
        if expected.is_some_and(|expected| size != expected) {
            bail!("{filename} changed size. Attach it again to send it.");
        }
        let body = if size == 0 {
            reqwest::Body::from(Vec::new())
        } else {
            reqwest::Body::wrap_stream(futures_util::stream::try_unfold(
                (file, size, progress),
                |(mut file, remaining, progress)| async move {
                    if remaining == 0 {
                        return Ok(None);
                    }
                    let mut chunk = vec![0; remaining.min(64 * 1024) as usize];
                    let read = file.read(&mut chunk).await?;
                    if read == 0 {
                        return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
                    }
                    chunk.truncate(read);
                    progress(read as u64);
                    Ok(Some((chunk, (file, remaining - read as u64, progress))))
                },
            ))
        };
        self.upload_body(channel, filename, size, body).await
    }

    pub(super) async fn upload_body(
        &self,
        channel: &str,
        filename: &str,
        size: u64,
        data: reqwest::Body,
    ) -> Result<Upload> {
        let path = format!("/channels/{channel}/attachments");
        let body = json!({"files": [{
            "id": "0",
            "filename": filename,
            "file_size": size,
            "is_clip": false,
        }]});
        let answer = self
            .json(with_json(self.request(Method::POST, &path), &body))
            .await?;
        let target = &answer["attachments"][0];
        let (Some(url), Some(uploaded_filename)) = (
            target["upload_url"].as_str(),
            target["upload_filename"].as_str(),
        ) else {
            bail!("could not understand Discord's answer");
        };
        // The upload URL is signed, so it takes no login.
        let response = self
            .http
            .put(url)
            .header(header::CONTENT_LENGTH, size)
            .body(data)
            .send()
            .await
            .context("Can't reach Discord's file storage.")?;
        if !response.status().is_success() {
            bail!("Discord's file storage answered {}.", response.status());
        }
        Ok(Upload {
            filename: filename.to_owned(),
            uploaded_filename: uploaded_filename.to_owned(),
            description: None,
        })
    }

    /// Removes an uploaded file that no message used.
    pub async fn discard(&self, upload: &Upload) -> Result<()> {
        let name: Vec<_> = upload.uploaded_filename.split('/').map(encode).collect();
        let path = format!("/attachments/{}", name.join("/"));
        self.empty(self.request(Method::DELETE, &path)).await
    }

    pub async fn edit(&self, channel: &str, message: &str, content: &str) -> Result<Value> {
        let path = format!("/channels/{channel}/messages/{message}");
        let body = json!({"content": content});
        self.json(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// Suppresses all embeds on `message` for everyone in `channel`, keeping
    /// its existing flags (`PATCH /channels/{channel}/messages/{message}`).
    pub async fn suppress_embeds(&self, channel: &str, message: &str, flags: u64) -> Result<Value> {
        let path = format!("/channels/{channel}/messages/{message}");
        let body = json!({"flags": flags | icebreak_discord_proto::message::SUPPRESS_EMBEDS});
        self.json(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// Deletes a message. One Discord no longer has is as good as deleted:
    /// another client, or a moderator, got there first.
    pub async fn delete(&self, channel: &str, message: &str) -> Result<()> {
        let path = format!("/channels/{channel}/messages/{message}");
        match self.empty(self.request(Method::DELETE, &path)).await {
            Err(error)
                if error
                    .downcast_ref::<Refused>()
                    .is_some_and(|refused| refused.0 == StatusCode::NOT_FOUND) =>
            {
                Ok(())
            }
            deleted => deleted,
        }
    }

    /// Marks a channel read up to `message`, as the official client does
    /// when a channel is on screen.
    pub async fn ack(&self, channel: &str, message: &str) -> Result<()> {
        let path = format!("/channels/{channel}/messages/{message}/ack");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        // Days since Discord's epoch.
        let days = (icebreak_discord_proto::message::snowflake_at(now) >> 22) / 86_400_000;
        let body = json!({"token": null, "last_viewed": days});
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
            .map(drop)
    }

    /// Marks a channel unread from the message after `message`, with
    /// `mentions` of those after it calling on this account, as Mark Unread
    /// in Discord's client does: a manual acknowledgement, which Discord
    /// sends back as `MESSAGE_ACK` with `manual`.
    pub async fn ack_manual(&self, channel: &str, message: &str, mentions: u64) -> Result<()> {
        let path = format!("/channels/{channel}/messages/{message}/ack");
        let body = json!({"manual": true, "mention_count": mentions});
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
            .map(drop)
    }

    /// Marks channels read, each up to its message, in one request, as the
    /// official client does for a whole server; at most [`ACK_BULK_LIMIT`].
    pub async fn ack_bulk(&self, reads: &[(String, String)]) -> Result<()> {
        let read_states: Vec<Value> = reads
            .iter()
            .map(|(channel, message)| json!({"channel_id": channel, "message_id": message}))
            .collect();
        let body = json!({"read_states": read_states});
        self.empty(with_json(
            self.request(Method::POST, "/read-states/ack-bulk"),
            &body,
        ))
        .await
    }

    /// Adds or removes this account's reaction; `emoji` is the emoji itself
    /// or `name:id` for a custom one.
    pub async fn react(&self, channel: &str, message: &str, emoji: &str, add: bool) -> Result<()> {
        let path = format!(
            "/channels/{channel}/messages/{message}/reactions/{}/@me?location=Message&type=0",
            encode(emoji)
        );
        let method = if add { Method::PUT } else { Method::DELETE };
        self.empty(self.request(method, &path)).await
    }

    /// Removes `user`'s reaction to a message, which takes Manage Messages
    /// for anyone else's; `emoji` is as [`Self::react`] takes it.
    pub async fn remove_reaction(
        &self,
        channel: &str,
        message: &str,
        emoji: &str,
        user: &str,
    ) -> Result<()> {
        let path = format!(
            "/channels/{channel}/messages/{message}/reactions/{}/0/{user}?location=Message&burst=false",
            encode(emoji)
        );
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Who reacted to a message with `emoji` (itself, or `name:id` for a
    /// custom one), as user objects: up to `limit`, by user id, after the
    /// user `after`. Super reactions aren't among them.
    pub async fn reactors(
        &self,
        channel: &str,
        message: &str,
        emoji: &str,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Value>> {
        let mut path = format!(
            "/channels/{channel}/messages/{message}/reactions/{}?limit={limit}&type=0",
            encode(emoji)
        );
        if let Some(after) = after {
            let _ = write!(path, "&after={after}");
        }
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(users) => Ok(users),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// Votes for `answers` of a message's poll in place of this account's
    /// earlier vote; none takes the vote back.
    pub async fn vote(&self, channel: &str, message: &str, answers: &[u64]) -> Result<()> {
        let path = format!("/channels/{channel}/polls/{message}/answers/@me");
        let body = json!({"answer_ids": answers});
        self.empty(with_json(self.request(Method::PUT, &path), &body))
            .await
    }

    /// Closes this account's poll now. Discord sends the message again,
    /// closed, as a MESSAGE_UPDATE.
    pub async fn end_poll(&self, channel: &str, message: &str) -> Result<()> {
        let path = format!("/channels/{channel}/polls/{message}/expire");
        self.empty(self.request(Method::POST, &path)).await
    }

    /// Who voted for `answer` of a message's poll, as user objects: up to
    /// `limit`, at most 100, by user id, after the user `after`.
    pub async fn voters(
        &self,
        channel: &str,
        message: &str,
        answer: u64,
        after: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Value>> {
        let mut path =
            format!("/channels/{channel}/polls/{message}/answers/{answer}?limit={limit}");
        if let Some(after) = after {
            let _ = write!(path, "&after={after}");
        }
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Object(mut answer) => match answer.remove("users") {
                Some(Value::Array(users)) => Ok(users),
                _ => bail!("could not understand Discord's answer"),
            },
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// Opens the DM with `user`, or finds the one already open; returns its channel id.
    pub async fn open_dm(&self, user: &str) -> Result<String> {
        let body = json!({"recipients": [user]});
        let channel = self
            .json(with_json(
                self.request(Method::POST, "/users/@me/channels"),
                &body,
            ))
            .await?;
        channel["id"]
            .as_str()
            .map(str::to_owned)
            .context("Discord didn't open the DM.")
    }
}
