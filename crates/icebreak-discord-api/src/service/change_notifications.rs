use super::*;

impl Discord {
    /// Changes this account's notification settings for a server, or with
    /// `channel` for a channel or category in it, or with [`PRIVATE`] for a
    /// DM. Snapshots show it when Discord confirms it.
    pub async fn change_notifications(
        &self,
        guild: &str,
        channel: Option<&str>,
        change: Change,
    ) -> Result<()> {
        let body = change
            .body(channel)
            .ok_or_else(|| anyhow!("Only a server has that setting."))?;
        self.api.guild_settings(guild, &body).await
    }

    /// Changes this account's own settings in a joined thread.
    pub async fn change_thread_notifications(&self, thread: &str, change: Change) -> Result<()> {
        use icebreak_discord_proto::notifications::Level;
        let body = match change {
            Change::Mute { .. } => change.body(None).expect("mute fields"),
            Change::Level(level) => json!({"flags": match level {
                None => 0,
                Some(Level::All) => 2,
                Some(Level::Mentions) => 4,
                Some(Level::Nothing) => 8,
            }}),
            _ => anyhow::bail!("Only a server has that setting."),
        };
        self.api.thread_settings(thread, &body).await
    }

    /// Makes the same change to this account's notification settings for
    /// each server of `guilds`, in one request, as a rail folder's menu
    /// does; see [`icebreak_discord_proto::notifications::servers_body`]. Snapshots show it
    /// when Discord confirms it.
    pub async fn change_servers_notifications(
        &self,
        guilds: &[&str],
        change: Change,
    ) -> Result<()> {
        if guilds.is_empty() {
            return Ok(());
        }
        let body = icebreak_discord_proto::notifications::servers_body(guilds, change);
        self.api.guilds_settings(&body).await
    }

    /// Sets the `flags` of a server's channel's override, which pin it to
    /// the top of the channel list or unpin it, see
    /// [`icebreak_discord_proto::notifications::Override::pin_flags`], and add it to the
    /// list or remove it, see [`icebreak_discord_proto::notifications::Override::follow_flags`].
    /// Snapshots show it when Discord confirms it.
    pub async fn channel_flags(&self, guild: &str, channel: &str, flags: u64) -> Result<()> {
        let body = icebreak_discord_proto::notifications::flags_body(guild, channel, flags);
        self.api.guilds_settings(&body).await
    }

    /// Turns a server's Show All Channels on or off by setting its own
    /// `flags`, following the channels `follow` names with theirs; see
    /// [`icebreak_discord_proto::notifications::show_all_body`]. Snapshots show it when
    /// Discord confirms it.
    pub async fn show_all_channels(
        &self,
        guild: &str,
        flags: u64,
        follow: &[(String, u64)],
    ) -> Result<()> {
        let body = icebreak_discord_proto::notifications::show_all_body(flags, follow);
        self.api.guild_settings(guild, &body).await
    }

    /// Makes an invite to a server's channel; its code. See
    /// [`Api::create_invite`].
    pub async fn create_invite(
        &self,
        channel: &str,
        max_age: u32,
        max_uses: u32,
    ) -> Result<String> {
        self.api.create_invite(channel, max_age, max_uses).await
    }

    /// Invites `user` to a server as Discord's Invite to Server does: makes
    /// an invite to its `channel` that works once and sends its link in a
    /// message to their DM, which opening finds or starts. The DM's and the
    /// message's gateway events show both.
    pub async fn send_invite(&self, user: &str, channel: &str) -> Result<()> {
        let code = self.api.create_invite_once(channel).await?;
        self.send_invite_link(user, &format!("https://discord.gg/{code}"))
            .await
    }

    /// Sends `user` an invite made already, by its `link`, in their DM, as
    /// the invite dialog's list of friends does.
    pub async fn send_invite_link(&self, user: &str, link: &str) -> Result<()> {
        let dm = self.dm_with(user).await?;
        let nonce = icebreak_discord_proto::message::nonce();
        let sent = self
            .api
            .send_from("context_menu", &dm, link, &nonce, false)
            .await?;
        self.write_names().learn_message(None, &sent);
        Ok(())
    }

