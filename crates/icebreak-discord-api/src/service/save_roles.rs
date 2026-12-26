use super::*;

impl Discord {
    /// Moves roles to new positions, as `(id, position)`, then changes one
    /// role with `body`'s fields, as Roles' Save Changes does, in that
    /// order. GUILD_ROLE_UPDATE follows each.
    pub async fn save_roles(
        &self,
        guild: &str,
        positions: &[(String, i64)],
        role: Option<(&str, &Value)>,
    ) -> Result<()> {
        if !positions.is_empty() {
            let positions: Vec<Value> = positions
                .iter()
                .map(|(id, position)| serde_json::json!({"id": id, "position": position}))
                .collect();
            self.api.move_roles(guild, &Value::Array(positions)).await?;
        }
        if let Some((role, body)) = role {
            self.api.modify_role(guild, role, body).await?;
        }
        Ok(())
    }

    /// Makes a role with `body`'s fields, giving its id; GUILD_ROLE_CREATE
    /// follows.
    pub async fn create_role(&self, guild: &str, body: &Value) -> Result<String> {
        let role = self.api.create_role(guild, body).await?;
        role["id"]
            .as_str()
            .map(str::to_owned)
            .context("Discord gave no id for the role")
    }

    /// Deletes a role; GUILD_ROLE_DELETE follows.
    pub async fn delete_role(&self, guild: &str, role: &str) -> Result<()> {
        self.api.delete_role(guild, role).await
    }

