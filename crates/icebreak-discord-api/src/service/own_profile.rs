use super::*;

impl Discord {
    /// This account's own profile, for its editor, fetched afresh: in
    /// `guild`, or its main one.
    pub async fn own_profile(&self, guild: Option<&str>) -> Result<profile::OwnProfile> {
        Ok(self.own_profile_and_card(guild).await?.0)
    }

    /// [`Self::own_profile`], and for the main profile also the profile the
    /// account's card shows, from the same answer, kept as [`Self::profile`]
    /// keeps it: after a save, the card shows what was saved without asking
    /// Discord a second time.
    pub async fn own_profile_and_card(
        &self,
        guild: Option<&str>,
    ) -> Result<(profile::OwnProfile, Option<Profile>)> {
        let me = self.snapshots.borrow().user_id.clone();
        let me = me.ok_or_else(|| anyhow!("Discord hasn't said who this account is yet"))?;
        let value = self.api.profile(&me, guild).await?;
        let own = match guild {
            Some(guild) => profile::parse_server(&value, guild),
            None => profile::parse_main(&value),
        }
        .ok_or_else(|| anyhow!("could not understand Discord's answer"))?;
        let card = match guild {
            Some(_) => None,
            None => self.keep_profile(PRIVATE, &me, &value).ok(),
        };
        Ok((own, card))
    }

    /// Changes this account's profile in a server as Discord's client
    /// does: `member`'s fields, its nickname and avatar, go to its member
    /// object, then `profile`'s, its banner, bio and pronouns, to its
    /// server profile, each only when it has any. GUILD_MEMBER_UPDATE
    /// brings the member's change back; the rest has no gateway event.
    pub async fn save_server_profile(
        &self,
        guild: &str,
        member: &Value,
        profile: &Value,
    ) -> Result<()> {
        // As for the main profile, what went through is kept no longer.
        let saved = async {
            if some(member) {
                self.api.modify_member_me(guild, member).await?;
            }
            if some(profile) {
                self.api.modify_guild_profile(guild, profile).await?;
            }
            Ok(())
        }
        .await;
        self.forget_own_profile(Some(guild));
        saved
    }

    /// A server's profile, for its settings' Server Profile page.
    pub async fn guild_profile(&self, guild: &str) -> Result<server_settings::ServerProfile> {
        let profile = self.api.server_profile(guild).await?;
        Ok(server_settings::parse_profile(guild, &profile))
    }

    /// What a server tag's card shows of the server it's from, from the
    /// server's profile, which Discord shows to its members and to anyone for
    /// a server it lists publicly; none for a server it keeps private. An
    /// answer, or that refusal, from the last minute is given again rather
    /// than asked for, as Discord's client does; a failure is not kept.
    pub async fn tag_server(&self, guild: &str) -> Result<Option<guild::Profile>> {
        let kept = {
            let servers = self.lock_tag_servers();
            servers
                .iter()
                .find(|kept| kept.guild == guild && kept.at.elapsed() < TAG_SERVER_AGE)
                .map(|kept| kept.profile.clone())
        };
        if let Some(kept) = kept {
            return Ok(kept);
        }
        let profile = match self.api.server_profile(guild).await {
            Ok(answer) => Some(
                guild::Profile::of(guild, &answer)
                    .ok_or_else(|| anyhow!("could not understand Discord's answer"))?,
            ),
            // Missing Access: the server shows its profile only to its
            // members, as Discord's client says on the card.
            Err(error) if api::code(&error) == Some(MISSING_ACCESS) => None,
            Err(error) => return Err(error),
        };
        let mut servers = self.lock_tag_servers();
        servers.retain(|kept| kept.guild != guild);
        servers.push(KeptServer {
            guild: guild.to_owned(),
            at: Instant::now(),
            profile: profile.clone(),
        });
        if servers.len() > PROFILES {
            servers.remove(0);
        }
        Ok(profile)
    }

    /// Changes a server's profile with `body`'s fields, as Server Profile's
    /// Save Changes does, giving it as it now stands; GUILD_UPDATE follows.
    pub async fn save_guild_profile(
        &self,
        guild: &str,
        body: &Value,
    ) -> Result<server_settings::ServerProfile> {
        let profile = self.api.modify_server_profile(guild, body).await?;
        Ok(server_settings::parse_profile(guild, &profile))
    }

