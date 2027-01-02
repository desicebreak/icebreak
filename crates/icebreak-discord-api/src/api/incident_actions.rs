use super::*;

impl Api {
    /// Pauses a server's invites or DMs until a time, or resumes them, as
    /// Security Actions does: `body` has `invites_disabled_until`,
    /// `dms_disabled_until` and `lockdown_duration_hours`. Discord answers
    /// with the server's `incidents_data`, and GUILD_UPDATE.
    pub async fn incident_actions(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/incident-actions");
        self.json(with_json(self.request(Method::PUT, &path), body))
            .await
    }

    /// Whether a server's moderators need two-factor authentication, 1, or
    /// not, 0; only its owner may, with two-factor authentication on.
    /// Discord answers with `{level}`.
    pub async fn set_mfa_level(&self, guild: &str, level: u8) -> Result<Value> {
        let path = format!("/guilds/{guild}/mfa");
        self.json(with_json(
            self.request(Method::POST, &path),
            &json!({ "level": level }),
        ))
        .await
    }

    /// Deletes a server, as only its owner may.
    pub async fn delete_guild(&self, guild: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/delete");
        self.empty(self.request(Method::POST, &path)).await
    }

    /// Gives a server to `owner`, with the code emailed for it, or none
    /// when two-factor authentication confirms it instead.
    pub async fn transfer_guild(&self, guild: &str, owner: &str, code: Option<&str>) -> Result<()> {
        let path = format!("/guilds/{guild}");
        self.empty(with_json(
            self.request(Method::PATCH, &path),
            &json!({ "owner_id": owner, "code": code }),
        ))
        .await
    }

    /// Has Discord email the owner a code to give the server away.
    pub async fn send_guild_pincode(&self, guild: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/pincode");
        self.empty(self.request(Method::PUT, &path)).await
    }

