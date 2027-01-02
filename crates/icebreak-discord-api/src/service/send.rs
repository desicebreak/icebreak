use super::*;

/// How long each time a forward waits for Discord to find its message.
const FORWARD_WAITS: [std::time::Duration; 2] = [
    std::time::Duration::from_millis(300),
    std::time::Duration::from_millis(1200),
];

impl Discord {
    /// Sends a message, or a reply in the same channel as `options` says,
    /// with files given as their names and contents.
    pub async fn send(
        &self,
        guild: &str,
        channel: &str,
        content: &str,
        options: crate::api::Sending<'_>,
        files: Vec<(String, Vec<u8>)>,
    ) -> Result<Message> {
        let uploads = self.upload(channel, files).await?;
        self.send_uploaded(guild, channel, content, options, uploads)
            .await
    }

    /// Sends a message with files read from disk as their uploads proceed.
    pub async fn send_files(
        &self,
        guild: &str,
        channel: &str,
        content: &str,
        options: crate::api::Sending<'_>,
        files: Vec<crate::api::LocalFile>,
        progress: impl Fn(u64) + Send + Sync + 'static,
    ) -> Result<Message> {
        let progress = Arc::new(progress);
        let uploads = self
            .finish_uploads(files.into_iter().map(|file| {
                let progress = progress.clone();
                self.upload_local(channel, file, move |bytes| progress(bytes))
            }))
            .await?;
        self.send_uploaded(guild, channel, content, options, uploads)
            .await
    }