    /// A server's settings, for its Engagement and Boost Perks pages.
    pub async fn guild_settings(&self, guild: &str) -> Result<server_settings::GuildSettings> {
        let settings = self.api.guild(guild).await?;
        Ok(server_settings::parse_guild(&settings))
    }

    /// Changes a server's settings with `body`'s fields, giving them as
    /// they now stand; GUILD_UPDATE follows.
    pub async fn save_guild_settings(
        &self,
        guild: &str,
        body: &Value,
    ) -> Result<server_settings::GuildSettings> {
        let settings = self.api.modify_guild(guild, body).await?;
        Ok(server_settings::parse_guild(&settings))
    }

    /// Up to [`api::BANS_PAGE`] of a server's bans, after a user's id.
    pub async fn bans(
        &self,
        guild: &str,
        after: Option<&str>,
    ) -> Result<Vec<server_settings::Ban>> {
        let bans = self.api.bans(guild, after).await?;
        Ok(parse_bans(&bans))
    }

    /// Bans' search: the first name in `query` and every user id in it,
    /// split at commas, as Discord's client splits it.
    pub async fn search_bans(&self, guild: &str, query: &str) -> Result<Vec<server_settings::Ban>> {
        let (ids, names): (Vec<&str>, Vec<&str>) = query
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .partition(|part| {
                (17..=19).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
            });
        let ids: Vec<String> = ids.into_iter().map(str::to_owned).collect();
        let bans = self
            .api
            .search_bans(guild, names.first().copied(), &ids)
            .await?;
        Ok(parse_bans(&bans))
    }

    /// A page of a server's audit log, as Discord sends it; see
    /// [`Api::audit_log`].
    pub async fn audit_log(
        &self,
        guild: &str,
        before: Option<&str>,
        user: Option<&str>,
        action: Option<u16>,
    ) -> Result<Value> {
        self.api.audit_log(guild, before, user, action).await
    }

    /// See [`crate::api::Api::latest_audit`].
    pub async fn latest_audit(&self, guild: &str, action: u16, target: &str) -> Result<Value> {
        self.api.latest_audit(guild, action, target).await
    }

    /// A chunk of Members' search; see [`crate::api::Api::search_members`].
    pub async fn members_search(
        &self,
        guild: &str,
        body: &Value,
    ) -> Result<crate::api::MembersSearch> {
        self.api.search_members(guild, body).await
    }

    pub async fn guild_invites(&self, guild: &str) -> Result<Vec<server_settings::Invite>> {
        let invites = self.api.guild_invites(guild).await?;
        Ok(invites
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(server_settings::parse_invite)
            .collect())
    }

    pub async fn revoke_invite(&self, code: &str) -> Result<()> {
        self.api.revoke_invite(code).await
    }

    pub async fn guild_emojis(&self, guild: &str) -> Result<Vec<server_settings::GuildEmoji>> {
        let emojis = self.api.guild_emojis(guild).await?;
        Ok(emojis
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(server_settings::parse_emoji)
            .collect())
    }

    /// Adds a custom emoji, `image` a data URI; gives back the emoji.
    pub async fn create_emoji(
        &self,
        guild: &str,
        name: &str,
        image: &str,
    ) -> Result<server_settings::GuildEmoji> {
        let emoji = self.api.create_emoji(guild, name, image).await?;
        server_settings::parse_emoji(&emoji).context("could not understand Discord's answer")
    }

    pub async fn rename_emoji(&self, guild: &str, emoji: &str, name: &str) -> Result<()> {
        self.api.rename_emoji(guild, emoji, name).await.map(drop)
    }

    pub async fn delete_emoji(&self, guild: &str, emoji: &str) -> Result<()> {
        self.api.delete_emoji(guild, emoji).await
    }

    pub async fn guild_stickers(&self, guild: &str) -> Result<Vec<server_settings::GuildSticker>> {
        let stickers = self.api.guild_stickers(guild).await?;
        Ok(stickers
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(server_settings::parse_sticker)
            .collect())
    }

