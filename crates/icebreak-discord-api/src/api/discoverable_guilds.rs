use super::*;

impl Api {
    /// Fetches public discoverable servers, optionally filtered by `category`
    /// and/or `query`.
    pub async fn discoverable_guilds(
        &self,
        category: Option<u32>,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<DiscoveryPage> {
        // Discord's client asks the directory for `categories` and reads
        // `total`, and asks search for `category_id` and reads `total_count`.
        let trimmed = query.trim();
        let search = !trimmed.is_empty();
        let mut path = if search {
            format!(
                "/discoverable-guilds/search?query={}&limit={limit}&offset={offset}",
                encode(trimmed)
            )
        } else {
            format!("/discoverable-guilds?limit={limit}&offset={offset}")
        };
        if let Some(cat) = category.filter(|&cat| cat > 0) {
            use std::fmt::Write as _;
            let key = if search { "category_id" } else { "categories" };
            let _ = write!(path, "&{key}={cat}");
        }
        let body = self.json(self.request(Method::GET, &path)).await?;
        let total = body[if search { "total_count" } else { "total" }]
            .as_u64()
            .unwrap_or(0);
        let cdn = icebreak_discord_proto::ready::cdn();
        let guilds = body["guilds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|guild| {
                let id = guild["id"].as_str()?.to_owned();
                let name = guild["name"].as_str()?.to_owned();
                let description = guild["description"]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let icon = guild["icon"]
                    .as_str()
                    .filter(|hash| !hash.is_empty())
                    .map(|hash| format!("{cdn}/icons/{id}/{hash}.png?size=128"));
                let splash = guild["discovery_splash"]
                    .as_str()
                    .or_else(|| guild["splash"].as_str())
                    .or_else(|| guild["banner"].as_str())
                    .filter(|hash| !hash.is_empty())
                    .map(|hash| {
                        let folder = if guild["discovery_splash"].as_str().is_some() {
                            "discovery-splashes"
                        } else if guild["splash"].as_str().is_some() {
                            "splashes"
                        } else {
                            "banners"
                        };
                        format!("{cdn}/{folder}/{id}/{hash}.png?size=512")
                    });
                let features = guild["features"].as_array();
                let has = |flag: &str| {
                    features.is_some_and(|list| list.iter().any(|v| v.as_str() == Some(flag)))
                };
                Some(DiscoverableGuild {
                    id,
                    name,
                    description,
                    icon,
                    splash,
                    members: guild["approximate_member_count"].as_u64().unwrap_or(0),
                    online: guild["approximate_presence_count"].as_u64().unwrap_or(0),
                    vanity_url: guild["vanity_url_code"]
                        .as_str()
                        .filter(|code| !code.is_empty())
                        .map(str::to_owned),
                    verified: has("VERIFIED"),
                    partnered: has("PARTNERED"),
                })
            })
            .collect();
        Ok(DiscoveryPage { guilds, total })
    }

    /// Creates a new Discord server (`POST /guilds`), returning its guild id.
    pub async fn create_guild(&self, name: &str, icon: Option<&str>) -> Result<String> {
        let body = json!({
            "name": name,
            "icon": icon,
            "channels": [],
            "system_channel_id": null,
            "guild_template_code": "2TffvPucqHkN",
        });
        let created = self
            .json(with_json(self.request(Method::POST, "/guilds"), &body))
            .await?;
        created["id"]
            .as_str()
            .map(str::to_owned)
            .context("Discord didn't return the new server's id.")
    }

    /// Makes a group DM with `recipients`, as adding friends to a one-to-one
    /// DM does, which stays as it was; returns its channel id.
    pub async fn create_group(&self, recipients: &[String]) -> Result<String> {
        let body = json!({"recipients": recipients});
        let channel = self
            .json(with_json(
                self.request(Method::POST, "/users/@me/channels"),
                &body,
            ))
            .await?;
        channel["id"]
            .as_str()
            .map(str::to_owned)
            .context("Discord didn't make the group.")
    }

    /// Adds `user` to a group DM.
    pub async fn add_recipient(&self, channel: &str, user: &str) -> Result<()> {
        let path = format!("/channels/{channel}/recipients/{user}");
        self.empty(with_json(self.request(Method::PUT, &path), &json!({})))
            .await
    }