    /// What an invite shows before joining by it, by its code; see
    /// [`Api::resolve_invite`]. An invite that isn't to a server, which
    /// Icebreak doesn't join, is refused.
    pub async fn invite(&self, code: &str, typed: Option<&str>) -> Result<invite::Preview> {
        let invite = self.api.resolve_invite(code, typed).await?;
        invite::Preview::of(&invite).context(invite::NOT_A_SERVER)
    }

    /// Joins a server by the invite `preview` shows, as Discord's client
    /// does from `from`, showing each captcha Discord asks for first:
    /// `captcha` hears its page's address. The server's GUILD_CREATE
    /// follows, and a snapshot lists it.
    pub async fn join_invite(
        &self,
        preview: &invite::Preview,
        from: invite::JoinFrom,
        captcha: impl FnMut(&str),
    ) -> Result<invite::Joined> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::Session(reply))
            .map_err(|_| anyhow!("Discord isn't connected. Restart Icebreak and try again."))?;
        let session = answer
            .await
            .ok()
            .flatten()
            .context("Discord isn't connected yet. Try again in a moment.")?;
        let (api, session, context) = (&self.api, &session, &preview.context(from));
        let answer = crate::captcha::solving(
            |solved| async move {
                let solved = solved
                    .as_ref()
                    .map(|(captcha, solution)| (captcha, solution.as_str()));
                api.accept_invite(&preview.code, session, context, solved)
                    .await
            },
            captcha,
        )
        .await?;
        Ok(invite::Joined::of(&answer, preview))
    }

    /// A server's preview, by its id; see [`Api::guild_preview`].
    pub async fn guild_preview(&self, guild: &str) -> Result<guild::Preview> {
        let preview = self.api.guild_preview(guild).await?;
        guild::Preview::of(&preview).context("Discord didn't answer with a server.")
    }

    /// What a server's scheduled event shows from its link, and
    /// whether this account is interested in it; see
    /// [`Api::scheduled_event`].
    pub async fn scheduled_event(
        &self,
        guild: &str,
        event: &str,
    ) -> Result<scheduled_event::Preview> {
        let found = self.api.scheduled_event(guild, event).await?;
        let own = self.api.own_scheduled_events(guild).await?;
        let interested = scheduled_event::interested_in(&own, event);
        scheduled_event::Preview::of(&found, interested)
            .context("This event is not in that server.")
    }

    /// Makes a scheduled event in a server. The gateway lists it.
    pub async fn create_event(
        &self,
        guild: &str,
        event: &icebreak_model::chat::NewEvent,
    ) -> Result<()> {
        let body = scheduled_event::create_body(event).context("That isn't a Discord channel.")?;
        self.api.create_scheduled_event(guild, &body).await?;
        Ok(())
    }

    /// Marks this account interested in a server's scheduled event, or
    /// no longer interested in it.
    pub async fn set_event_interest(
        &self,
        guild: &str,
        event: &str,
        interested: bool,
    ) -> Result<()> {
        self.api
            .set_scheduled_event_interest(guild, event, interested)
            .await
    }

    /// What a gift shows before it is redeemed, by its code; see
    /// [`Api::gift_code`]. An answer without a gift code is refused.
    pub async fn gift(&self, code: &str) -> Result<gift::Preview> {
        let gift = self.api.gift_code(code).await?;
        gift::Preview::of(&gift).context("Discord didn't answer with a gift.")
    }

    /// Redeems the gift with this code for this account; `channel` is
    /// where its link was opened, when it was a channel. Discord sends
    /// the entitlement it grants over the gateway.
    pub async fn redeem_gift(&self, code: &str, channel: Option<&str>) -> Result<()> {
        self.api.redeem_gift_code(code, channel).await.map(drop)
    }

    /// The accounts on other services linked to this one, and the
    /// applications it authorized, as Settings' Connected Apps lists them.
    pub async fn connected_apps(
        &self,
    ) -> Result<(
        Vec<icebreak_discord_proto::connected_apps::Connection>,
        Vec<icebreak_discord_proto::connected_apps::Authorization>,
    )> {
        let (connections, tokens) =
            tokio::try_join!(self.api.connections(), self.api.oauth_tokens())?;
        Ok((
            icebreak_discord_proto::connected_apps::connections(&connections),
            icebreak_discord_proto::connected_apps::authorizations(&tokens),
        ))
    }

    /// Shows the linked account on this account's profile or not, or what
    /// it does as its status or not; returns the account as Discord now has
    /// it.
    pub async fn set_connection(
        &self,
        kind: &str,
        id: &str,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    ) -> Result<icebreak_discord_proto::connected_apps::Connection> {
        let mut body = serde_json::Map::new();
        if let Some(on) = on_profile {
            // A boolean, as Discord's client sends it.
            body.insert("visibility".into(), Value::from(on));
        }
        if let Some(on) = show_activity {
            body.insert("show_activity".into(), Value::from(on));
        }
        let answer = self
            .api
            .modify_connection(kind, id, &Value::Object(body))
            .await?;
        icebreak_discord_proto::connected_apps::Connection::parse(&answer)
            .context("Discord's answer had no connection")
    }

    /// Unlinks the account `id` of `kind`.
    pub async fn remove_connection(&self, kind: &str, id: &str) -> Result<()> {
        self.api.remove_connection(kind, id).await
    }

    /// Where to sign in to link an account of `kind`.
    pub async fn authorize_connection(&self, kind: &str) -> Result<String> {
        self.api.authorize_connection(kind).await
    }

    /// Takes back the application authorization `id`.
    pub async fn deauthorize(&self, id: &str) -> Result<()> {
        self.api.revoke_oauth_token(id).await
    }

    /// A server's onboarding prompts and options.
    pub async fn guild_onboarding(
        &self,
        guild: &str,
    ) -> Result<icebreak_discord_proto::onboarding::Onboarding> {
        let answer = self.api.guild_onboarding(guild).await?;
        Ok(icebreak_discord_proto::onboarding::Onboarding::parse(
            &answer,
        ))
    }

    /// Submits this account's onboarding answers for `guild`.
    pub async fn submit_onboarding(
        &self,
        guild: &str,
        responses: &[String],
        prompts_seen: &std::collections::HashMap<String, u64>,
        responses_seen: &std::collections::HashMap<String, u64>,
        update: bool,
    ) -> Result<()> {
        let body = icebreak_discord_proto::onboarding::responses_body(
            responses,
            prompts_seen,
            responses_seen,
        );
        self.api.submit_onboarding(guild, update, &body).await
    }

    /// A server's membership verification form (rules / questions).
    pub async fn member_verification(
        &self,
        guild: &str,
    ) -> Result<icebreak_discord_proto::onboarding::VerificationForm> {
        let answer = self.api.member_verification(guild).await?;
        Ok(icebreak_discord_proto::onboarding::VerificationForm::parse(
            &answer,
        ))
    }

    /// Submits this account's completed membership verification form for `guild`.
    pub async fn submit_member_verification(
        &self,
        guild: &str,
        version: Option<&str>,
        fields: &[icebreak_discord_proto::onboarding::VerificationField],
    ) -> Result<()> {
        let body = icebreak_discord_proto::onboarding::verification_body(version, fields);
        self.api.submit_member_verification(guild, &body).await
    }

    /// What authorizing the application `request` names would do; see
    /// [`Api::oauth_preview`].
    pub async fn oauth_preview(&self, request: &oauth::Request) -> Result<oauth::Preview> {
        let answer = self.api.oauth_preview(&request.preview_query()).await?;
        oauth::Preview::of(&answer, request).context("Discord doesn't know that application.")
    }

    /// Authorizes the application `request` names, in the server
    /// `guild` when it installs to one; the address Discord sends the
    /// person to next.
    pub async fn authorize_oauth(
        &self,
        request: &oauth::Request,
        guild: Option<&str>,
    ) -> Result<String> {
        let answer = self
            .api
            .authorize_oauth(
                &request.authorize_query(),
                request.user_install,
                guild,
                request.permissions,
            )
            .await?;
        // Discord's client reads `location`; docs.discord.food names it
        // `url`.
        answer["location"]
            .as_str()
            .or_else(|| answer["url"].as_str())
            .map(str::to_owned)
            .context("Discord authorized it without saying where to go next.")
    }

    /// A channel's name, topic, slowmode in seconds and whether it's
    /// age-restricted, as its dialog edits them.
    pub async fn channel_settings(&self, channel: &str) -> Result<ChannelSettings> {
        let channel = self.api.channel(channel).await?;
        Ok(ChannelSettings::of(&channel))
    }

    /// Makes a channel of `kind`, `0` for text, `2` for voice or `4` for a
    /// category, in a server, in the category `parent`, or copying the
    /// permissions, topic, slowmode, age restriction and voice settings of
    /// `copy_of`, as Discord's Duplicate Channel does; its id. Snapshots
    /// show it once its CHANNEL_CREATE comes.
    pub async fn create_channel(
        &self,
        guild: &str,
        kind: u8,
        parent: Option<&str>,
        copy_of: Option<&str>,
        settings: &ChannelSettings,
    ) -> Result<String> {
        let overwrites: Vec<Value> = settings.overwrites.iter().map(overwrite_body).collect();
        let mut body = json!({
            "name": settings.name, "type": kind, "permission_overwrites": overwrites,
        });
        if let Some(source) = copy_of {
            let source = self.api.channel(source).await?;
            for key in [
                "type",
                "permission_overwrites",
                "parent_id",
                "topic",
                "nsfw",
                "rate_limit_per_user",
                "bitrate",
                "user_limit",
                "rtc_region",
            ] {
                if !source[key].is_null() {
                    body[key] = source[key].clone();
                }
            }
        } else if kind == 0 {
            body["topic"] = json!(Some(settings.topic.as_str()).filter(|topic| !topic.is_empty()));
            body["rate_limit_per_user"] = json!(settings.slowmode);
            body["nsfw"] = json!(settings.nsfw);
        }
        if let Some(parent) = parent.filter(|_| copy_of.is_none()) {
            body["parent_id"] = json!(parent);
        }
        let made = self.api.create_channel(guild, &body).await?;
        made["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("Discord made no channel."))
    }

    /// The voice regions on offer, by name: a server's for its channels'
    /// Region Override, which leaves out deprecated and hidden ones, or all
    /// for a call's Region, as Discord's client lists them.
    pub async fn voice_regions(&self, guild: Option<&str>) -> Result<Vec<VoiceRegion>> {
        let mut regions: Vec<VoiceRegion> =
            serde_json::from_value(self.api.voice_regions(guild).await?)?;
        if guild.is_some() {
            regions.retain(|region| !region.deprecated && !region.hidden);
        }
        regions.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(regions)
    }

    /// Edits a thread, which Discord syncs with THREAD_UPDATE.
    pub async fn edit_thread(&self, channel: &str, body: &serde_json::Value) -> Result<()> {
        self.api.edit_channel(channel, body).await
    }

    /// Renames a channel or category, and for a text channel sets its
    /// topic, slowmode and age restriction. Sends the region only when changed.
    pub async fn edit_channel(
        &self,
        channel: &str,
        text: bool,
        settings: &ChannelSettings,
        change_region: bool,
    ) -> Result<()> {
        let mut body = json!({"name": settings.name});
        if text {
            body["topic"] = json!(settings.topic);
            body["rate_limit_per_user"] = json!(settings.slowmode);
            body["nsfw"] = json!(settings.nsfw);
        }
        if change_region {
            body["rtc_region"] = json!(settings.rtc_region);
        }
        self.api.edit_channel(channel, &body).await
    }

    /// Moves a server's channels and categories, as dragging them in the
    /// channel list does, locking the permissions of the channel `lock`
    /// names to its new category's. The list shows them moved at once,
    /// and as they were again if Discord refuses.
    pub async fn move_channels(
        &self,
        guild: &str,
        placements: Vec<ready::Placement>,
        lock: Option<&str>,
    ) -> Result<()> {
        let body: Vec<Value> = placements
            .iter()
            .map(|placement| {
                let mut entry = json!({"id": placement.id, "position": placement.position});
                if let Some(parent) = &placement.parent {
                    entry["parent_id"] = json!(parent);
                }
                if lock == Some(placement.id.as_str()) {
                    entry["lock_permissions"] = json!(true);
                }
                entry
            })
            .collect();
        let (reply, was) = oneshot::channel();
        let _ = self.requests.send(Request::Place {
            guild: guild.into(),
            placements,
            reply: Some(reply),
        });
        let result = self.api.move_channels(guild, &Value::Array(body)).await;
        if result.is_err()
            && let Ok(placements) = was.await
        {
            let _ = self.requests.send(Request::Place {
                guild: guild.into(),
                placements,
                reply: None,
            });
        }
        result
    }
}