    /// Uploads a sticker: its name, related emoji and description, and the
    /// file by its name, type and bytes.
    pub async fn create_sticker(
        &self,
        guild: &str,
        fields: [(&str, &str); 3],
        file: (&str, &str, &[u8]),
    ) -> Result<()> {
        self.api.create_sticker(guild, fields, file).await.map(drop)
    }

    pub async fn edit_sticker(
        &self,
        guild: &str,
        sticker: &str,
        name: &str,
        tags: &str,
        description: &str,
    ) -> Result<()> {
        let body = serde_json::json!({"name": name, "tags": tags, "description": description});
        self.api.edit_sticker(guild, sticker, &body).await.map(drop)
    }

    pub async fn delete_sticker(&self, guild: &str, sticker: &str) -> Result<()> {
        self.api.delete_sticker(guild, sticker).await
    }

    pub async fn guild_soundboard_sounds(
        &self,
        guild: &str,
    ) -> Result<Vec<server_settings::GuildSoundboardSound>> {
        let sounds = self.api.guild_soundboard_sounds(guild).await?;
        let items = sounds["items"]
            .as_array()
            .or_else(|| sounds.as_array())
            .into_iter()
            .flatten();
        Ok(items
            .filter_map(server_settings::parse_soundboard_sound)
            .collect())
    }

    pub async fn create_soundboard_sound(
        &self,
        guild: &str,
        name: &str,
        sound_data_uri: &str,
        volume: f32,
        emoji_name: Option<&str>,
    ) -> Result<()> {
        let mut body = serde_json::json!({
            "name": name,
            "sound": sound_data_uri,
            "volume": volume,
        });
        if let Some(emoji) = emoji_name.filter(|s| !s.is_empty()) {
            body["emoji_name"] = serde_json::json!(emoji);
        }
        self.api
            .create_soundboard_sound(guild, &body)
            .await
            .map(drop)
    }

    pub async fn edit_soundboard_sound(
        &self,
        guild: &str,
        sound: &str,
        name: &str,
        volume: f32,
        emoji_id: Option<&str>,
        emoji_name: Option<&str>,
    ) -> Result<()> {
        let body = serde_json::json!({
            "name": name,
            "volume": volume,
            "emoji_id": emoji_id,
            "emoji_name": emoji_name,
        });
        self.api
            .edit_soundboard_sound(guild, sound, &body)
            .await
            .map(drop)
    }

    pub async fn delete_soundboard_sound(&self, guild: &str, sound: &str) -> Result<()> {
        self.api.delete_soundboard_sound(guild, sound).await
    }

    /// Pauses invites and DMs for `hours`, or resumes them; gives back when
    /// each pause ends, in Unix seconds.
    pub async fn pause_server(
        &self,
        guild: &str,
        invites: bool,
        dms: bool,
        hours: u8,
    ) -> Result<(Option<u64>, Option<u64>)> {
        let until = (invites || dms).then(|| {
            let end = std::time::SystemTime::now()
                + std::time::Duration::from_secs(u64::from(hours) * 3600);
            chrono::DateTime::<chrono::Utc>::from(end)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        });
        let body = serde_json::json!({
            "invites_disabled_until": until.as_ref().filter(|_| invites),
            "dms_disabled_until": until.as_ref().filter(|_| dms),
            "lockdown_duration_hours": (invites || dms).then_some(hours),
        });
        let incidents = self.api.incident_actions(guild, &body).await?;
        Ok(server_settings::parse_incidents(&incidents))
    }

    pub async fn unban(&self, guild: &str, user: &str) -> Result<()> {
        self.api.unban(guild, user).await
    }

    /// Sets whether a server's moderators need two-factor authentication,
    /// giving the server's settings as they then stand.
    pub async fn set_mfa_level(
        &self,
        guild: &str,
        level: u8,
    ) -> Result<server_settings::GuildSettings> {
        self.api.set_mfa_level(guild, level).await?;
        self.guild_settings(guild).await
    }

    /// Deletes a server, as its owner.
    pub async fn delete_guild(&self, guild: &str) -> Result<()> {
        self.api.delete_guild(guild).await
    }