    /// Removes `user` from a group DM (owner only).
    pub async fn remove_recipient(&self, channel: &str, user: &str) -> Result<()> {
        let path = format!("/channels/{channel}/recipients/{user}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Pins a message to its channel's pinned messages, or unpins it.
    pub async fn pin(&self, channel: &str, message: &str, pinned: bool) -> Result<()> {
        let path = format!("/channels/{channel}/messages/pins/{message}");
        let method = if pinned { Method::PUT } else { Method::DELETE };
        self.empty(self.request(method, &path)).await
    }

    /// A channel's pinned messages, the latest pinned first: up to [`PAGE`].
    pub async fn pins(&self, channel: &str) -> Result<Vec<Value>> {
        let path = format!("/channels/{channel}/messages/pins?limit={PAGE}");
        let mut answer = self.json(self.request(Method::GET, &path)).await?;
        match answer["items"].take() {
            Value::Array(items) => Ok(items
                .into_iter()
                .map(|mut item| item["message"].take())
                .collect()),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// This account's recent mentions, the newest first: the messages that
    /// called on it in the past week, up to [`MENTIONS_PAGE`]; Discord's
    /// Mentions inbox. `everyone` counts @everyone and @here mentions,
    /// `roles` role mentions, and a `guild` keeps to that server's. See
    /// "List Recent Mentions" in <https://docs.discord.food/resources/user>;
    /// Discord's client sends `roles` and `everyone` every time, and
    /// `guild_id` only for one server.
    pub async fn recent_mentions(
        &self,
        everyone: bool,
        roles: bool,
        guild: Option<&str>,
    ) -> Result<Vec<Value>> {
        let mut path =
            format!("/users/@me/mentions?limit={MENTIONS_PAGE}&roles={roles}&everyone={everyone}");
        if let Some(guild) = guild {
            let _ = write!(path, "&guild_id={guild}");
        }
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(items) => Ok(items),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// Discord's answer to a search of messages in `sort`'s order, from the
    /// `offset`th; see [`crate::service::Found`]. With a server, it searches
    /// the server, in the channels `params` names with `channel_id`, or all
    /// of them; without one, the DM `channel`. `params` are the rest of the
    /// query string, such as `content`, `author_id` and `has`, each name
    /// repeated for several values, as Discord's client sends them. After
    /// Discord answered that it's still indexing, `attempts` counts the
    /// answers so far, which the client sends again with each try.
    pub async fn search(
        &self,
        guild: Option<&str>,
        channel: &str,
        params: &[(&str, String)],
        sort: search::Sort,
        offset: u32,
        attempts: u32,
    ) -> Result<Searched> {
        let mut query = String::new();
        for (name, value) in params.iter().chain(&sort.params()) {
            let _ = write!(query, "{name}={}&", encode(value));
        }
        let _ = write!(query, "offset={offset}");
        if attempts > 0 {
            let _ = write!(query, "&attempts={attempts}");
        }
        let path = match guild {
            Some(guild) => format!("/guilds/{guild}/messages/search?{query}"),
            None => format!("/channels/{channel}/messages/search?{query}"),
        };
        let response = self.execute(self.request(Method::GET, &path)).await?;
        if response.status() == StatusCode::ACCEPTED {
            // The client reads whole seconds from the header, as parseInt.
            let seconds = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| {
                    let digits = value.trim().split('.').next()?;
                    digits.parse::<u64>().ok()
                });
            return Ok(Searched::Indexing(seconds));
        }
        read_json(response, JSON_LIMIT).await.map(Searched::Page)
    }

    /// Discord's answer to a search of a channel's threads, as its client's
    /// list of threads and forums ask: the archived ones, the newest message
    /// first, [`THREAD_PAGE`] from the `offset`th; or with a `name`, those of
    /// either kind it matches. A forum's `tags` keep the posts with some of
    /// them, or with all of them when `match_all`.
    pub async fn search_threads(
        &self,
        channel: &str,
        name: Option<&str>,
        tags: &[String],
        match_all: bool,
        offset: u32,
    ) -> Result<Value> {
        let path = search_threads_path(channel, name, tags, match_all, offset);
        self.json(self.request(Method::GET, &path)).await
    }

    /// Starts a thread in `channel`, from its `message` or from none, with
    /// `body` as Discord's client sends it; the thread's channel object.
    /// Discord sends THREAD_CREATE, and adds this account to it.
    pub async fn create_thread(
        &self,
        channel: &str,
        message: Option<&str>,
        body: &Value,
    ) -> Result<Value> {
        let path = match message {
            Some(message) => format!("/channels/{channel}/messages/{message}/threads"),
            None => format!("/channels/{channel}/threads"),
        };
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Posts in a forum, as Discord's client does: a thread named `title`,
    /// archiving after `archive_after` minutes of quiet, with the forum's
    /// tags by id and a first message of `content` and uploaded files. The
    /// post's channel object; Discord sends THREAD_CREATE and the message.
    pub async fn create_post(
        &self,
        forum: &str,
        title: &str,
        archive_after: u16,
        tags: &[String],
        content: &str,
        uploads: &[Upload],
    ) -> Result<Value> {
        let path = format!("/channels/{forum}/threads?use_nested_fields=true");
        self.json(with_json(
            self.request(Method::POST, &path),
            &post_body(title, archive_after, tags, content, uploads),
        ))
        .await
    }

    /// The first and newest messages of a forum's posts, and who started
    /// them, by post: `{"threads": {id: {"first_message", ...}}}`. Discord's
    /// client asks for at most [`POSTS_PER_ASK`] at a time.
    pub async fn post_data(&self, forum: &str, posts: &[&str]) -> Result<Value> {
        let path = format!("/channels/{forum}/post-data");
        let body = serde_json::json!({ "thread_ids": posts });
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Joins a thread, or leaves it with `join` false, as Discord's client
    /// does: a POST to join, though the docs say PUT, and `location` saying
    /// where in the client, such as "Context Menu". Discord answers with
    /// THREAD_MEMBERS_UPDATE.
    pub async fn thread_member(&self, thread: &str, join: bool, location: &str) -> Result<()> {
        let path = format!(
            "/channels/{thread}/thread-members/@me?location={}",
            encode(location)
        );
        let method = if join { Method::POST } else { Method::DELETE };
        self.empty(self.request(method, &path)).await
    }

    /// Shows others that this account is typing in `channel`.
    pub async fn typing(&self, channel: &str) -> Result<()> {
        let path = format!("/channels/{channel}/typing");
        self.empty(self.request(Method::POST, &path)).await
    }

    /// Sends `user` a friend request. `place` is where in Discord's client this
    /// happens, which it tells Discord with each change to a relationship, such
    /// as "User Profile" or "Friends".
    pub async fn add_friend(&self, user: &str, place: &str) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}");
        let request = with_json(self.request(Method::PUT, &path), &json!({}));
        self.empty(request.header("X-Context-Properties", context(place)))
            .await
    }

    /// Accepts the friend request `user` sent this account. Discord wants it
    /// said that a stranger's request is welcome: one from someone with no
    /// friend and no small server in common needs `confirm_stranger_request`,
    /// and is refused with 80013 without it.
    pub async fn accept_friend(&self, user: &str, place: &str) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}");
        let body = json!({ "confirm_stranger_request": true });
        let request = with_json(self.request(Method::PUT, &path), &body);
        self.empty(request.header("X-Context-Properties", context(place)))
            .await
    }

    /// Sends a friend request to whoever has `username`.
    pub async fn add_friend_by_username(&self, username: &str) -> Result<()> {
        let body = json!({"username": username, "discriminator": null});
        let request = with_json(
            self.request(Method::POST, "/users/@me/relationships"),
            &body,
        );
        self.empty(request.header("X-Context-Properties", context("Add Friend")))
            .await
    }

    /// The GIF picker's home: trending terms, each with a GIF, and trending GIFs.
    pub async fn gifs_trending(&self) -> Result<Value> {
        let path = format!(
            "/gifs/trending?media_format={}&locale={}",
            icebreak_discord_proto::gifs::MEDIA_FORMAT,
            icebreak_discord_proto::gifs::LOCALE
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// The GIFs trending now, for the picker's "Trending GIFs".
    pub async fn gifs_trending_gifs(&self) -> Result<Value> {
        let path = format!(
            "/gifs/trending-gifs?media_format={}&locale={}",
            icebreak_discord_proto::gifs::MEDIA_FORMAT,
            icebreak_discord_proto::gifs::LOCALE
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// GIFs for `query`, as many as Discord gives at once.
    pub async fn gifs_search(&self, query: &str) -> Result<Value> {
        let path = format!(
            "/gifs/search?q={}&media_format={}&locale={}",
            encode(query),
            icebreak_discord_proto::gifs::MEDIA_FORMAT,
            icebreak_discord_proto::gifs::LOCALE
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// Terms like `query` to search for instead.
    pub async fn gifs_suggest(&self, query: &str, limit: u32) -> Result<Value> {
        let path = format!(
            "/gifs/suggest?q={}&limit={limit}&locale={}",
            encode(query),
            icebreak_discord_proto::gifs::LOCALE
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// Tells the provider which GIF a search for `query` led to.
    pub async fn gif_select(&self, id: &str, query: &str) -> Result<()> {
        let body = json!({"id": id, "q": query});
        self.empty(with_json(self.request(Method::POST, "/gifs/select"), &body))
            .await
    }

    /// Signs the addresses of files attached to messages again, up to fifty
    /// at once: Discord serves them only signed, and for a while. Each comes
    /// with the address asked for.
    pub async fn refresh_attachments(&self, urls: &[String]) -> Result<Vec<(String, String)>> {
        let body = json!({"attachment_urls": urls});
        let answer = self
            .json(with_json(
                self.request(Method::POST, "/attachments/refresh-urls"),
                &body,
            ))
            .await?;
        let text = |value: &Value| value.as_str().map(str::to_owned);
        Ok(answer["refreshed_urls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|url| Some((text(&url["original"])?, text(&url["refreshed"])?)))
            .collect())
    }

    /// The account's settings, `PreloadedUserSettings`, in base64.
    pub async fn user_settings(&self) -> Result<String> {
        let answer = self
            .json(self.request(Method::GET, "/users/@me/settings-proto/1"))
            .await?;
        answer["settings"]
            .as_str()
            .map(str::to_owned)
            .context("Discord did not return account settings")
    }

    /// Replaces the top-level fields `settings`, base64
    /// `PreloadedUserSettings`, holds, each whole.
    pub async fn set_user_settings(&self, settings: &str) -> Result<()> {
        let body = json!({"settings": settings});
        self.json(with_json(
            self.request(Method::PATCH, "/users/@me/settings-proto/1"),
            &body,
        ))
        .await
        .map(drop)
    }

    /// The account's second settings, `FrecencyUserSettings`, in base64.
    pub async fn frecency_settings(&self) -> Result<String> {
        let answer = self
            .json(self.request(Method::GET, "/users/@me/settings-proto/2"))
            .await?;
        Ok(answer["settings"].as_str().unwrap_or_default().to_owned())
    }

    /// Replaces the fields `settings`, base64 `FrecencyUserSettings`, holds.
    pub async fn set_frecency_settings(&self, settings: &str) -> Result<()> {
        let body = json!({"settings": settings});
        self.json(with_json(
            self.request(Method::PATCH, "/users/@me/settings-proto/2"),
            &body,
        ))
        .await
        .map(drop)
    }

    /// The devices signed in to this account (docs.discord.food,
    /// authentication, Get Auth Sessions): up to 50, read-only.
    pub(crate) async fn auth_sessions(&self) -> Result<Value> {
        self.json(self.request(Method::GET, "/auth/sessions")).await
    }

    /// Discord's affinity scores for this account (docs.discord.food,
    /// resources/user, Get User Affinities, Get User Affinities v2, Get Guild
    /// Affinities, List Channel Affinities): `path` is one of the four, each a
    /// GET with no query.
    pub(crate) async fn affinities(&self, path: &str) -> Result<Value> {
        self.json(self.request(Method::GET, path)).await
    }

    /// The services linked to this account, as READY's `connected_accounts`.
    pub(crate) async fn connections(&self) -> Result<Value> {
        self.json(self.request(Method::GET, "/users/@me/connections"))
            .await
    }

    /// Changes the linked account `id` of `kind`: `body` holds the fields
    /// that change, such as `visibility` or `show_activity`.
    pub async fn modify_connection(&self, kind: &str, id: &str, body: &Value) -> Result<Value> {
        let path = format!("/users/@me/connections/{}/{}", encode(kind), encode(id));
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Unlinks the account `id` of `kind`.
    pub async fn remove_connection(&self, kind: &str, id: &str) -> Result<()> {
        let path = format!("/users/@me/connections/{}/{}", encode(kind), encode(id));
        self.empty(self.request(Method::DELETE, &path)).await
    }
}
