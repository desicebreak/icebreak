use super::*;

impl Api {
    pub fn new(token: String) -> Result<Self> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let http = icebreak_discord_proto::net::with_proxy(Client::builder())
            .user_agent(client::user_agent())
            .cookie_provider(crate::cookies::jar())
            .connect_timeout(std::time::Duration::from_secs(15))
            // Requests to a host share one HTTP/2 connection. While some are
            // waiting, a ping that goes unanswered closes it, so the next
            // request opens a new one rather than waiting on a lost one.
            .http2_keep_alive_interval(std::time::Duration::from_secs(10))
            .http2_keep_alive_timeout(std::time::Duration::from_secs(10))
            .build()
            .context("could not set up HTTPS")?;
        let base = match client::test_server() {
            Some(server) => format!("{server}/api/v9"),
            None => API.to_owned(),
        };
        Ok(Self {
            http,
            token: std::sync::Arc::new(RwLock::new(token)),
            base,
            limits: std::sync::Arc::default(),
            refusals: std::sync::Arc::default(),
            downloads: std::sync::Arc::new(tokio::sync::Semaphore::new(DOWNLOADS)),
            asker: None,
            stall: STALL,
            on_captcha: None,
        })
    }

    /// Opens Discord's captchas in the browser automatically on any request
    /// that doesn't drive its own captcha loop: `on_captcha(Some(url))` shows
    /// the local challenge page and `on_captcha(None)` signals it finished.
    pub fn with_captcha(
        mut self,
        on_captcha: impl Fn(Option<&str>) + Send + Sync + 'static,
    ) -> Self {
        self.on_captcha = Some(Arc::new(on_captcha));
        self
    }

    /// The same API, its requests made for `asker`: the login, the limits and
    /// the downloads are the one Icebreak has, so what a plugin asks counts
    /// against the same buckets, and each request tells the asker how it met
    /// them.
    pub fn asking_for(&self, asker: limits::Asker) -> Self {
        Self {
            http: self.http.clone(),
            token: std::sync::Arc::clone(&self.token),
            base: self.base.clone(),
            limits: std::sync::Arc::clone(&self.limits),
            refusals: std::sync::Arc::clone(&self.refusals),
            downloads: std::sync::Arc::clone(&self.downloads),
            asker: Some(asker),
            on_captcha: self.on_captcha.clone(),
            stall: self.stall,
        }
    }

    /// Tells the asker, if there is one, how a request met the limits.
    pub(super) fn tell(&self, note: impl FnOnce() -> limits::RateNote) {
        if let Some(asker) = &self.asker {
            (asker.tell)(note());
        }
    }

    /// Without a login, for linking one.
    pub fn anonymous() -> Result<Self> {
        Self::new(String::new())
    }

    /// Reads the web client's current build number from its page, as a
    /// browser loads that page before the client connects, and keeps it on
    /// disk for the next start. Once a run is enough; until then, and if the
    /// page can't be read, Icebreak sends the last one it knew.
    pub async fn learn_build_number(&self) {
        /// The page sets it near the top; the whole page is about 75 KiB.
        const READ: usize = 256 << 10;
        if client::test_server().is_some() || client::knows_build_number() {
            return;
        }
        let read = async {
            let mut response = self
                .http
                .get(WEB_APP)
                .header(header::ACCEPT, "text/html")
                .send()
                .await?
                .error_for_status()?;
            let mut page = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                page.extend_from_slice(&chunk);
                if client::learn_build_number(&page) || page.len() >= READ {
                    break;
                }
            }
            anyhow::Ok(())
        };
        match tokio::time::timeout(std::time::Duration::from_secs(10), read).await {
            Ok(Ok(())) if client::knows_build_number() => {
                let number = client::known_build_number();
                let _ =
                    tokio::task::spawn_blocking(move || crate::cache::keep_build_number(number))
                        .await;
            }
            Ok(Ok(())) => tracing::warn!("Discord's web page gave no build number"),
            Ok(Err(error)) => tracing::warn!(%error, "could not read Discord's web page"),
            Err(_) => tracing::warn!("Discord's web page didn't load"),
        }
    }

    pub(super) fn request(&self, method: Method, path: &str) -> RequestBuilder {
        // Only the API gets the client's description, as in the web client;
        // it changes through a run, so each request makes it again. The
        // web client sends its language and time zone with every request
        // too, and a request without them looks less like it.
        let request = self
            .http
            .request(method, format!("{}{path}", self.base))
            .header("X-Super-Properties", client::super_properties())
            .header(header::ACCEPT_LANGUAGE, client::ACCEPT_LANGUAGE)
            .header("X-Discord-Locale", client::LOCALE);
        let request = match client::timezone() {
            Some(zone) => request.header("X-Discord-Timezone", zone),
            None => request,
        };
        // A request sent again once confirmed carries what confirmed it.
        let request = match mfa::token() {
            Some(confirmed) => request.header("X-Discord-MFA-Authorization", confirmed),
            None => request,
        };
        let token = self.token();
        if token.is_empty() {
            return request;
        }
        request.header(header::AUTHORIZATION, token.as_str())
    }

    pub(super) fn token(&self) -> std::sync::RwLockReadGuard<'_, String> {
        self.token
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn current_token(&self) -> String {
        self.token().clone()
    }

    /// Asks with `token` from now on: Discord refreshed the login to it.
    pub fn relogin(&self, token: &str) {
        token.clone_into(
            &mut self
                .token
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
    }

    /// Trades a remote login's ticket for the login, encrypted with the key
    /// that started it, in base64; see [`crate::remote_auth`]. Discord may
    /// ask for a [`Captcha`] first, whose solution goes with the next try.
    pub async fn remote_auth_login(
        &self,
        ticket: &str,
        solved: Option<(&Captcha, &str)>,
    ) -> Result<String> {
        let body = json!({"ticket": ticket});
        let mut request = self.request(Method::POST, "/users/@me/remote-auth/login");
        if let Some((captcha, solution)) = solved {
            for (name, value) in captcha.headers(solution) {
                request = request.header(name, value);
            }
        }
        let answer = self.json_without_captcha(with_json(request, &body)).await?;
        answer["encrypted_token"]
            .as_str()
            .map(str::to_owned)
            .context("Discord didn't hand over the login.")
    }

    /// Ends this login's session on Discord, as signing out of the web client
    /// does. The token stops working.
    pub async fn logout(&self) -> Result<()> {
        let body = json!({"provider": null, "voip_provider": null});
        self.empty(with_json(self.request(Method::POST, "/auth/logout"), &body))
            .await
    }

    /// The account the token belongs to.
    pub async fn me(&self) -> Result<User> {
        let body = self.json(self.request(Method::GET, "/users/@me")).await?;
        serde_json::from_value(body).context("could not understand Discord's answer")
    }

    /// Streams the games Discord detects to `file`, so no whole copy of the
    /// list sits in memory. As Discord's desktop client does, it asks the
    /// CDN, which answers without the list when `etag` is still its version.
    pub(crate) async fn detectable_games(
        &self,
        file: std::fs::File,
        etag: Option<&str>,
    ) -> Result<GameList> {
        use tokio::io::AsyncWriteExt;
        const LIMIT: u64 = 32 * 1024 * 1024;
        let mut request = self.http.get(format!(
            "{}/detectables/games-v1.json",
            icebreak_discord_proto::ready::cdn()
        ));
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        let mut response = request.send().await.context("Can't reach Discord.")?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(GameList::Unchanged);
        }
        if !response.status().is_success() {
            return Err(Refused(response.status()).into());
        }
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|etag| etag.to_str().ok())
            .map(str::to_owned);
        let mut file = tokio::fs::File::from_std(file);
        let mut size = 0;
        while let Some(chunk) = response.chunk().await? {
            size += chunk.len() as u64;
            if size > LIMIT {
                bail!("game catalogue exceeds 32 MiB");
            }
            file.write_all(&chunk).await?;
        }
        file.flush().await?;
        Ok(GameList::Written(etag))
    }

    /// The application a game's Rich Presence names, for its name, as the
    /// desktop client asks when a game connects.
    #[cfg(any(target_os = "linux", windows))]
    pub(crate) async fn rpc_application(&self, id: &str) -> Result<Value> {
        let path = format!("/oauth2/applications/{id}/rpc");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Discord's media proxy's names for images a game's Rich Presence gives
    /// by address, as the desktop client asks for them; a plugin's activity
    /// names its pictures the same way.
    pub(crate) async fn rpc_external_assets(&self, id: &str, urls: &[&str]) -> Result<Value> {
        let path = format!("/applications/{id}/external-assets");
        self.json(with_json(
            self.request(Method::POST, &path),
            &json!({"urls": urls}),
        ))
        .await
    }

    /// The images an application uploaded, by name, for its Rich Presence.
    pub(crate) async fn rpc_assets(&self, id: &str) -> Result<Value> {
        let path = format!("/oauth2/applications/{id}/assets");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Up to [`PAGE`] messages of a channel, newest first, as [`Span`] says.
    pub async fn messages(&self, channel: &str, span: Span<'_>) -> Result<Vec<Value>> {
        let mut path = format!("/channels/{channel}/messages?limit={PAGE}");
        let from = match span {
            Span::Latest => None,
            Span::Before(id) => Some(("before", id)),
            Span::After(id) => Some(("after", id)),
            Span::Around(id) => Some(("around", id)),
        };
        if let Some((side, id)) = from {
            let _ = write!(path, "&{side}={id}");
        }
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(messages) => Ok(messages),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// A channel's newest `limit` messages, newest first, as a glance at it
    /// takes them: no read acknowledgement goes with them.
    pub async fn newest(&self, channel: &str, limit: usize) -> Result<Vec<Value>> {
        let path = format!("/channels/{channel}/messages?limit={limit}");
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(messages) => Ok(messages),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// Up to `limit` of a channel's messages right after `after`, newest
    /// first, as the inbox's unread messages take them: no read
    /// acknowledgement goes with them.
    pub async fn after(&self, channel: &str, after: &str, limit: usize) -> Result<Vec<Value>> {
        let path = format!("/channels/{channel}/messages?limit={limit}&after={after}");
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(messages) => Ok(messages),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// A message of a channel, or none once it's gone. User accounts can't
    /// ask for one message by its id, so this asks as Discord's client does,
    /// for the one around it, which is another message when it's gone.
    pub async fn message(&self, channel: &str, id: &str) -> Result<Option<Value>> {
        let path = format!("/channels/{channel}/messages?limit=1&around={id}");
        match self.json(self.request(Method::GET, &path)).await? {
            Value::Array(messages) => Ok(messages
                .into_iter()
                .find(|message| message["id"].as_str() == Some(id))),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// The signed-in account uses a bot's message component, submits its
    /// modal, runs an app's command or asks for an autocomplete's choices.
    /// Discord acknowledges this request before the app responds over the
    /// gateway; a successful HTTP response alone is not the app's result.
    /// Files go uploaded first, named in the body's `data.attachments`.
    ///
    /// After a 429 it goes again once, as Discord's client sends commands
    /// and forms again, only with `again`: the client drops a click or an
    /// autocomplete that was limited.
    pub async fn interact(&self, body: &Value, again: bool) -> Result<()> {
        let request = with_json(self.request(Method::POST, "/interactions"), body);
        self.send_request(request, again, true).await.map(drop)
    }

    /// Sends a message, as a reply when `options` names one in the same
    /// channel, with uploaded files.
    pub async fn send(
        &self,
        guild: Option<&str>,
        channel: &str,
        content: &str,
        options: Sending<'_>,
        uploads: &[Upload],
    ) -> Result<Value> {
        let mut body = message_body(content, options.nonce);
        if options.silent {
            body["flags"] = SUPPRESS_NOTIFICATIONS.into();
        }
        if !uploads.is_empty() {
            body["attachments"] = attachments(uploads);
        }
        reply_to(&mut body, guild, channel, &options);
        let path = format!("/channels/{channel}/messages");
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Sends a Discord voice message (`IS_VOICE_MESSAGE` flag `1 << 13`) with
    /// its uploaded Ogg Opus attachment, duration in seconds, and base64 waveform.
    pub async fn send_voice_message(
        &self,
        guild: Option<&str>,
        channel: &str,
        upload: &Upload,
        duration_secs: f32,
        waveform_b64: &str,
        options: Sending<'_>,
    ) -> Result<Value> {
        let mut body = message_body("", options.nonce);
        let mut flags = IS_VOICE_MESSAGE;
        if options.silent {
            flags |= SUPPRESS_NOTIFICATIONS;
        }
        body["flags"] = flags.into();
        body["attachments"] = json!([{
            "id": "0",
            "filename": upload.filename,
            "uploaded_filename": upload.uploaded_filename,
            "duration_secs": duration_secs,
            "waveform": waveform_b64,
        }]);
        reply_to(&mut body, guild, channel, &options);
        let path = format!("/channels/{channel}/messages");
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Posts a poll, a message with nothing else.
    pub async fn send_poll(&self, channel: &str, poll: &NewPoll, nonce: &str) -> Result<Value> {
        let mut body = message_body("", nonce);
        body["poll"] = poll.body();
        let path = format!("/channels/{channel}/messages");
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Posts a sticker, a message with nothing else, as Discord's client
    /// does when a sticker is clicked in its picker: as a reply when
    /// `options` names one, as its composer's send does.
    pub async fn send_sticker(
        &self,
        guild: Option<&str>,
        channel: &str,
        sticker: &str,
        options: Sending<'_>,
    ) -> Result<Value> {
        let mut body = message_body("", options.nonce);
        body["sticker_ids"] = json!([sticker]);
        reply_to(&mut body, guild, channel, &options);
        let path = format!("/channels/{channel}/messages");
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Sends a message of text alone from somewhere other than the
    /// composer, saying where as Discord's client does: `context_menu` for
    /// the link Invite to Server sends, `forwarding` for the message added
    /// to a forward.
    pub async fn send_from(
        &self,
        place: &str,
        channel: &str,
        content: &str,
        nonce: &str,
        silent: bool,
    ) -> Result<Value> {
        let mut body = message_body(content, nonce);
        if silent {
            body["flags"] = SUPPRESS_NOTIFICATIONS.into();
        }
        let path = format!("/channels/{channel}/messages");
        let request = with_json(self.request(Method::POST, &path), &body)
            .header("X-Context-Properties", context(place));
        self.json(request).await
    }

    /// Forwards message `id` of `channel`, in server `guild` if any, to
    /// `target`, as Discord's client does: a message with no content of its
    /// own whose reference is a forward. Discord copies the original into
    /// it.
    pub async fn forward(
        &self,
        guild: Option<&str>,
        channel: &str,
        id: &str,
        target: &str,
        nonce: &str,
        silent: bool,
    ) -> Result<Value> {
        let mut body = message_body("", nonce);
        if silent {
            body["flags"] = SUPPRESS_NOTIFICATIONS.into();
        }
        body["message_reference"] = json!({
            "guild_id": guild,
            "channel_id": channel,
            "message_id": id,
            "type": FORWARD,
        });
        let path = format!("/channels/{target}/messages");
        let request = with_json(self.request(Method::POST, &path), &body)
            .header("X-Context-Properties", context("forwarding"));
        self.json(request).await
    }
}
