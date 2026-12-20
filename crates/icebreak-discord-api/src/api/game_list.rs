use super::*;

impl Api {
    /// Lists a server's integrations (`GET /guilds/{id}/integrations`).
    pub async fn guild_integrations(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/integrations");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Lists a server's templates (`GET /guilds/{id}/templates`).
    pub async fn guild_templates(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/templates");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Creates a server template (`POST /guilds/{id}/templates`).
    pub async fn create_guild_template(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/templates");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Syncs a server template to the server's current state (`PUT /guilds/{id}/templates/{code}`).
    pub async fn sync_guild_template(&self, guild: &str, code: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/templates/{code}");
        self.json(self.request(Method::PUT, &path)).await
    }

    /// Deletes a server template (`DELETE /guilds/{id}/templates/{code}`).
    pub async fn delete_guild_template(&self, guild: &str, code: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/templates/{code}");
        self.json(self.request(Method::DELETE, &path))
            .await
            .map(drop)
    }

    /// Changes the region of an active private call.
    pub async fn set_call_region(&self, channel: &str, region: &str) -> Result<()> {
        let path = format!("/channels/{channel}/call");
        self.empty(with_json(
            self.request(Method::PATCH, &path),
            &json!({"region": region}),
        ))
        .await
    }

    /// Whether this account may ring the others in a DM, beyond calling them.
    pub async fn ringable(&self, channel: &str) -> Result<bool> {
        let path = format!("/channels/{channel}/call");
        let answer = self.json(self.request(Method::GET, &path)).await?;
        Ok(answer["ringable"].as_bool().unwrap_or(false))
    }

    /// Rings everyone in a DM or group DM call who isn't in it yet.
    pub async fn ring(&self, channel: &str) -> Result<()> {
        let path = format!("/channels/{channel}/call/ring");
        let body = json!({"recipients": null});
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Stops ringing this account for a call, which declines it.
    pub async fn stop_ringing(&self, channel: &str, me: &str) -> Result<()> {
        let path = format!("/channels/{channel}/call/stop-ringing");
        let body = json!({"recipients": [me]});
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Shows `thumbnail`, a JPEG as a data URI, as the preview of this
    /// account's live stream, as Discord's client does every few minutes.
    pub async fn stream_preview(&self, stream_key: &str, thumbnail: &str) -> Result<()> {
        let path = format!("/streams/{stream_key}/preview");
        let body = json!({"thumbnail": thumbnail});
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Discord's own soundboard sounds, which every account may play.
    pub async fn default_soundboard_sounds(
        &self,
    ) -> Result<Vec<icebreak_discord_proto::soundboard::Sound>> {
        let sounds = self
            .json(self.request(Method::GET, "/soundboard-default-sounds"))
            .await?;
        Ok(icebreak_discord_proto::soundboard::parse_all(&sounds))
    }

    /// Plays `sound` in the call `channel`, as Discord's client does: with
    /// its emoji, and its server unless it's one of Discord's own. Discord
    /// sends everyone there VOICE_CHANNEL_EFFECT_SEND, and plays nothing
    /// itself.
    pub async fn send_soundboard_sound(
        &self,
        channel: &str,
        sound: &icebreak_discord_proto::soundboard::Sound,
    ) -> Result<()> {
        let path = format!("/channels/{channel}/send-soundboard-sound");
        let mut body = json!({
            "sound_id": sound.id,
            "emoji_id": sound.emoji_id,
            "emoji_name": sound.emoji_name,
        });
        if let Some(guild) = &sound.guild {
            body["source_guild_id"] = json!(guild);
        }
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Plays this account's join sound, which its settings name, for the
    /// call `channel` it just joined, with one of Discord's emoji
    /// animations, as Discord's client does: premium animations 10 to 15.
    pub async fn custom_call_sound(&self, channel: &str, animation: u32) -> Result<()> {
        let path = format!("/channels/{channel}/custom-call-sounds");
        let body = json!({"animation_type": 0, "animation_id": animation});
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Downloads a file from Discord's CDN or media proxy, or the test
    /// server, refusing anything over `limit` bytes. It waits its turn among
    /// [`DOWNLOADS`].
    pub async fn download(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        allowed(url)?;
        let _turn = self.downloads.acquire().await?;
        self.read_file(url, limit).await
    }

    /// Downloads a file as [`Self::download`] does, without waiting for a
    /// turn: one someone opened, such as the image the viewer shows, which
    /// shouldn't wait behind the previews and avatars a channel asks for.
    pub async fn download_now(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        allowed(url)?;
        self.read_file(url, limit).await
    }

    /// Downloads a file without checking where it is from.
    pub(super) async fn read_file(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        let mut response = self.get_file(url).await?;
        let mut data = Vec::new();
        while let Some(chunk) = self.next_chunk(&mut response).await? {
            data.extend_from_slice(&chunk);
            if data.len() > limit {
                bail!("the file is too large");
            }
        }
        Ok(data)
    }

    /// Downloads a file from Discord's CDN or media proxy into `file` as it
    /// arrives, as [`Self::download`] does, returning its size.
    pub async fn download_into(
        &self,
        url: &str,
        file: &mut std::fs::File,
        limit: u64,
    ) -> Result<u64> {
        use std::io::Write;
        allowed(url)?;
        let mut response = self.get_file(url).await?;
        if response.content_length().is_some_and(|size| size > limit) {
            return Err(TooLarge.into());
        }
        let mut size = 0;
        while let Some(chunk) = self.next_chunk(&mut response).await? {
            size += chunk.len() as u64;
            if size > limit {
                return Err(TooLarge.into());
            }
            file.write_all(&chunk).context("could not keep the file")?;
        }
        file.flush().context("could not keep the file")?;
        Ok(size)
    }

    /// Asks Discord's CDN or media proxy for a file's bytes from `from`, up
    /// to `to` when given, as a browser asks for the part of a video it
    /// plays: an HTTP Range request. A server that doesn't take ranges sends
    /// the whole file, which [`FilePart::start`] tells. Refuses a file over
    /// `limit` bytes.
    pub async fn download_part(
        &self,
        url: &str,
        from: u64,
        to: Option<u64>,
        limit: u64,
    ) -> Result<
        FilePart<
            impl futures_util::Stream<Item = Result<impl std::ops::Deref<Target = [u8]> + Send + use<>>>
            + Send
            + Unpin
            + use<>,
        >,
    > {
        allowed(url)?;
        let range = match to {
            Some(to) => format!("bytes={from}-{}", to.saturating_sub(1)),
            None => format!("bytes={from}-"),
        };
        let response = self
            .send_file(self.http.get(url).header(header::RANGE, range))
            .await?;
        let (start, size) = if response.status() == StatusCode::PARTIAL_CONTENT {
            response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|value| content_range(value.to_str().ok()?))
                .context("Discord sent part of the file without saying which")?
        } else {
            (0, response.content_length())
        };
        if size.is_some_and(|size| size > limit) {
            return Err(TooLarge.into());
        }
        let stall = self.stall;
        let chunks =
            futures_util::stream::unfold(Some((response, start)), move |state| async move {
                let (mut response, at) = state?;
                match tokio::time::timeout(stall, response.chunk()).await {
                    Err(_) => Some((Err(Stalled.into()), None)),
                    Ok(Err(error)) => Some((
                        Err(anyhow::Error::new(error).context("the download stopped")),
                        None,
                    )),
                    Ok(Ok(None)) => None,
                    Ok(Ok(Some(chunk))) => {
                        let at = at + chunk.len() as u64;
                        if at > limit {
                            return Some((Err(TooLarge.into()), None));
                        }
                        Some((Ok(chunk), Some((response, at))))
                    }
                }
            });
        Ok(FilePart {
            start,
            size,
            chunks: Box::pin(chunks),
        })
    }

    /// Asks for a file, giving up if Discord doesn't answer within [`STALL`].
    pub(super) async fn get_file(&self, url: &str) -> Result<Response> {
        self.send_file(self.http.get(url)).await
    }

    /// Sends a request for a file as [`Self::get_file`] does.
    pub(super) async fn send_file(&self, request: RequestBuilder) -> Result<Response> {
        let response = tokio::time::timeout(self.stall, request.send())
            .await
            .map_err(|_| Stalled)?
            .context("could not reach Discord")?;
        if !response.status().is_success() {
            return Err(Refused(response.status()).into());
        }
        Ok(response)
    }

    /// The next part of a file, or none at its end. Discord sending nothing
    /// for [`STALL`] ends the download.
    pub(super) async fn next_chunk(
        &self,
        response: &mut Response,
    ) -> Result<Option<impl std::ops::Deref<Target = [u8]>>> {
        tokio::time::timeout(self.stall, response.chunk())
            .await
            .map_err(|_| Stalled)?
            .context("the download stopped")
    }

    pub(super) async fn json(&self, request: RequestBuilder) -> Result<Value> {
        let response = self.execute(request).await?;
        read_json(response, JSON_LIMIT).await
    }

    /// Like [`Self::json`], returning [`Captcha`] to callers that drive their
    /// own captcha flow (`remote_auth_login`, `accept_invite`).
    pub(super) async fn json_without_captcha(&self, request: RequestBuilder) -> Result<Value> {
        let response = self.send_request(request, true, false).await?;
        read_json(response, JSON_LIMIT).await
    }

    pub(super) async fn empty(&self, request: RequestBuilder) -> Result<()> {
        self.execute(request).await.map(drop)
    }

    /// Sends a request within Discord's rate limits; see [`icebreak_discord_proto::limits`].
    /// A 429 means Discord didn't act on it, so it goes once more after the
    /// wait Discord asks for. When [`Self::with_captcha`] is set, a Discord
    /// hCaptcha refusal opens in the browser and retries with its solution.
    pub(super) async fn execute(&self, request: RequestBuilder) -> Result<Response> {
        self.send_request(request, true, true).await
    }

    /// [`Self::execute`], sent again after a 429 only with `again`, and
    /// solving captchas automatically only with `solve_captcha`.
    pub(super) async fn send_request(
        &self,
        request: RequestBuilder,
        again: bool,
        solve_captcha: bool,
    ) -> Result<Response> {
        let (client, request) = request
            .timeout(std::time::Duration::from_secs(60))
            .build_split();
        let mut request = request.context("could not build the request")?;
        let route = limits::route(request.method(), request.url().path());
        let mut retried = !again;
        let mut captcha_tries = 0usize;
        let captcha_cb = solve_captcha.then_some(self.on_captcha.as_ref()).flatten();
        loop {
            match self.refusals.check() {
                Ok(()) => {}
                Err(Stopped::Unauthorized) => bail!(UNAUTHORIZED),
                Err(Stopped::Refused(wait)) => bail!(
                    "Discord refused too many of Icebreak's requests lately, so Icebreak stopped asking. Try again in {} min.",
                    wait.as_secs().div_ceil(60)
                ),
            }
            let held_from = std::time::Instant::now();
            if let Err(wait) = self.limits.acquire(&route).await {
                self.tell(|| limits::RateNote {
                    route: route.clone(),
                    held: wait,
                    remaining: Some(0),
                    ..limits::RateNote::default()
                });
                bail!(
                    "Discord asks Icebreak to slow down. Try again in {} s.",
                    wait.as_secs()
                );
            }
            let held = held_from.elapsed();
            let backup = if !retried || captcha_cb.is_some() {
                request.try_clone()
            } else {
                None
            };
            let response = client
                .execute(request)
                .await
                .context("Can't reach Discord.")?;
            let status = response.status();
            let linked = !self.token().is_empty();
            if linked {
                self.refusals.answered(status);
            }
            if status == StatusCode::UNAUTHORIZED && linked {
                let body = body(response).await;
                // Discord's answer to a login it no longer takes, rather than
                // to one request.
                if body["code"] == 0 {
                    tracing::warn!("Discord refused the login; Icebreak stops asking");
                    self.refusals.unauthorized();
                }
                return Err(refusal(status, &body));
            }
            if status != StatusCode::TOO_MANY_REQUESTS {
                self.limits.update(&route, response.headers());
                self.tell(|| {
                    let mut note = limits::RateNote {
                        route: route.clone(),
                        held,
                        ..limits::RateNote::default()
                    };
                    note.bucket(response.headers());
                    note
                });
                if status.is_success() {
                    return Ok(response);
                }
                let body = body(response).await;
                if status == StatusCode::BAD_REQUEST
                    && let Some(show) = captcha_cb
                    && let Some(captcha) = Captcha::from_body(&body)
                    && let Some(mut next) = backup
                {
                    if captcha_tries >= captcha::TRIES {
                        bail!("Discord didn't take the captcha. Try again.");
                    }
                    captcha_tries += 1;
                    let page = captcha::Page::serve(&captcha).await?;
                    show(Some(&page.url));
                    let clear = ClearCaptcha(show);
                    let solution = page.solution().await?;
                    drop(clear);
                    let headers = next.headers_mut();
                    headers.remove("x-captcha-key");
                    headers.remove("x-captcha-rqtoken");
                    headers.remove("x-captcha-session-id");
                    for (name, value) in captcha.headers(&solution) {
                        let key = HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes())
                            .context("could not build captcha header name")?;
                        let val = HeaderValue::from_str(value)
                            .context("could not build captcha header value")?;
                        headers.insert(key, val);
                    }
                    request = next;
                    continue;
                }
                return Err(refusal(status, &body));
            }
            let headers = response.headers().clone();
            let body = body(response).await;
            self.limits.limited(&route, &headers, &body);
            self.tell(|| {
                let mut note = limits::RateNote {
                    route: route.clone(),
                    held,
                    refused: Some(limits::sent_seconds(
                        body["retry_after"].as_f64().unwrap_or(1.0),
                        std::time::Duration::ZERO,
                        limits::MAX_WAIT,
                    )),
                    global: body["global"] == true,
                    ..limits::RateNote::default()
                };
                note.bucket(&headers);
                note
            });
            let Some(next) = backup.filter(|_| !retried) else {
                return Err(refusal(status, &body));
            };
            tracing::warn!(
                route,
                "Discord limited a request; sending it again after the wait"
            );
            request = next;
            retried = true;
        }
    }
}

/// What asking for the games Discord detects found.
pub(crate) enum GameList {
    /// The list is as the version asked with.
    Unchanged,
    /// A new list went to the file, with its version.
    Written(Option<String>),
}

// REST only. Media downloads have their own streaming and stall limits.
pub(super) const JSON_LIMIT: usize = 16 * 1024 * 1024;