    /// Up to 100 members holding a role, by id, whose names, avatars and
    /// roles are known once this answers.
    pub async fn role_members(&self, guild: &str, role: &str) -> Result<Vec<String>> {
        let ids = self.api.role_member_ids(guild, role).await?;
        let ids: Vec<String> = ids
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| Some(id.as_str()?.to_owned()))
            .collect();
        self.ask_members(guild, ids.iter().map(String::as_str))
            .await;
        Ok(ids)
    }

    /// Gives a role to these members at once.
    pub async fn add_role_members(
        &self,
        guild: &str,
        role: &str,
        members: &[String],
    ) -> Result<()> {
        self.api.add_role_members(guild, role, members).await?;
        self.member_role_changed(guild, members.to_vec(), role, true);
        Ok(())
    }

    /// Takes a role from a member, as Manage Members does: by setting the
    /// member's other roles.
    /// Their roles must be known, or the rest would go too.
    pub async fn remove_role_member(&self, guild: &str, role: &str, user: &str) -> Result<()> {
        self.ask_members(guild, std::iter::once(user)).await;
        let held = self.roles(guild, user);
        if !held.iter().any(|known| known == role) {
            bail!("Icebreak doesn't know that member's roles yet. Try again.");
        }
        let kept: Vec<String> = held.iter().filter(|held| *held != role).cloned().collect();
        self.api.set_member_roles(guild, user, &kept).await?;
        self.member_role_changed(guild, vec![user.to_owned()], role, false);
        Ok(())
    }

    /// Changes this account's main profile as Discord's client does:
    /// `user`'s fields, its display name, avatar and name style, go to the
    /// user, then `profile`'s, its bio, pronouns, banner, colour and theme,
    /// to its profile, each only when it has any, then the server whose tag
    /// it wears, when that changed, to its own endpoint. USER_UPDATE follows.
    /// The kept profiles go even when a request fails, as those before it
    /// changed what Discord has.
    pub async fn save_main_profile(
        &self,
        user: &Value,
        profile: &Value,
        server_tag: Option<Option<&str>>,
    ) -> Result<()> {
        let saved = async {
            if some(user) {
                self.api.modify_me(user).await?;
            }
            if some(profile) {
                self.api.modify_profile_me(profile).await?;
            }
            if let Some(server) = server_tag {
                self.api.set_server_tag(server).await?;
            }
            Ok(())
        }
        .await;
        self.forget_own_profile(None);
        saved
    }

    /// Changes this account's Discord username via `PATCH /users/@me`.
    /// Discord requires the current password, may return a refreshed auth
    /// token, and broadcasts `USER_UPDATE`.
    pub async fn change_username(&self, username: &str, password: &str) -> Result<String> {
        let earlier = self.api.current_token();
        let body = serde_json::json!({
            "username": username,
            "password": password,
        });
        let answer = self.api.modify_me(&body).await?;
        if let Some(refreshed) = answer["token"]
            .as_str()
            .filter(|token| !token.is_empty() && *token != earlier)
        {
            session::relogin(&self.api, &earlier, refreshed).await;
        }
        self.forget_own_profile(None);
        Ok(answer["username"]
            .as_str()
            .filter(|name| !name.is_empty())
            .unwrap_or(username)
            .to_owned())
    }

    /// Drops this account's kept profiles, so they're fetched afresh: in
    /// `guild`, or everywhere once the main profile changed.
    pub(super) fn forget_own_profile(&self, guild: Option<&str>) {
        let me = self.snapshots.borrow().user_id.clone();
        self.lock_profiles().retain(|kept| {
            Some(&kept.user) != me.as_ref() || guild.is_some_and(|guild| kept.guild != guild)
        });
    }

    /// The layers of the profile frame sold as `sku`, if they were asked
    /// for already: `Some(None)` for a SKU that isn't a frame.
    pub fn kept_frame(&self, sku: &str) -> Option<Option<Arc<[profile::FrameLayer]>>> {
        self.frames
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(sku)
            .cloned()
    }

    /// The layers of the profile frame sold as `sku`, from the shop's
    /// `GET /collectibles-products/{sku}`, asked for once and kept. None for
    /// a SKU that isn't one.
    pub async fn profile_frame(&self, sku: &str) -> Result<Option<Arc<[profile::FrameLayer]>>> {
        if let Some(kept) = self.kept_frame(sku) {
            return Ok(kept);
        }
        let product = self.api.collectibles_product(sku).await?;
        let frame = profile::frame(&product).map(Arc::from);
        if frame.is_none() {
            tracing::info!(sku, "the shop has no profile frame with this SKU");
        }
        self.frames
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(sku.to_owned(), frame.clone());
        Ok(frame)
    }

    /// The profile effect sold as `sku`: its layers, from the shop, asked for
    /// once and kept for the next few cards. None for a SKU that isn't one.
    pub async fn profile_effect(&self, sku: &str) -> Result<Option<Arc<profile_effect::Effect>>> {
        let lock = || {
            self.effects
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
        };
        if let Some(kept) = lock().iter().find(|effect| effect.sku == sku) {
            return Ok(Some(kept.clone()));
        }
        let asked = Instant::now();
        let product = self.api.collectibles_product(sku).await?;
        let pick = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos() as usize);
        let found = profile_effect::parse(sku, &product, pick);
        let Some(effect) = found else {
            tracing::info!(sku, "the shop has no profile effect with this SKU");
            return Ok(None);
        };
        tracing::info!(
            sku,
            layers = effect.layers.len(),
            ms = asked.elapsed().as_millis() as u64,
            "fetched a profile effect"
        );
        let effect = Arc::new(effect);
        let mut kept = lock();
        kept.retain(|old| old.sku != sku);
        kept.push(effect.clone());
        if kept.len() > EFFECTS {
            kept.remove(0);
        }
        Ok(Some(effect))
    }

    pub(super) fn lock_feed_place(&self) -> std::sync::MutexGuard<'_, FeedPlace> {
        self.feed_place
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn lock_profiles(&self) -> std::sync::MutexGuard<'_, Vec<Kept>> {
        self.profiles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn lock_tag_servers(&self) -> std::sync::MutexGuard<'_, Vec<KeptServer>> {
        self.tag_servers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Accepts a message request, or ignores it. The DM list changes when
    /// Discord confirms it.
    pub async fn answer_request(&self, channel: &str, accept: bool) -> Result<()> {
        if accept {
            self.api.accept_request(channel).await
        } else {
            self.api.ignore_request(channel).await
        }
    }

    /// Removes someone's reaction, as a moderator; `emoji` is in the API's
    /// form.
    pub async fn remove_reaction(
        &self,
        channel: &str,
        id: &str,
        emoji: &str,
        user: &str,
    ) -> Result<()> {
        self.api.remove_reaction(channel, id, emoji, user).await
    }

    /// Adds or removes this account's reaction; `emoji` is in the API's form.
    pub async fn react(&self, channel: &str, id: &str, emoji: &str, add: bool) -> Result<()> {
        self.api.react(channel, id, emoji, add).await
    }

    /// Shows others that this account is typing in `channel`, for about ten seconds.
    pub async fn typing(&self, channel: &str) -> Result<()> {
        self.api.typing(channel).await
    }

    /// Rings the others in a DM or group DM call this account started, as
    /// Discord's client does: in a DM, a friend at once, and anyone else only
    /// if Discord says they may be rung. Returns whether it rang.
    pub async fn ring(&self, channel: &str) -> Result<bool> {
        let stranger = {
            let snapshot = self.snapshots.borrow();
            snapshot
                .conversations
                .iter()
                .find(|conversation| conversation.id == channel)
                .and_then(|conversation| conversation.person.clone())
                .is_some_and(|person| !snapshot.friends.contains(&person))
        };
        if stranger && !self.api.ringable(channel).await? {
            return Ok(false);
        }
        self.api.ring(channel).await?;
        Ok(true)
    }

    /// Ends this login's session on Discord; the token stops working.
    pub async fn logout(&self) -> Result<()> {
        self.api.logout().await
    }

    /// Signs this device out, as unlinking does, for a login linked as
    /// `origin`: ends the session only if it's Icebreak's own, by QR code. A
    /// pasted token's session is the app or browser it came from, which
    /// Discord would sign out too, so it stays. Says whether it ended it.
    pub async fn sign_out(&self, origin: crate::token::Origin) -> Result<bool> {
        if !origin.ends_session() {
            return Ok(false);
        }
        self.logout().await?;
        Ok(true)
    }

    /// Sends a friend request to whoever has this username.
    pub async fn add_friend_by_username(&self, username: &str) -> Result<()> {
        self.api.add_friend_by_username(username).await
    }

    /// Sets or clears the custom status, everywhere this account is signed
    /// in, and shows it from this session. The change is made as this is
    /// called, so changes go in the order they were asked for.
    pub fn set_custom_status(
        &self,
        custom: Option<CustomStatus>,
    ) -> impl Future<Output = Result<()>> + Send + 'static {
        self.change_status_settings(
            move |current| settings::write_custom(current, custom.as_ref(), now_ms()),
            |now| Request::CustomStatus(now.custom.flatten()),
        )
    }

    /// Changes Discord's account-wide list. Serialize read/modify/write operations
    /// so rapid edits in this client cannot replace one another. Publish only
    /// after success; gateway updates also refresh this field on other clients.
    pub async fn favorite_channel(&self, channel: &str, favorite: bool) -> Result<()> {
        let _turn = self.favorite_writes.lock().await;
        let id = channel.parse::<u64>().context("Invalid channel")?;
        let kind = {
            let snapshot = self.snapshots.borrow();
            if let Some(dm) = snapshot.conversations.iter().find(|dm| dm.id == channel) {
                if dm.request || dm.spam {
                    bail!("Accept the message request first");
                }
                if dm.group { 3 } else { 1 }
            } else {
                snapshot
                    .servers
                    .iter()
                    .flat_map(|server| server.channels())
                    .find(|known| known.id == channel)
                    .and_then(|known| known.channel_type)
                    .filter(|kind| *kind != 4)
                    .context("That channel is unavailable")? as u32
            }
        };
        // Nitro (2) alone lifts the limit of three, in Discord's client.
        let nitro = self
            .snapshots
            .borrow()
            .account
            .as_ref()
            .is_some_and(|account| account.premium_type == 2);
        let current = self.api.user_settings().await?;
        if let Some(patch) =
            icebreak_discord_proto::favorites::change(&current, id, kind, favorite, nitro)?
        {
            self.api.set_user_settings(&patch).await?;
        }
        // Reconcile with the server instead of installing a possibly stale
        // local patch after a concurrent USER_SETTINGS_PROTO_UPDATE.
        let current = self.api.user_settings().await?;
        let _ = self.requests.send(Request::Favorites(current));
        Ok(())
    }

    /// Writes the whole server list, its folders with their names and
    /// colours, as Discord's settings keep it, everywhere the account is
    /// signed in; the list here follows Discord's update of the settings.
    pub async fn arrange_servers(&self, entries: &[settings::Folder]) -> Result<()> {
        let _turn = self.folder_writes.lock().await;
        self.api
            .set_user_settings(&settings::write_server_list(entries)?)
            .await
    }

    /// Moves a server beside or into the target, or moves a whole folder.
    pub async fn file_server(
        &self,
        server: &str,
        source_folder: bool,
        target: &str,
        folder: bool,
        before: Option<bool>,
    ) -> Result<()> {
        self.change_server_list(|reply| Request::FileServer {
            server: server.to_owned(),
            source_folder,
            target: target.to_owned(),
            folder,
            before,
            reply,
        })
        .await
    }

    /// Names and colours a folder of the server list; none for a name or
    /// colour goes back to Discord's own.
    pub async fn edit_folder(
        &self,
        folder: &str,
        name: Option<String>,
        color: Option<u32>,
    ) -> Result<()> {
        self.change_server_list(|reply| Request::EditFolder {
            folder: folder.to_owned(),
            name,
            color,
            reply,
        })
        .await
    }

    /// Changes the server list as `ask` says, here at once and then at
    /// Discord; one it doesn't take goes back.
    async fn change_server_list(
        &self,
        ask: impl FnOnce(oneshot::Sender<Option<ServerListWrite>>) -> Request,
    ) -> Result<()> {
        let _turn = self.folder_writes.lock().await;
        let (reply, changed) = oneshot::channel();
        let _ = self.requests.send(ask(reply));
        let Some(change) = changed.await.context("Discord isn't connected right now")? else {
            return Ok(());
        };
        let result = self.api.set_user_settings(&change.patch).await;
        if result.is_err() {
            let _ = self.requests.send(Request::RestoreServerList(change));
        }
        result
    }

    /// Reserve the plugin's change in command order, before scheduling artwork lookup.
    pub fn set_plugin_activity(
        &self,
        plugin: &str,
        activity: Option<crate::plugin_activity::PluginActivity>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let owner: Arc<str> = plugin.into();
        let writes = self.activity_writes.clone();
        writes.lock().unwrap().pending = Some(owner.clone());
        let api = self.api.clone();
        let requests = self.requests.clone();
        async move {
            let resolved = match activity {
                Some(activity) => activity
                    .resolve(&api)
                    .await
                    .map(|value| Some(Arc::new(value))),
                None => Ok(None),
            };
            let mut writes = writes.lock().unwrap();
            // The same plugin can issue two changes, each with its own reservation.
            anyhow::ensure!(
                writes
                    .pending
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(p, &owner)),
                "activity was superseded"
            );
            writes.pending = None;
            let shown = resolved?;
            let next = shown.is_some().then_some(owner);
            requests
                .send(Request::PluginActivity(shown))
                .map_err(|_| anyhow::anyhow!("Discord's session has ended"))?;
            writes.shown = next;
            Ok(())
        }
    }

    /// Retire only the departing plugin's work, including any unresolved pictures.
    pub fn remove_plugin_activity(&self, plugin: &str) {
        let mut writes = self.activity_writes.lock().unwrap();
        if writes.pending.as_deref() == Some(plugin) {
            writes.pending = None;
        }
        if writes.shown.as_deref() == Some(plugin) {
            writes.shown = None;
            let _ = self.requests.send(Request::PluginActivity(None));
        }
    }

    /// Sets the status, `online`, `idle`, `dnd` or `invisible`, everywhere
    /// this account is signed in, and shows it from this session.
    pub fn set_status(&self, status: &str) -> impl Future<Output = Result<()>> + Send + 'static {
        let status = status.to_owned();
        self.change_status_settings(
            move |current| settings::write_status(current, &status, now_ms()),
            |now| Request::Status(now.status.unwrap_or_else(|| "online".into())),
        )
    }

    /// Shares the game this account plays, everywhere it's signed in, or
    /// stops sharing it. Stopping ends game detection and Rich Presence.
    pub fn set_show_game(&self, shown: bool) -> impl Future<Output = Result<()>> + Send + 'static {
        self.change_status_settings(
            move |current| settings::write_show_game(current, shown),
            move |now| Request::ShowGame(now.show_game.unwrap_or(shown)),
        )
    }
}