    /// Gives a server to another member, as its owner: with the code
    /// Discord emailed, or none when two-factor authentication confirms
    /// it.
    pub async fn transfer_guild(&self, guild: &str, owner: &str, code: Option<&str>) -> Result<()> {
        self.api.transfer_guild(guild, owner, code).await
    }

    /// Has Discord email this account the code that gives a server away.
    pub async fn send_guild_pincode(&self, guild: &str) -> Result<()> {
        self.api.send_guild_pincode(guild).await
    }

    pub async fn guild_webhooks(&self, guild: &str) -> Result<Vec<server_settings::Webhook>> {
        let value = self.api.guild_webhooks(guild).await?;
        Ok(server_settings::parse_webhooks(&value))
    }

    pub async fn create_webhook(
        &self,
        channel: &str,
        name: &str,
    ) -> Result<server_settings::Webhook> {
        let value = self.api.create_webhook(channel, name).await?;
        server_settings::parse_webhook(&value)
            .ok_or_else(|| anyhow!("Discord returned a webhook without an id"))
    }

    pub async fn modify_webhook(
        &self,
        webhook: &str,
        name: &str,
        channel: &str,
        avatar: Option<serde_json::Value>,
    ) -> Result<server_settings::Webhook> {
        let mut body = serde_json::json!({ "name": name, "channel_id": channel });
        // Image data, or null for none; left out, it stays.
        if let Some(avatar) = avatar {
            body["avatar"] = avatar;
        }
        let value = self.api.modify_webhook(webhook, &body).await?;
        server_settings::parse_webhook(&value)
            .ok_or_else(|| anyhow!("Discord returned a webhook without an id"))
    }

    pub async fn delete_webhook(&self, webhook: &str) -> Result<()> {
        self.api.delete_webhook(webhook).await
    }

    pub async fn guild_integrations(
        &self,
        guild: &str,
    ) -> Result<Vec<server_settings::Integration>> {
        let value = self.api.guild_integrations(guild).await?;
        Ok(server_settings::parse_integrations(&value))
    }

    pub async fn guild_templates(
        &self,
        guild: &str,
    ) -> Result<Vec<server_settings::GuildTemplate>> {
        let value = self.api.guild_templates(guild).await?;
        Ok(server_settings::parse_templates(&value))
    }

    pub async fn create_guild_template(
        &self,
        guild: &str,
        name: &str,
        description: &str,
    ) -> Result<server_settings::GuildTemplate> {
        let body = serde_json::json!({
            "name": name,
            "description": (!description.is_empty()).then_some(description),
        });
        let value = self.api.create_guild_template(guild, &body).await?;
        server_settings::parse_template(&value)
            .ok_or_else(|| anyhow!("Discord returned a template without a code"))
    }

    pub async fn sync_guild_template(
        &self,
        guild: &str,
        code: &str,
    ) -> Result<server_settings::GuildTemplate> {
        let value = self.api.sync_guild_template(guild, code).await?;
        server_settings::parse_template(&value)
            .ok_or_else(|| anyhow!("Discord returned a template without a code"))
    }

    pub async fn delete_guild_template(&self, guild: &str, code: &str) -> Result<()> {
        self.api.delete_guild_template(guild, code).await
    }

    /// What Roles shows: the server's roles in full and how many members
    /// hold each.
    pub async fn roles_page(&self, guild: &str) -> Result<server_settings::Roles> {
        let (settings, counts) =
            tokio::join!(self.api.guild(guild), self.api.role_member_counts(guild));
        Ok(server_settings::parse_roles_page(&settings?, &counts?))
    }

    /// Refreshes the roles after a role change, which leaves membership counts intact.
    pub async fn roles_without_member_counts(&self, guild: &str) -> Result<server_settings::Roles> {
        let settings = self.api.guild(guild).await?;
        Ok(server_settings::parse_roles_page(&settings, &Value::Null))
    }

    /// How many members hold each role, by role id.
    pub async fn role_member_counts(&self, guild: &str) -> Result<HashMap<String, u64>> {
        let counts = self.api.role_member_counts(guild).await?;
        Ok(server_settings::parse_roles_page(&Value::Null, &counts).counts)
    }
}
