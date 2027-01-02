use super::*;

impl Api {
    /// Where to sign in to `kind` to link an account of it; Discord's site
    /// finishes the link and tells the gateway.
    pub async fn authorize_connection(&self, kind: &str) -> Result<String> {
        let path = format!("/connections/{}/authorize", encode(kind));
        let answer = self.json(self.request(Method::GET, &path)).await?;
        answer["url"]
            .as_str()
            .filter(|url| url.starts_with("https://"))
            .map(str::to_owned)
            .context("Discord's answer had no address to sign in at")
    }

    /// The applications this account authorized, the latest authorization
    /// of each.
    pub async fn oauth_tokens(&self) -> Result<Value> {
        self.json(self.request(Method::GET, "/oauth2/tokens")).await
    }

    /// Takes back the authorization `id`.
    pub async fn revoke_oauth_token(&self, id: &str) -> Result<()> {
        let path = format!("/oauth2/tokens/{}", encode(id));
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// A token for the linked Spotify account `id`, which Discord renews.
    pub(crate) async fn spotify_access_token(&self, id: &str) -> Result<String> {
        let path = format!("/users/@me/connections/spotify/{}/access-token", encode(id));
        let answer = self.json(self.request(Method::GET, &path)).await?;
        answer["access_token"]
            .as_str()
            .map(str::to_owned)
            .context("Discord's answer had no token")
    }

    /// Ignores a friend request, cancels one, or ends a friendship.
    pub async fn remove_relationship(&self, user: &str, place: &str) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}");
        let request = self.request(Method::DELETE, &path);
        self.empty(request.header("X-Context-Properties", context(place)))
            .await
    }

    /// Blocks `user`, which ends a friendship or friend request with them.
    pub async fn block(&self, user: &str, place: &str) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}");
        let request = with_json(self.request(Method::PUT, &path), &json!({"type": 2}));
        self.empty(request.header("X-Context-Properties", context(place)))
            .await
    }

    /// Ignores `user`, or stops ignoring them: Discord hides their messages
    /// and quiets their DMs, and they aren't told.
    pub async fn ignore(&self, user: &str, ignore: bool) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}/ignore");
        let method = if ignore { Method::PUT } else { Method::DELETE };
        self.empty(self.request(method, &path)).await
    }

    /// Sets the nickname this account gives a friend, or clears it with an
    /// empty one.
    pub async fn set_friend_nickname(&self, user: &str, nickname: &str) -> Result<()> {
        let path = format!("/users/@me/relationships/{user}");
        let nickname = (!nickname.is_empty()).then_some(nickname);
        let body = json!({"nickname": nickname});
        self.empty(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// This account's note on `user`; empty when it has none.
    pub async fn note(&self, user: &str) -> Result<String> {
        let path = format!("/users/@me/notes/{user}");
        match self.json(self.request(Method::GET, &path)).await {
            Ok(answer) => Ok(answer["note"].as_str().unwrap_or_default().to_owned()),
            // Discord keeps no empty notes.
            Err(error)
                if matches!(
                    error.downcast_ref::<Refused>(),
                    Some(Refused(StatusCode::NOT_FOUND))
                ) =>
            {
                Ok(String::new())
            }
            Err(error) => Err(error),
        }
    }

    /// Sets this account's note on `user`, or removes it with an empty one.
    pub async fn set_note(&self, user: &str, note: &str) -> Result<()> {
        let path = format!("/users/@me/notes/{user}");
        let body = json!({"note": note});
        self.empty(with_json(self.request(Method::PUT, &path), &body))
            .await
    }

    /// Closes a DM, which leaves the DM list until either side writes again.
    pub async fn close_dm(&self, channel: &str) -> Result<()> {
        self.delete_channel_request(channel).await
    }

    /// Leaves a group DM; with `silent`, as its dialog's "Leave without
    /// notifying other members" does, Discord posts no message that this
    /// account left. Discord's client sends `silent` either way.
    pub async fn leave_group(&self, channel: &str, silent: bool) -> Result<()> {
        let path = format!("/channels/{channel}?silent={silent}");
        self.json(self.request(Method::DELETE, &path))
            .await
            .map(drop)
    }

    /// Changes this account's notification settings for a server, or with
    /// [`icebreak_discord_proto::ready::PRIVATE`] its DMs, by `body`, a partial settings
    /// object; see [`icebreak_discord_proto::notifications::Change::body`]. Discord answers
    /// with USER_GUILD_SETTINGS_UPDATE too.
    pub async fn guild_settings(&self, guild: &str, body: &Value) -> Result<()> {
        let path = format!("/users/@me/guilds/{guild}/settings");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
            .map(drop)
    }

    /// Changes this account's settings for one or more servers, never its
    /// DMs, by `body`, `{"guilds": {"<id>": <partial settings>}}`, as
    /// Discord's client does; see [`icebreak_discord_proto::notifications::flags_body`].
    /// Discord answers with USER_GUILD_SETTINGS_UPDATE for each server.
    pub async fn guilds_settings(&self, body: &Value) -> Result<()> {
        self.json(with_json(
            self.request(Method::PATCH, "/users/@me/guilds/settings"),
            body,
        ))
        .await
        .map(drop)
    }

    // A server member's menu: nicknames, roles and moderation. Each fires
    // GUILD_MEMBER_UPDATE, or for a kick GUILD_MEMBER_REMOVE and a ban
    // GUILD_BAN_ADD; see <https://docs.discord.food/resources/guild>.

    /// Sets the nickname of `user` in a server, or with none this account's
    /// own, which takes Change Nickname rather than Manage Nicknames; empty
    /// resets it.
    pub async fn set_member_nick(&self, guild: &str, user: Option<&str>, nick: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{}", user.unwrap_or("@me"));
        let body = json!({"nick": (!nick.is_empty()).then_some(nick)});
        self.empty(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// Changes this account's member object in a server: its nickname and
    /// server avatar, as Discord's per-server profile editor sends them.
    /// Discord answers with the member, and GUILD_MEMBER_UPDATE.
    pub async fn modify_member_me(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/members/@me");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Changes this account's profile in a server: its banner, bio and
    /// pronouns. Discord answers with the profile, and no gateway event.
    pub async fn modify_guild_profile(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/profile/@me");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// A server's onboarding prompts and options (`GET /guilds/{id}/onboarding`).
    pub async fn guild_onboarding(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/onboarding");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Submits this account's onboarding answers (`POST` on initial onboarding,
    /// `PUT` when updating answers later).
    pub async fn submit_onboarding(&self, guild: &str, update: bool, body: &Value) -> Result<()> {
        let path = format!("/guilds/{guild}/onboarding-responses");
        let method = if update { Method::PUT } else { Method::POST };
        self.empty(with_json(self.request(method, &path), body))
            .await
    }

    /// A server's membership verification / rules form
    /// (`GET /guilds/{id}/member-verification?with_guild=false`).
    pub async fn member_verification(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/member-verification?with_guild=false");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Submits this account's membership verification form
    /// (`PUT /guilds/{id}/requests/@me`).
    pub async fn submit_member_verification(&self, guild: &str, body: &Value) -> Result<()> {
        let path = format!("/guilds/{guild}/requests/@me");
        self.empty(with_json(self.request(Method::PUT, &path), body))
            .await
    }

    /// Turns a confirmation into the token a request held back for
    /// two-factor authentication goes again with: `data` is the code, the
    /// password or the backup code, by `method`.
    pub async fn finish_mfa(
        &self,
        ticket: &str,
        method: mfa::Method,
        data: &str,
    ) -> Result<String> {
        let body = json!({"ticket": ticket, "mfa_type": method.name(), "data": data});
        let answer = self
            .json(with_json(self.request(Method::POST, "/mfa/finish"), &body))
            .await?;
        answer["token"]
            .as_str()
            .map(str::to_owned)
            .context("Discord gave no token for the confirmation")
    }

    /// Has Discord text a code for a ticket; it answers with the phone
    /// number it went to, partly hidden.
    pub async fn send_mfa_sms(&self, ticket: &str) -> Result<String> {
        let body = json!({"ticket": ticket});
        let answer = self
            .json(with_json(
                self.request(Method::POST, "/auth/mfa/sms/send"),
                &body,
            ))
            .await?;
        Ok(answer["phone"].as_str().unwrap_or_default().to_owned())
    }

    /// A server's profile, as its settings' Server Profile page and a server
    /// tag's card show it: its name, icon and description, among more.
    pub async fn server_profile(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/profile");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Changes a server's profile, as Server Profile's Save Changes does;
    /// it takes Manage Server. Discord answers with the profile, and
    /// GUILD_UPDATE.
    pub async fn modify_server_profile(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/profile");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// A server's guild object, with its settings.
    pub async fn guild(&self, guild: &str) -> Result<Value> {
        self.json(self.request(Method::GET, &format!("/guilds/{guild}")))
            .await
    }

    /// Changes a server's settings, as Discord's Engagement, Boost Perks and
    /// Safety Setup pages do; it takes Manage Server. Discord answers with
    /// the guild, and GUILD_UPDATE.
    pub async fn modify_guild(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Up to [`BANS_PAGE`] of a server's bans, after a user's id, as Bans
    /// fetches them; it takes Ban Members or View Audit Log.
    pub async fn bans(&self, guild: &str, after: Option<&str>) -> Result<Value> {
        let mut path = format!("/guilds/{guild}/bans?limit={BANS_PAGE}");
        if let Some(after) = after {
            let _ = write!(path, "&after={after}");
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// A server's bans of users named like `query`, or by id, up to 10,
    /// as Bans' search asks; `user_ids` repeats for each.
    pub async fn search_bans(
        &self,
        guild: &str,
        query: Option<&str>,
        user_ids: &[String],
    ) -> Result<Value> {
        let mut path = format!("/guilds/{guild}/bans/search?limit=10");
        if let Some(query) = query {
            let _ = write!(path, "&query={}", encode(query));
        }
        for id in user_ids {
            let _ = write!(path, "&user_ids={}", encode(id));
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// Lifts a ban, as Bans' Revoke Ban does, without a reason; Discord
    /// sends GUILD_BAN_REMOVE.
    pub async fn unban(&self, guild: &str, user: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/bans/{user}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// A page of a server's audit log, newest first: before an entry's id,
    /// by one user, or of one action, as Audit Log asks; it takes View
    /// Audit Log.
    pub async fn audit_log(
        &self,
        guild: &str,
        before: Option<&str>,
        user: Option<&str>,
        action: Option<u16>,
    ) -> Result<Value> {
        let mut path = format!("/guilds/{guild}/audit-logs?limit={AUDIT_PAGE}");
        if let Some(before) = before {
            let _ = write!(path, "&before={}", encode(before));
        }
        if let Some(user) = user {
            let _ = write!(path, "&user_id={}", encode(user));
        }
        if let Some(action) = action {
            let _ = write!(path, "&action_type={action}");
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// The newest entry of a server's audit log for an action done to a
    /// target, or none; it takes View Audit Log.
    pub async fn latest_audit(&self, guild: &str, action: u16, target: &str) -> Result<Value> {
        let target = encode(target);
        let path =
            format!("/guilds/{guild}/audit-logs?limit=1&action_type={action}&target_id={target}");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Members of a server as Members in its settings searches them, a
    /// chunk at a time: `body` is Discord's `members-search` query. Discord
    /// answers 202 while it indexes the server, with how many seconds to
    /// wait before asking again.
    pub async fn search_members(&self, guild: &str, body: &Value) -> Result<MembersSearch> {
        let path = format!("/guilds/{guild}/members-search");
        let response = self
            .execute(with_json(self.request(Method::POST, &path), body))
            .await?;
        let indexing = response.status() == StatusCode::ACCEPTED;
        let body = read_json(response, JSON_LIMIT).await?;
        Ok(if indexing {
            MembersSearch::Indexing(body["retry_after"].as_f64().unwrap_or(5.0))
        } else {
            MembersSearch::Found(body)
        })
    }

    /// A server's invites, as Invites in its settings lists them; it takes
    /// Manage Server.
    pub async fn guild_invites(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/invites");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Revokes an invite, as Invites' X does.
    pub async fn revoke_invite(&self, code: &str) -> Result<()> {
        let path = format!("/invites/{}", encode(code));
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// A server's custom emoji, each with who uploaded it, as Emoji in its
    /// settings lists them.
    pub async fn guild_emojis(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/emojis");
        self.json(self.request(Method::GET, &path)).await
    }

    /// A server's preview: its name, its icon, how many of its members are
    /// online, and the features it lists, as Discord's client asks for a
    /// server's card.
    pub async fn guild_preview(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/preview");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Adds a custom emoji: `image` is a data URI. Discord answers with
    /// the emoji.
    pub async fn create_emoji(&self, guild: &str, name: &str, image: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/emojis");
        let body = json!({"name": name, "image": image});
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Renames a custom emoji, as Emoji's name field does.
    pub async fn rename_emoji(&self, guild: &str, emoji: &str, name: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/emojis/{emoji}");
        let body = json!({ "name": name });
        self.json(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    pub async fn delete_emoji(&self, guild: &str, emoji: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/emojis/{emoji}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Discord's default sticker packs, as its own client offers them:
    /// every account has them, so it takes no permission.
    pub async fn sticker_packs(&self) -> Result<Value> {
        self.json(self.request(Method::GET, "/sticker-packs")).await
    }

    /// A server's stickers, each with who uploaded it.
    pub async fn guild_stickers(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/stickers");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Uploads a sticker as Discord's client does: a form with `name`,
    /// `tags`, `description` and the file, in that order. Discord answers
    /// with the sticker.
    pub async fn create_sticker(
        &self,
        guild: &str,
        fields: [(&str, &str); 3],
        file: (&str, &str, &[u8]),
    ) -> Result<Value> {
        let path = format!("/guilds/{guild}/stickers");
        let (content_type, body) = form(&fields, file);
        self.json(
            self.request(Method::POST, &path)
                .header(header::CONTENT_TYPE, content_type)
                .body(body),
        )
        .await
    }

    /// Changes a sticker's name, related emoji and description; its file
    /// stays.
    pub async fn edit_sticker(&self, guild: &str, sticker: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/stickers/{sticker}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    pub async fn delete_sticker(&self, guild: &str, sticker: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/stickers/{sticker}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// A server's soundboard sounds, wrapped in `{"items": [...]}`.
    pub async fn guild_soundboard_sounds(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/soundboard-sounds");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Uploads a new soundboard sound (`name`, base64 data URI `sound`,
    /// optional `volume`, `emoji_id`, `emoji_name`).
    pub async fn create_soundboard_sound(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/soundboard-sounds");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Updates a soundboard sound's name, volume, or emoji.
    pub async fn edit_soundboard_sound(
        &self,
        guild: &str,
        sound: &str,
        body: &Value,
    ) -> Result<Value> {
        let path = format!("/guilds/{guild}/soundboard-sounds/{sound}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Deletes a server's soundboard sound.
    pub async fn delete_soundboard_sound(&self, guild: &str, sound: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/soundboard-sounds/{sound}");
        self.empty(self.request(Method::DELETE, &path)).await
    }
}