    pub(super) async fn send_uploaded(
        &self,
        guild: &str,
        channel: &str,
        content: &str,
        options: crate::api::Sending<'_>,
        uploads: Vec<crate::api::Upload>,
    ) -> Result<Message> {
        let sent = self
            .api
            .send(server(guild), channel, content, options, &uploads)
            .await;
        if sent.is_err() {
            self.discard(&uploads).await;
        }
        let value = sent?;
        self.write_names().learn_message(server(guild), &value);
        message::parse(&value).ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// Uploads and sends a voice message (Ogg Opus) in `channel`.
    pub async fn send_voice_message(
        &self,
        guild: &str,
        channel: &str,
        ogg: Vec<u8>,
        duration_secs: f32,
        waveform: &[u8],
        options: crate::api::Sending<'_>,
    ) -> Result<Message> {
        use base64::Engine as _;
        let uploads = self
            .upload(channel, vec![("voice-message.ogg".to_owned(), ogg)])
            .await?;
        let Some(upload) = uploads.first() else {
            anyhow::bail!("could not upload the voice message");
        };
        let waveform_b64 = base64::engine::general_purpose::STANDARD.encode(waveform);
        let sent = self
            .api
            .send_voice_message(
                server(guild),
                channel,
                upload,
                duration_secs,
                &waveform_b64,
                options,
            )
            .await;
        if sent.is_err() {
            self.discard(&uploads).await;
        }
        let value = sent?;
        self.write_names().learn_message(server(guild), &value);
        message::parse(&value).ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// Uploads files for a message in `channel`, given as their names and
    /// contents, all at once as Discord's client does; if one fails, the
    /// others are thrown away.
    pub(super) async fn upload(
        &self,
        channel: &str,
        files: Vec<(String, Vec<u8>)>,
    ) -> Result<Vec<crate::api::Upload>> {
        self.finish_uploads(
            files
                .into_iter()
                .map(|(name, data)| async move { self.api.upload(channel, &name, data).await }),
        )
        .await
    }

    /// A forum post or interaction carries local paths without a progress total.
    pub(super) async fn upload_paths(
        &self,
        channel: &str,
        files: impl IntoIterator<Item = crate::api::LocalFile>,
    ) -> Result<Vec<crate::api::Upload>> {
        self.finish_uploads(
            files
                .into_iter()
                .map(|file| self.upload_local(channel, file, |_| {})),
        )
        .await
    }

    /// Uploads one file from disk, which its message names with its alt text.
    async fn upload_local(
        &self,
        channel: &str,
        file: crate::api::LocalFile,
        progress: impl Fn(u64) + Send + 'static,
    ) -> Result<crate::api::Upload> {
        let mut upload = self
            .api
            .upload_file(channel, &file.name, &file.path, file.size, progress)
            .await?;
        upload.description = file.description;
        Ok(upload)
    }

    /// Keeps attachment order and cleans up partial success.
    pub(super) async fn finish_uploads(
        &self,
        uploads: impl IntoIterator<Item = impl Future<Output = Result<crate::api::Upload>>>,
    ) -> Result<Vec<crate::api::Upload>> {
        let results = futures_util::future::join_all(uploads).await;
        let mut uploads = Vec::with_capacity(results.len());
        let mut failed = None;
        for result in results {
            match result {
                Ok(upload) => uploads.push(upload),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        match failed {
            Some(error) => {
                self.discard(&uploads).await;
                Err(error)
            }
            None => Ok(uploads),
        }
    }

    /// Throws away uploads no message took.
    pub(super) async fn discard(&self, uploads: &[crate::api::Upload]) {
        futures_util::future::join_all(uploads.iter().map(|upload| self.api.discard(upload))).await;
    }

    /// Posts in a server's forum, as Discord's client does: a post named
    /// `title` with the forum's tags by id, archiving after the forum's
    /// default quiet, or three days, and a first message of `content` and
    /// files uploaded to the forum.
    /// Returns the post's id; it lists once Discord's THREAD_CREATE comes.
    pub async fn post_in_forum(
        &self,
        guild: &str,
        forum: &str,
        title: &str,
        tags: &[String],
        content: &str,
        files: Vec<crate::api::LocalFile>,
    ) -> Result<String> {
        let archive_after = {
            let snapshot = self.snapshots.borrow();
            let forum = snapshot
                .servers
                .iter()
                .find(|server| server.id == guild)
                .and_then(|server| server.channel(forum))
                .ok_or_else(|| anyhow!("Icebreak doesn't know that forum."))?;
            match forum.archive_after {
                0 => DEFAULT_ARCHIVE,
                minutes => minutes,
            }
        };
        let uploads = self.upload_paths(forum, files).await?;
        let posted = self
            .api
            .create_post(forum, title, archive_after, tags, content, &uploads)
            .await;
        if posted.is_err() {
            self.discard(&uploads).await;
        }
        posted?["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// Posts a poll in `channel`, of `guild`. The gateway shows it.
    pub async fn send_poll(
        &self,
        guild: &str,
        channel: &str,
        poll: &crate::api::NewPoll,
    ) -> Result<()> {
        let nonce = icebreak_discord_proto::message::nonce();
        let sent = self.api.send_poll(channel, poll, &nonce).await?;
        self.write_names().learn_message(server(guild), &sent);
        Ok(())
    }

    /// Forwards message `id` of `channel`, in `guild`, to `target`, in
    /// `target_guild`, as Discord's client does; `silent` notifies nobody.
    /// The gateway shows it.
    ///
    /// Discord at times answers one of several forwards of the same message
    /// with Unknown Message while it takes the others. Nothing was sent
    /// then, so it's asked again before the forward counts as failed.
    pub async fn forward(
        &self,
        (guild, channel, id): (&str, &str, &str),
        (target_guild, target): (&str, &str),
        silent: bool,
    ) -> Result<()> {
        let nonce = icebreak_discord_proto::message::nonce();
        let mut waits = FORWARD_WAITS.iter();
        let sent = loop {
            let answer = self
                .api
                .forward(server(guild), channel, id, target, &nonce, silent)
                .await;
            match (answer, waits.next()) {
                (Err(error), Some(wait))
                    if crate::api::code(&error) == Some(crate::api::UNKNOWN_MESSAGE) =>
                {
                    tracing::info!("Discord didn't find a message to forward; asking again");
                    tokio::time::sleep(*wait).await;
                }
                (answer, _) => break answer?,
            }
        };
        self.write_names()
            .learn_message(server(target_guild), &sent);
        Ok(())
    }

    /// Sends the text added to a forward after it, as a message of its own:
    /// Discord takes no text with a forward.
    pub async fn send_forward_note(
        &self,
        (guild, channel): (&str, &str),
        note: &str,
        silent: bool,
    ) -> Result<()> {
        let nonce = icebreak_discord_proto::message::nonce();
        let sent = self
            .api
            .send_from("forwarding", channel, note, &nonce, silent)
            .await?;
        self.write_names().learn_message(server(guild), &sent);
        Ok(())
    }

    pub async fn edit(&self, channel: &str, id: &str, content: &str) -> Result<Message> {
        let value = self.api.edit(channel, id, content).await?;
        message::parse(&value).ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    /// Suppresses every embed on a message for everyone in `channel`.
    pub async fn suppress_embeds(&self, channel: &str, id: &str, flags: u64) -> Result<Message> {
        let value = self.api.suppress_embeds(channel, id, flags).await?;
        message::parse(&value).ok_or_else(|| anyhow!("could not understand Discord's answer"))
    }

    pub async fn delete(&self, channel: &str, id: &str) -> Result<()> {
        self.api.delete(channel, id).await
    }

    /// Pins a message, or unpins it. The gateway's MESSAGE_UPDATE says so too.
    pub async fn pin(&self, channel: &str, id: &str, pinned: bool) -> Result<()> {
        self.api.pin(channel, id, pinned).await
    }

    /// A user's profile, in a server or with [`PRIVATE`] outside any. One
    /// fetched in the last few minutes is given again. Otherwise `kept` gets
    /// the one fetched last, if there's one, even before Icebreak started,
    /// to show while Discord answers.
    pub async fn profile(
        &self,
        guild: &str,
        user: &str,
        kept: impl FnOnce(Profile),
    ) -> Result<Profile> {
        let same = |kept: &&Kept| kept.user == user && kept.guild == guild;
        let member = self.member_face(guild, user);
        let earlier = {
            let profiles = self.lock_profiles();
            let earlier = profiles.iter().find(same);
            if let Some(fresh) =
                earlier.filter(|fresh| fresh.at.elapsed() < PROFILE_AGE && fresh.member == member)
            {
                return Ok(fresh.profile.clone());
            }
            earlier.map(|earlier| earlier.profile.clone())
        };
        let earlier = match earlier {
            Some(earlier) => Some(earlier),
            None => {
                let (guild, user) = (guild.to_owned(), user.to_owned());
                tokio::task::spawn_blocking(move || cache::profile(&guild, &user))
                    .await
                    .ok()
                    .flatten()
            }
        };
        if let Some(earlier) = earlier {
            kept(earlier);
        }
        let value = self.api.profile(user, server(guild)).await?;
        self.keep_profile(guild, user, &value)
    }

    /// Learns what a profile Discord sent says of names and roles, and keeps
    /// it, in memory and on disk, as [`Self::profile`] gives it again.
    pub(super) fn keep_profile(&self, guild: &str, user: &str, value: &Value) -> Result<Profile> {
        let same = |kept: &&Kept| kept.user == user && kept.guild == guild;
        let learned = {
            let mut names = self.write_names();
            let before = names.version();
            names.learn_user(&value["user"]);
            // The profile carries the member's roles, which messages colour
            // names by: messages fetched over HTTP left them unknown.
            if let Some(guild) = server(guild)
                && let Value::Object(member) = &value["guild_member"]
            {
                let mut member = member.clone();
                member.insert("user_id".into(), user.into());
                names.learn_member(guild, &Value::Object(member));
            }
            names.version() != before
        };
        if learned {
            let _ = self.live.send(Live::Names);
        }
        let profile = profile::parse(value, server(guild))
            .ok_or_else(|| anyhow!("could not understand Discord's answer"))?;
        {
            let mut profiles = self.lock_profiles();
            profiles.retain(|old| !same(&old));
            profiles.push(Kept {
                user: user.to_owned(),
                guild: guild.to_owned(),
                at: Instant::now(),
                member: self.member_face(guild, user),
                levels_asked: false,
                profile: profile.clone(),
            });
            if profiles.len() > PROFILES {
                profiles.remove(0);
            }
        }
        let (guild, user, saving) = (guild.to_owned(), user.to_owned(), profile.clone());
        tokio::task::spawn_blocking(move || cache::save_profile(&guild, &user, &saving));
        Ok(profile)
    }

    /// Adds the levels of a profile's badges, the details its tooltips show,
    /// to `badges` and to the copy kept of the profile. They come from a request
    /// of their own, which Discord answers more slowly than the profile, so the
    /// card doesn't wait for it: this runs once it is on screen. It asks once
    /// for each kept profile, which then has the levels. Whether any badge has
    /// a level now.
    pub async fn badge_levels(&self, guild: &str, user: &str, badges: &mut [Badge]) -> bool {
        if !badges
            .iter()
            .any(|badge| badge.level_icon.is_some() || badge.link.is_some())
        {
            return false;
        }
        let same = |kept: &&mut Kept| kept.user == user && kept.guild == guild;
        if let Some(kept) = self.lock_profiles().iter_mut().find(same) {
            if kept.levels_asked {
                return false;
            }
            kept.levels_asked = true;
        }
        match self.api.badges(user).await {
            Ok(levels) => profile::with_levels(badges, &levels),
            Err(error) => {
                tracing::debug!(%error, user, "could not fetch badge levels");
                return false;
            }
        }
        if !badges.iter().any(|badge| badge.level.is_some()) {
            return false;
        }
        let saving = self.lock_profiles().iter_mut().find(same).map(|kept| {
            kept.profile.badges = badges.to_vec();
            kept.profile.clone()
        });
        if let Some(saving) = saving {
            let (guild, user) = (guild.to_owned(), user.to_owned());
            tokio::task::spawn_blocking(move || cache::save_profile(&guild, &user, &saving));
        }
        true
    }

    /// A member's nickname and avatar in a server, as Names knows them.
    pub(super) fn member_face(&self, guild: &str, user: &str) -> (Option<String>, String) {
        let names = self.read_names();
        (
            names.nickname(guild, user).map(str::to_owned),
            names.avatar(server(guild), user),
        )
    }

    /// Does `work`, and when Discord holds it back for two-factor
    /// authentication, asks the person with [`Live::MfaRequired`] and does
    /// it again once they confirm, as Discord's client does. Cancelling
    /// fails it. `work` may send several requests; each carries the token.
    pub async fn stepping_up<T, F, Work>(&self, mut work: Work) -> Result<T>
    where
        Work: FnMut() -> F,
        F: std::future::Future<Output = Result<T>>,
    {
        let mut token = None;
        loop {
            let result = match token.take() {
                Some(token) => mfa::with_token(token, work()).await,
                None => work().await,
            };
            let error = match result {
                Ok(done) => return Ok(done),
                Err(error) => error,
            };
            let Some(required) = error.downcast_ref::<mfa::Required>() else {
                return Err(error);
            };
            let (id, answered) = self.mfa.ask(required.ticket.clone());
            let _ = self.live.send(Live::MfaRequired {
                id,
                methods: required.methods.clone(),
            });
            match answered.await {
                Ok(mfa::Answer::Token(confirmed)) => token = Some(confirmed),
                Ok(mfa::Answer::Cancelled) | Err(_) => {
                    bail!("Two-factor authentication was cancelled.")
                }
            }
        }
    }

    /// Confirms a prompt of [`Live::MfaRequired`] with a code, password or
    /// backup code; the request waiting on it goes again. A confirmation
    /// Discord refuses fails here and leaves the prompt open.
    pub async fn finish_mfa(&self, id: u64, method: mfa::Method, data: &str) -> Result<()> {
        let ticket = self
            .mfa
            .ticket(id)
            .context("That confirmation is no longer waiting.")?;
        let token = self.api.finish_mfa(&ticket, method, data).await?;
        self.mfa.answer(id, mfa::Answer::Token(token));
        Ok(())
    }

    /// Has Discord text a code for a prompt; the phone number it went to,
    /// partly hidden, comes back.
    pub async fn send_mfa_sms(&self, id: u64) -> Result<String> {
        let ticket = self
            .mfa
            .ticket(id)
            .context("That confirmation is no longer waiting.")?;
        self.api.send_mfa_sms(&ticket).await
    }

    /// Gives up on a prompt; the request waiting on it fails.
    pub fn cancel_mfa(&self, id: u64) {
        self.mfa.answer(id, mfa::Answer::Cancelled);
    }
}
