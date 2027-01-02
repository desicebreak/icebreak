use super::*;

impl Discord {
    /// Changes the settings' `status` with `change`, then has the session
    /// show `then` of them. As Discord's client does, the change starts from
    /// the settings Discord last sent, not from a request for them, and
    /// joins those still on their way: each PATCH carries the whole `status`
    /// as it now stands, since Discord resets what a write of it leaves out,
    /// so however the writes are ordered the last carries every change.
    pub(super) fn change_status_settings(
        &self,
        change: impl FnOnce(&[u8]) -> Vec<u8>,
        then: impl FnOnce(settings::StatusSettings) -> Request + Send + 'static,
    ) -> impl Future<Output = Result<()>> + Send + 'static {
        let changed = {
            let sent = self.snapshots.borrow().status_settings.clone();
            let mut pending = self.status_writes.lock();
            // Discord's settings start it, unless this session's changes
            // are still on their way or newer than what Discord last sent.
            if pending.writing == 0 && (pending.status.is_none() || pending.seen != sent) {
                pending.status = sent.as_deref().map(<[u8]>::to_vec);
                pending.seen = sent;
            }
            match pending.status.as_deref().map(change) {
                Some(status) => {
                    pending.status = Some(status);
                    pending.writing += 1;
                    Ok(())
                }
                None => Err(anyhow!("Discord hasn't sent this account's settings yet")),
            }
        };
        let (api, writes, requests) = (
            self.api.clone(),
            self.status_writes.clone(),
            self.requests.clone(),
        );
        async move {
            changed?;
            let _turn = writes.sending.lock().await;
            let (status, unsent) = {
                let pending = writes.lock();
                let status = pending.status.clone().unwrap_or_default();
                let unsent = pending.sent.as_ref() != Some(&status);
                (status, unsent)
            };
            // One before it sent this change with its own.
            let result = if unsent {
                api.set_user_settings(&settings::encode_status(&status))
                    .await
            } else {
                Ok(())
            };
            {
                let mut pending = writes.lock();
                pending.writing -= 1;
                match &result {
                    Ok(()) => pending.sent = Some(status.clone()),
                    // What didn't go through starts from Discord's again.
                    Err(_) if pending.writing == 0 => {
                        pending.status = None;
                        pending.sent = None;
                    }
                    Err(_) => {}
                }
            }
            result?;
            let _ = requests.send(then(settings::read(&settings::encode_status(&status))));
            Ok(())
        }
    }

    /// Tells the session nobody has used Icebreak since `since`, in Unix
    /// milliseconds, or `None` once someone does. As in the web client, the
    /// session then goes AFK after the account's AFK timeout, so Discord
    /// sends notifications to the phone, and shows idle after 10 minutes
    /// if `show_idle`. Only this session's presence changes, not the status
    /// setting.
    pub fn set_inactive(&self, since: Option<u64>, show_idle: bool, idle_after_ms: Option<u64>) {
        let _ = self
            .requests
            .send(Request::Inactive(since, show_idle, idle_after_ms));
    }

    /// The GIF picker's home: trending terms with a GIF each.
    pub async fn gifs_trending(&self) -> Result<icebreak_discord_proto::gifs::Trending> {
        Ok(icebreak_discord_proto::gifs::Trending::parse(
            &self.api.gifs_trending().await?,
        ))
    }

    /// The GIFs trending now.
    pub async fn gifs_trending_gifs(&self) -> Result<Vec<icebreak_discord_proto::gifs::Gif>> {
        Ok(icebreak_discord_proto::gifs::parse_list(
            &self.api.gifs_trending_gifs().await?,
        ))
    }

    /// GIFs for `query`.
    pub async fn gifs_search(&self, query: &str) -> Result<Vec<icebreak_discord_proto::gifs::Gif>> {
        Ok(icebreak_discord_proto::gifs::parse_list(
            &self.api.gifs_search(query).await?,
        ))
    }

    /// Up to `limit` terms to try instead of `query`.
    pub async fn gifs_suggest(&self, query: &str, limit: u32) -> Result<Vec<String>> {
        let terms = self.api.gifs_suggest(query, limit).await?;
        Ok(terms
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|term| term.as_str().map(str::to_owned))
            .collect())
    }

    /// Tells the provider a search for `query` led to the GIF `id`.
    pub async fn gif_select(&self, id: &str, query: &str) -> Result<()> {
        self.api.gif_select(id, query).await
    }

    /// Discord's default sticker packs as Icebreak last saw them, to show
    /// until [`Self::sticker_packs`] answers.
    pub async fn kept_sticker_packs(&self) -> Option<cache::KeptStickerPacks> {
        tokio::task::spawn_blocking(cache::sticker_packs)
            .await
            .ok()
            .flatten()
    }

    /// Discord's default sticker packs, kept on disk too, for the picker's
    /// pictures to be fetched ahead of it opening.
    pub async fn sticker_packs(&self) -> Result<Vec<icebreak_discord_proto::stickers::Collection>> {
        let answer = self.api.sticker_packs().await?;
        let packs = icebreak_discord_proto::stickers::packs(&answer);
        let kept = packs.clone();
        let _ = tokio::task::spawn_blocking(move || cache::keep_sticker_packs(kept)).await;
        Ok(packs)
    }

    /// Posts sticker `id` in `channel`, as Discord's client does when one is
    /// clicked in the picker: a reply to message `reply` of the channel when
    /// one is given, notifying its author with `ping_reply`. The gateway
    /// shows the message.
    pub async fn send_sticker(
        &self,
        guild: &str,
        channel: &str,
        id: &str,
        reply: Option<&str>,
        ping_reply: bool,
    ) -> Result<()> {
        let nonce = icebreak_discord_proto::message::nonce();
        let options = crate::api::Sending {
            nonce: &nonce,
            reply,
            ping_reply,
            silent: false,
        };
        let sent = self
            .api
            .send_sticker(server(guild), channel, id, options)
            .await?;
        self.write_names().learn_message(server(guild), &sent);
        Ok(())
    }

    /// The account's favourite GIFs as Icebreak last saw them, to show until
    /// [`Self::favorite_gifs`] answers.
    pub async fn kept_favorite_gifs(&self) -> Option<Vec<icebreak_discord_proto::gifs::Favorite>> {
        tokio::task::spawn_blocking(cache::favorite_gifs)
            .await
            .ok()
            .flatten()
    }

    /// The account's favourite GIFs, kept on disk too.
    pub async fn favorite_gifs(&self) -> Result<Vec<icebreak_discord_proto::gifs::Favorite>> {
        Ok(self.favorite_gifs_and_emojis().await?.0)
    }

    /// The account's favourite GIFs and its favourite and used emoji, which
    /// the same settings hold: one request for both, at a start.
    pub async fn favorite_gifs_and_emojis(
        &self,
    ) -> Result<(
        Vec<icebreak_discord_proto::gifs::Favorite>,
        icebreak_discord_proto::frecency::Emojis,
    )> {
        let settings = self.api.frecency_settings().await?;
        let favorites = icebreak_discord_proto::gifs::read_favorites(&settings).unwrap_or_default();
        keep_favorite_gifs(favorites.clone()).await;
        Ok((
            favorites,
            icebreak_discord_proto::frecency::read_emojis(&settings).unwrap_or_default(),
        ))
    }

    /// The servers and channels this account used, by id, as Discord's
    /// clients counted them; see [`icebreak_discord_proto::frecency`].
    pub async fn places_used(
        &self,
    ) -> Result<Vec<(String, icebreak_discord_proto::frecency::Uses)>> {
        let settings = self.api.frecency_settings().await?;
        Ok(icebreak_discord_proto::frecency::read_places(&settings).unwrap_or_default())
    }

    /// Keeps `favorites` as the account's favourite GIFs, in place of the old.
    /// A picture's address goes back as Discord gave it, with the signature
    /// Icebreak reads it without.
    pub async fn set_favorite_gifs(
        &self,
        mut favorites: Vec<icebreak_discord_proto::gifs::Favorite>,
    ) -> Result<()> {
        let given = self.kept_favorite_gifs().await.unwrap_or_default();
        icebreak_discord_proto::gifs::restore_signatures(&mut favorites, &given);
        self.api
            .set_frecency_settings(&icebreak_discord_proto::gifs::write_favorites(&favorites))
            .await?;
        keep_favorite_gifs(favorites).await;
        Ok(())
    }

    /// Puts the account's favourite emoji in Discord's settings, as its
    /// client's star in the picker does: each a custom emoji's id or a
    /// Unicode emoji's Discord name, in the order they were starred.
    pub async fn set_favorite_emojis(&self, favorites: &[String]) -> Result<()> {
        self.api
            .set_frecency_settings(&icebreak_discord_proto::frecency::write_favorite_emojis(
                favorites,
            ))
            .await
    }

    /// Puts the account's favourite stickers (by id) in Discord's settings, as
    /// its client's star in the sticker picker does.
    pub async fn set_favorite_stickers(&self, favorites: &[String]) -> Result<()> {
        self.api
            .set_frecency_settings(&icebreak_discord_proto::frecency::write_favorite_stickers(
                favorites,
            ))
            .await
    }

    /// Sends someone a friend request from their profile, or accepts theirs.
    /// The lists change when Discord confirms it.
    pub async fn befriend(&self, user: &str) -> Result<()> {
        let incoming = self
            .snapshots
            .borrow()
            .friend_requests
            .iter()
            .any(|request| request.user_id == user && request.incoming);
        // Discord's client accepts from its friends list and sends from a profile.
        if incoming {
            self.api.accept_friend(user, "Friends").await
        } else {
            self.api.add_friend(user, "User Profile").await
        }
    }

    /// Ignores a friend request to this account, or cancels one it sent.
    pub async fn remove_friend_request(&self, user: &str) -> Result<()> {
        self.api.remove_relationship(user, "Friends").await
    }

    /// Ends a friendship. The lists change when Discord confirms it.
    /// `location` is where in Discord's client it happens, such as
    /// "ContextMenu".
    pub async fn unfriend(&self, user: &str, location: &str) -> Result<()> {
        self.api.remove_relationship(user, location).await
    }

    /// Blocks someone, or unblocks them, from `location` in Discord's client.
    pub async fn block(&self, user: &str, block: bool, location: &str) -> Result<()> {
        if block {
            self.api.block(user, location).await
        } else {
            self.api.remove_relationship(user, location).await
        }
    }

    /// Ignores someone, or stops ignoring them.
    pub async fn ignore(&self, user: &str, ignore: bool) -> Result<()> {
        self.api.ignore(user, ignore).await
    }

    /// Sets the nickname this account gives a friend; empty clears it.
    pub async fn set_friend_nickname(&self, user: &str, nickname: &str) -> Result<()> {
        self.api.set_friend_nickname(user, nickname).await
    }

    /// What someone did lately, for their full profile's Activity tab.
    pub async fn recent_activity(&self, user: &str) -> Result<Vec<profile::RecentEntry>> {
        Ok(profile::recent_entries(&self.api.outbox(user).await?))
    }

    /// The addresses Discord gives for someone's Rich Presence buttons, by
    /// the activity's session and application, in the buttons' order: asked
    /// only on a click, as Discord's client asks.
    pub async fn activity_button_urls(
        &self,
        user: &str,
        session: &str,
        application: &str,
    ) -> Result<Box<[Option<Box<str>>]>> {
        let metadata = self
            .api
            .activity_metadata(user, session, application)
            .await?;
        Ok(metadata
            .as_ref()
            .map(activity::button_urls)
            .unwrap_or_default())
    }

    /// Names a board's games and applications, and fills in what an
    /// application shows of `user`, whose board it is. What Discord doesn't
    /// say stays as it is, and the board shows without it.
    pub async fn name_widgets(
        &self,
        user: &str,
        widgets: &mut [icebreak_discord_proto::widgets::Widget],
    ) {
        let mut games: Vec<&str> = widgets
            .iter()
            .flat_map(|widget| &widget.games)
            .map(|game| game.id.as_str())
            .collect();
        games.sort_unstable();
        games.dedup();
        let mut known = Vec::new();
        for ids in games.chunks(icebreak_discord_proto::widgets::GAMES_AT_ONCE) {
            match self.api.games(ids).await {
                Ok(answer) => known.extend(icebreak_discord_proto::widgets::parse_games(&answer)),
                Err(error) => tracing::debug!(%error, "could not get a board's games"),
            }
        }
        icebreak_discord_proto::widgets::name_games(widgets, &known);
        let applications: Vec<String> = widgets
            .iter()
            .filter_map(|widget| widget.application.clone())
            .collect();
        if applications.is_empty() {
            return;
        }
        let ids: Vec<&str> = applications.iter().map(String::as_str).collect();
        let layouts =
            futures_util::future::join_all(ids.iter().map(|id| self.api.widget_configs(id)));
        let (named, identities, layouts) = tokio::join!(
            self.api.public_applications(&ids),
            self.api.application_identities(user),
            layouts,
        );
        let layouts: Vec<_> = applications
            .iter()
            .cloned()
            .zip(layouts)
            .filter_map(|(id, layout)| match layout {
                Ok(layout) => Some((id, layout)),
                Err(error) => {
                    tracing::debug!(%error, "could not get an application's widget");
                    None
                }
            })
            .collect();
        match identities {
            Ok(answer) => {
                icebreak_discord_proto::widgets::show_applications(widgets, &layouts, &answer);
            }
            Err(error) => tracing::debug!(%error, "could not get someone's applications"),
        }
        match named {
            Ok(answer) => icebreak_discord_proto::widgets::name_applications(widgets, &answer),
            Err(error) => tracing::debug!(%error, "could not get a board's applications"),
        }
    }

    /// The items on a wishlist, by the id a profile gave, as Discord's client
    /// fetches them for either its own account or someone else.
    pub async fn wishlist(&self, id: &str) -> Result<Vec<icebreak_discord_proto::wishlist::Item>> {
        icebreak_discord_proto::wishlist::parse(&self.api.wishlist(id).await?)
            .ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// This account's note on someone; empty when it has none. Discord is
    /// asked once for each user, as its client does.
    pub async fn note(&self, user: &str) -> Result<String> {
        let kept = self
            .notes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(user)
            .cloned();
        if let Some(kept) = kept {
            return Ok(kept);
        }
        let note = self.api.note(user).await?;
        keep_note(&self.notes, user, &note);
        Ok(note)
    }

    /// Sets this account's note on someone; empty removes it.
    pub async fn set_note(&self, user: &str, note: &str) -> Result<()> {
        self.api.set_note(user, note).await?;
        keep_note(&self.notes, user, note);
        Ok(())
    }

    /// Sets the nickname of `user` in a server, this account's own included;
    /// empty resets it. Names change when Discord confirms it.
    pub async fn set_member_nick(&self, guild: &str, user: &str, nick: &str) -> Result<()> {
        let me = self.snapshots.borrow().user_id.as_deref() == Some(user);
        self.api
            .set_member_nick(guild, (!me).then_some(user), nick)
            .await
    }

    /// Gives a member a role, or takes it away.
    pub async fn member_role(&self, guild: &str, user: &str, role: &str, add: bool) -> Result<()> {
        self.api.member_role(guild, user, role, add).await?;
        self.member_role_changed(guild, vec![user.to_owned()], role, add);
        Ok(())
    }

    pub(super) fn member_role_changed(
        &self,
        guild: &str,
        users: Vec<String>,
        role: &str,
        add: bool,
    ) {
        let _ = self.requests.send(Request::MemberRole {
            guild: guild.to_owned(),
            users,
            role: role.to_owned(),
            add,
        });
    }

    /// Times a member out until `until_ms`, in Unix milliseconds, or with
    /// none ends their timeout; `reason` goes to the audit log.
    pub async fn time_out(
        &self,
        guild: &str,
        user: &str,
        until_ms: Option<u64>,
        reason: &str,
    ) -> Result<()> {
        let until = until_ms
            .and_then(|ms| chrono::DateTime::from_timestamp_millis(i64::try_from(ms).ok()?))
            .map(|until| until.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        self.api
            .time_out(guild, user, until.as_deref(), reason)
            .await
    }

    /// Mutes a member in the server's voice channels, or unmutes them.
    pub async fn server_mute(&self, guild: &str, user: &str, mute: bool) -> Result<()> {
        let body = serde_json::json!({ "mute": mute });
        self.api.modify_member_voice(guild, user, &body).await
    }

    /// Deafens a member in the server's voice channels, or undeafens them.
    pub async fn server_deafen(&self, guild: &str, user: &str, deaf: bool) -> Result<()> {
        let body = serde_json::json!({ "deaf": deaf });
        self.api.modify_member_voice(guild, user, &body).await
    }

    /// Moves a member to another voice channel of the server, or with none
    /// disconnects them from voice.
    pub async fn move_member(&self, guild: &str, user: &str, channel: Option<&str>) -> Result<()> {
        let body = serde_json::json!({ "channel_id": channel });
        self.api.modify_member_voice(guild, user, &body).await
    }

    /// Removes a member from a server.
    pub async fn kick(&self, guild: &str, user: &str, reason: &str) -> Result<()> {
        self.api.kick(guild, user, reason).await
    }

    /// Bans a member, deleting what they wrote in the last `delete_seconds`.
    pub async fn ban(
        &self,
        guild: &str,
        user: &str,
        delete_seconds: u32,
        reason: &str,
    ) -> Result<()> {
        self.api.ban(guild, user, delete_seconds, reason).await
    }

    /// Closes a DM; the DM list changes when Discord confirms it.
    pub async fn close_dm(&self, channel: &str) -> Result<()> {
        self.api.close_dm(channel).await
    }

    /// Mutes a DM or group DM for `seconds`, or for good with none, or
    /// unmutes it; the DM list changes when Discord confirms it.
    pub async fn mute_private(
        &self,
        channel: &str,
        muted: bool,
        seconds: Option<u64>,
    ) -> Result<()> {
        self.change_notifications(PRIVATE, Some(channel), Change::Mute { muted, seconds })
            .await
    }
}