    /// How many members hold each role, by role id.
    pub async fn role_member_counts(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles/member-counts");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Makes a role with `body`'s fields; it takes Manage Roles. Discord
    /// answers with the role, and GUILD_ROLE_CREATE.
    pub async fn create_role(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Changes a role with `body`'s fields. Discord answers with the role,
    /// and GUILD_ROLE_UPDATE.
    pub async fn modify_role(&self, guild: &str, role: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles/{role}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Moves roles, `[{"id", "position"}, ...]`. Discord answers with every
    /// role, and GUILD_ROLE_UPDATE for each moved.
    pub async fn move_roles(&self, guild: &str, positions: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles");
        self.json(with_json(self.request(Method::PATCH, &path), positions))
            .await
    }

    /// Deletes a role, and GUILD_ROLE_DELETE follows.
    pub async fn delete_role(&self, guild: &str, role: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/roles/{role}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// The ids of up to 100 members holding a role.
    pub async fn role_member_ids(&self, guild: &str, role: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles/{role}/member-ids");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Gives a role to these members at once, as Add Members does.
    pub async fn add_role_members(
        &self,
        guild: &str,
        role: &str,
        members: &[String],
    ) -> Result<Value> {
        let path = format!("/guilds/{guild}/roles/{role}/members");
        let body = json!({ "member_ids": members });
        self.json(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// Sets a member's roles, all of them, as Manage Members' remove does.
    pub async fn set_member_roles(&self, guild: &str, user: &str, roles: &[String]) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{user}");
        let body = json!({ "roles": roles });
        self.empty(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }

    /// Changes this account's user: its display name and avatar, as
    /// Discord's profile editor sends them. Discord answers with the user,
    /// and USER_UPDATE.
    pub async fn modify_me(&self, body: &Value) -> Result<Value> {
        self.json(with_json(self.request(Method::PATCH, "/users/@me"), body))
            .await
    }

    /// Changes this account's main profile: its bio, pronouns, banner and
    /// banner colour. Discord answers with the profile, and USER_UPDATE.
    pub async fn modify_profile_me(&self, body: &Value) -> Result<Value> {
        self.json(with_json(
            self.request(Method::PATCH, "/users/@me/profile"),
            body,
        ))
        .await
    }

    /// Chooses the server whose tag this account wears, or none, as Discord's
    /// profile editor saves it. USER_UPDATE follows.
    pub async fn set_server_tag(&self, server: Option<&str>) -> Result<()> {
        let body = serde_json::json!({
            "identity_guild_id": server,
            "identity_enabled": server.is_some(),
        });
        self.empty(with_json(
            self.request(Method::PUT, "/users/@me/clan"),
            &body,
        ))
        .await
    }

    /// Changes a member's voice state, as the voice menu does: `mute` and
    /// `deaf` for the server's, and `channel_id` to move them, which with
    /// null disconnects them. Discord answers with the member, and
    /// VOICE_STATE_UPDATE.
    pub async fn modify_member_voice(&self, guild: &str, user: &str, body: &Value) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{user}");
        self.empty(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Gives a member a role, or with `add` false takes it away.
    pub async fn member_role(&self, guild: &str, user: &str, role: &str, add: bool) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{user}/roles/{role}");
        let method = if add { Method::PUT } else { Method::DELETE };
        self.empty(self.request(method, &path)).await
    }

    /// Times a member out until `until`, an ISO 8601 time at most 28 days
    /// away, or with none ends their timeout.
    pub async fn time_out(
        &self,
        guild: &str,
        user: &str,
        until: Option<&str>,
        reason: &str,
    ) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{user}");
        let body = json!({"communication_disabled_until": until});
        let request = with_json(self.request(Method::PATCH, &path), &body);
        self.empty(audit_reason(request, reason)).await
    }

    /// Removes a member from a server; they may join again with an invite.
    pub async fn kick(&self, guild: &str, user: &str, reason: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/members/{user}");
        self.empty(audit_reason(self.request(Method::DELETE, &path), reason))
            .await
    }

    /// Bans a member, deleting what they wrote in the last `delete_seconds`,
    /// up to a week.
    pub async fn ban(
        &self,
        guild: &str,
        user: &str,
        delete_seconds: u32,
        reason: &str,
    ) -> Result<()> {
        let path = format!("/guilds/{guild}/bans/{user}");
        let body = json!({"delete_message_seconds": delete_seconds.min(MAX_BAN_DELETE)});
        let request = with_json(self.request(Method::PUT, &path), &body);
        self.empty(audit_reason(request, reason)).await
    }

    /// Makes an invite to a server's channel that lasts `max_age` seconds,
    /// 0 for good, and works `max_uses` times, 0 for any number, as
    /// Discord's invite dialog asks; its code.
    pub async fn create_invite(
        &self,
        channel: &str,
        max_age: u32,
        max_uses: u32,
    ) -> Result<String> {
        let path = format!("/channels/{channel}/invites");
        let body = json!({"max_age": max_age, "max_uses": max_uses, "temporary": false});
        self.invite(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Makes an invite to a server's channel for one person, as Discord's
    /// Invite to Server does: it works once and lasts Discord's default of
    /// a day, and `unique` asks for a new one rather than a similar one
    /// reused; its code.
    pub async fn create_invite_once(&self, channel: &str) -> Result<String> {
        let path = format!("/channels/{channel}/invites");
        let body = json!({"max_uses": 1, "unique": true});
        let request = with_json(self.request(Method::POST, &path), &body)
            .header("X-Context-Properties", context("User Invite Context Menu"));
        self.invite(request).await
    }

    /// The code of the invite a request made.
    pub(super) async fn invite(&self, request: RequestBuilder) -> Result<String> {
        let response = self.execute(request).await?;
        // Discord answers 204, with nothing, when the server paused invites.
        if response.status() == StatusCode::NO_CONTENT {
            bail!("This server has paused invites.");
        }
        let invite = read_json(response, JSON_LIMIT).await?;
        invite["code"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("Discord made no invite."))
    }

    /// An invite, as Discord's client asks before joining by it: with the
    /// server's member and online counts, when it expires and what joining
    /// would let this account do. `typed` is what someone typed into Join a
    /// Server, which the client sends along.
    pub async fn resolve_invite(&self, code: &str, typed: Option<&str>) -> Result<Value> {
        let mut path = format!(
            "/invites/{}?with_counts=true&with_expiration=true&with_permissions=true",
            encode(code)
        );
        if let Some(typed) = typed {
            let _ = write!(path, "&inputValue={}", encode(typed));
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// A server's scheduled event, with how many people are interested
    /// in it, as Discord's client asks before showing it.
    pub async fn scheduled_event(&self, guild: &str, event: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/scheduled-events/{event}?with_user_count=true");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Makes a scheduled event in a server, `body` as
    /// [`scheduled_event::create_body`] gives it.
    pub async fn create_scheduled_event(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/scheduled-events");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// This account's scheduled-event subscriptions in a server.
    pub async fn own_scheduled_events(&self, guild: &str) -> Result<Value> {
        let path = format!("/users/@me/scheduled-events?guild_ids={guild}");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Marks this account interested in a server's scheduled event, or
    /// no longer interested in it.
    pub async fn set_scheduled_event_interest(
        &self,
        guild: &str,
        event: &str,
        interested: bool,
    ) -> Result<()> {
        let path = format!("/guilds/{guild}/scheduled-events/{event}/users/@me");
        let request = if interested {
            with_json(
                self.request(Method::PUT, &path),
                &json!({ "response": scheduled_event::INTERESTED }),
            )
        } else {
            self.request(Method::DELETE, &path)
        };
        self.empty(request).await
    }

    /// A gift code, with the subscription plan it grants, as Discord's
    /// client asks for a gift link in a message: without the SKU's
    /// application, which Icebreak doesn't show.
    pub async fn gift_code(&self, code: &str) -> Result<Value> {
        let path = format!(
            "/entitlements/gift-codes/{}?with_application=false&with_subscription_plan=true",
            encode(code)
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// Redeems a gift code for this account, in the channel its link was
    /// opened in when it was one, as Discord's client sends it without a
    /// payment source; the entitlement it grants.
    pub async fn redeem_gift_code(&self, code: &str, channel: Option<&str>) -> Result<Value> {
        let path = format!("/entitlements/gift-codes/{}/redeem", encode(code));
        let body = json!({"channel_id": channel, "gateway_checkout_context": null});
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// What authorizing an application would do, as Discord's client asks
    /// before showing it; `query` is [`icebreak_discord_proto::oauth::Request::preview_query`].
    pub async fn oauth_preview(&self, query: &str) -> Result<Value> {
        let path = format!("/oauth2/authorize?{query}");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Authorizes an application, with the query
    /// [`icebreak_discord_proto::oauth::Request::authorize_query`] makes, in the server
    /// `guild` when it installs to one, with a bot's `permissions`; the
    /// answer says where Discord sends the person next.
    pub async fn authorize_oauth(
        &self,
        query: &str,
        user_install: bool,
        guild: Option<&str>,
        permissions: Option<u64>,
    ) -> Result<Value> {
        let path = format!("/oauth2/authorize?{query}");
        let body = json!({
            "authorize": true,
            "integration_type": u64::from(user_install),
            "guild_id": guild,
            "permissions": permissions.map(|bits| bits.to_string()),
        });
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Joins a server by an invite, from this gateway `session`, as
    /// Discord's client does; `context` says where, as
    /// [`icebreak_discord_proto::invite::Preview::context`] makes it. Discord may ask for a
    /// [`Captcha`] first, whose solution goes with the next try.
    pub async fn accept_invite(
        &self,
        code: &str,
        session: &str,
        context: &Value,
        solved: Option<(&Captcha, &str)>,
    ) -> Result<Value> {
        let path = format!("/invites/{}", encode(code));
        let body = json!({"session_id": session});
        let mut request = with_json(self.request(Method::POST, &path), &body)
            .header("X-Context-Properties", encoded_context(context));
        if let Some((captcha, solution)) = solved {
            for (name, value) in captcha.headers(solution) {
                request = request.header(name, value);
            }
        }
        self.json_without_captcha(request).await
    }

    /// Voice regions offered globally or for a particular guild.
    pub async fn voice_regions(&self, guild: Option<&str>) -> Result<Value> {
        let path = guild.map_or_else(
            || "/voice/regions".to_owned(),
            |guild| format!("/guilds/{guild}/regions"),
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// A channel object, as `GET /channels/{id}` gives it.
    pub async fn channel(&self, channel: &str) -> Result<Value> {
        let path = format!("/channels/{channel}");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Makes a channel or category in a server from `body`, a channel
    /// object's fields; the new channel object. Discord sends CHANNEL_CREATE.
    pub async fn create_channel(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/channels");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Applies notification settings and accepts a thread member or 204.
    pub async fn thread_settings(&self, thread: &str, body: &Value) -> Result<()> {
        let path = format!("/channels/{thread}/thread-members/@me/settings");
        self.empty(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Changes a channel's or category's fields that `body` names; Discord
    /// sends CHANNEL_UPDATE.
    pub async fn edit_channel(&self, channel: &str, body: &Value) -> Result<()> {
        let path = format!("/channels/{channel}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
            .map(drop)
    }

    /// Moves a server's channels and categories, `[{"id", "position",
    /// "parent_id", "lock_permissions"}, ...]`, the last two optional;
    /// Discord sends CHANNEL_UPDATE for each that changed.
    pub async fn move_channels(&self, guild: &str, moves: &Value) -> Result<()> {
        let path = format!("/guilds/{guild}/channels");
        self.empty(with_json(self.request(Method::PATCH, &path), moves))
            .await
    }

    /// Deletes a server's channel or category for good; Discord sends
    /// CHANNEL_DELETE, and moves a category's channels out of it.
    pub async fn delete_channel(&self, channel: &str) -> Result<()> {
        self.delete_channel_request(channel).await
    }

    pub(super) async fn delete_channel_request(&self, channel: &str) -> Result<()> {
        let path = format!("/channels/{channel}");
        self.json(self.request(Method::DELETE, &path))
            .await
            .map(drop)
    }

    /// Sets a role's or member's overwrite in a channel or category, as
    /// Channel Permissions saves each one; Discord sends CHANNEL_UPDATE.
    pub async fn put_overwrite(&self, channel: &str, id: &str, body: &Value) -> Result<()> {
        let path = format!("/channels/{channel}/permissions/{id}");
        self.empty(with_json(self.request(Method::PUT, &path), body))
            .await
    }

    /// Takes a role's or member's overwrite off a channel or category;
    /// Discord sends CHANNEL_UPDATE.
    pub async fn delete_overwrite(&self, channel: &str, id: &str) -> Result<()> {
        let path = format!("/channels/{channel}/permissions/{id}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Leaves a server, as a member rather than one lurking in it.
    pub async fn leave_guild(&self, guild: &str) -> Result<()> {
        let path = format!("/users/@me/guilds/{guild}");
        self.empty(with_json(
            self.request(Method::DELETE, &path),
            &json!({"lurking": false}),
        ))
        .await
    }

    /// Lists a server's webhooks (`GET /guilds/{id}/webhooks`).
    pub async fn guild_webhooks(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/webhooks");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Creates an incoming webhook in a channel (`POST /channels/{id}/webhooks`).
    pub async fn create_webhook(&self, channel: &str, name: &str) -> Result<Value> {
        let path = format!("/channels/{channel}/webhooks");
        self.json(with_json(
            self.request(Method::POST, &path),
            &json!({ "name": name }),
        ))
        .await
    }

    /// Renames a webhook or moves it to another channel
    /// (`PATCH /webhooks/{id}`). Discord answers with the webhook.
    pub async fn modify_webhook(&self, webhook: &str, body: &Value) -> Result<Value> {
        let path = format!("/webhooks/{webhook}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Deletes a webhook (`DELETE /webhooks/{id}`).
    pub async fn delete_webhook(&self, webhook: &str) -> Result<()> {
        let path = format!("/webhooks/{webhook}");
        self.empty(self.request(Method::DELETE, &path)).await
    }
}
