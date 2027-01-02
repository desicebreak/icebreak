use super::*;

impl OpenChannel {
    /// Shows the message at once and sends it in the background.
    pub fn send(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        body: String,
        reply: Option<String>,
        options: SendOptions,
        files: Vec<OutgoingFile>,
    ) -> Result<(), &'static str> {
        let limit = super::max_chars(discord);
        if (body.trim().is_empty() && files.is_empty()) || body.chars().count() > limit {
            return Err(super::too_long(limit));
        }
        if files.len() > icebreak_discord_api::api::MAX_FILES {
            return Err("A Discord message carries up to 10 files.");
        }
        let files = files
            .into_iter()
            .map(
                |OutgoingFile {
                     path,
                     name,
                     spoiler,
                     description,
                 }| {
                    let metadata =
                        std::fs::metadata(&path).map_err(|_| "Icebreak could not read a file.")?;
                    if !metadata.is_file() || name.is_empty() {
                        return Err("Choose a file to send.");
                    }
                    Ok(PendingFile {
                        path,
                        name,
                        size: metadata.len(),
                        spoiler,
                        description,
                    })
                },
            )
            .collect::<Result<Vec<_>, &'static str>>()?;
        let reply = match reply {
            Some(item) => Some(
                sent_id(&item)
                    .ok_or("You can reply once that message has been sent.")?
                    .to_owned(),
            ),
            None => None,
        };
        self.queue(discord, done, body, reply, options, files);
        Ok(())
    }

    fn queue(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        body: String,
        reply: Option<String>,
        options: SendOptions,
        files: Vec<PendingFile>,
    ) {
        let nonce = icebreak_discord_proto::message::nonce();
        self.sent.insert(nonce.clone());
        self.pending.push(Pending {
            nonce: nonce.clone(),
            body,
            reply,
            options,
            files,
            failed: false,
            upload_percent: 0,
        });
        self.start_send(discord, done, &nonce);
    }

    fn start_send(&mut self, discord: &Discord, done: &UnboundedSender<Done>, nonce: &str) {
        let Some(pending) = self
            .pending
            .iter_mut()
            .find(|pending| pending.nonce == nonce)
        else {
            return;
        };
        pending.failed = false;
        let (discord, done) = (discord.clone(), done.clone());
        let (room, guild, channel) = (self.room.clone(), self.guild.clone(), self.channel.clone());
        let (nonce, body, reply, options) = (
            nonce.to_owned(),
            pending.body.clone(),
            pending.reply.clone(),
            pending.options,
        );
        let files: Vec<_> = pending
            .files
            .iter()
            .map(|file| icebreak_discord_api::api::LocalFile {
                name: upload_name(&file.name, file.spoiler),
                path: file.path.clone(),
                size: Some(file.size),
                description: file.description.clone(),
            })
            .collect();
        let total = pending.files.iter().map(|file| file.size).sum::<u64>();
        pending.upload_percent = if total == 0 { 100 } else { 0 };
        tokio::spawn(async move {
            let sending = icebreak_discord_api::api::Sending {
                nonce: &nonce,
                reply: reply.as_deref(),
                ping_reply: !options.quiet_reply,
                silent: options.silent,
            };
            let result = if files.is_empty() {
                discord.send(&guild, &channel, &body, sending, vec![]).await
            } else {
                let progress = Mutex::new((0_u64, 0_u8, Instant::now()));
                let (updates, upload_room, upload_nonce) =
                    (done.clone(), room.clone(), nonce.clone());
                discord
                    .send_files(&guild, &channel, &body, sending, files, move |bytes| {
                        let (sent, shown, last) = &mut *progress.lock().unwrap();
                        *sent += bytes;
                        let percent = (*sent * 100 / total) as u8;
                        if percent > *shown
                            && (percent == 100 || last.elapsed() >= Duration::from_millis(100))
                        {
                            *shown = percent;
                            *last = Instant::now();
                            let _ = updates.send(Done::UploadProgress {
                                room: upload_room.clone(),
                                nonce: upload_nonce.clone(),
                                percent,
                            });
                        }
                    })
                    .await
            }
            .map_err(|error| error.to_string());
            let _ = done.send(Done::Sent {
                room,
                nonce,
                result,
            });
        });
    }

    pub fn sent(&mut self, nonce: &str, result: Result<Message, String>) -> Option<String> {
        match result {
            Ok(message) => {
                self.pending.retain(|pending| pending.nonce != nonce);
                self.insert(message);
                None
            }
            Err(error) => {
                for pending in &mut self.pending {
                    if pending.nonce == nonce {
                        pending.failed = true;
                    }
                }
                Some(error)
            }
        }
    }

    pub fn retry(&mut self, discord: &Discord, done: &UnboundedSender<Done>, item: &str) {
        if let Some(nonce) = item.strip_prefix("n:")
            && self
                .pending
                .iter()
                .any(|pending| pending.nonce == nonce && pending.failed)
        {
            self.start_send(discord, done, nonce);
        }
    }

    /// Drops a message that failed to send; one still sending may arrive anyway.
    pub fn cancel(&mut self, item: &str) -> bool {
        let count = self.pending.len();
        self.pending.retain(|pending| {
            !(Some(pending.nonce.as_str()) == item.strip_prefix("n:") && pending.failed)
        });
        self.pending.len() != count
    }

    pub fn edit(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: String,
        body: String,
    ) -> Result<(), &'static str> {
        let limit = super::max_chars(discord);
        if body.trim().is_empty() || body.chars().count() > limit {
            return Err(super::too_long(limit));
        }
        let id = sent_id(&item)
            .ok_or("Only sent messages can be edited.")?
            .to_owned();
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel) = (self.room.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord
                .edit(&channel, &id, &body)
                .await
                .map_err(|error| error.to_string());
            let _ = done.send(Done::Edited { room, item, result });
        });
        Ok(())
    }

    pub fn edited(&mut self, message: Message) {
        self.live(&Live::Updated(message));
    }

    pub fn delete(&mut self, discord: &Discord, done: &UnboundedSender<Done>, item: &str) {
        let Some(id) = sent_id(item).map(str::to_owned) else {
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel) = (self.room.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord
                .delete(&channel, &id)
                .await
                .map_err(|error| format!("Could not delete the message: {error}"));
            let _ = done.send(Done::Deleted { room, id, result });
        });
    }

    /// Pins a message, or unpins it. It shows so once Discord says it did.
    pub fn pin(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        pinned: bool,
    ) {
        let Some(id) = sent_id(item).map(str::to_owned) else {
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel) = (self.room.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord.pin(&channel, &id, pinned).await.map_err(|error| {
                format!(
                    "Could not {} the message: {error}",
                    if pinned { "pin" } else { "unpin" }
                )
            });
            let _ = done.send(Done::Pinned {
                room,
                id,
                pinned,
                result,
            });
        });
    }

    /// Suppresses every embed on a message for everyone in the channel.
    pub fn suppress_embeds(&mut self, discord: &Discord, done: &UnboundedSender<Done>, item: &str) {
        let Some(id) = sent_id(item).map(str::to_owned) else {
            return;
        };
        let flags = id
            .parse::<u64>()
            .ok()
            .and_then(|order| self.shown.messages.get(&order))
            .map_or(0, |message| message.flags);
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel) = (self.room.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord
                .suppress_embeds(&channel, &id, flags)
                .await
                .map_err(|error| format!("Could not remove the embeds: {error}"));
            let _ = done.send(Done::EmbedsSuppressed { room, result });
        });
    }

    /// Marks a message pinned or not, as Discord said it now is, ahead of
    /// the gateway's update.
    pub fn pinned(&mut self, id: &str, pinned: bool) {
        let order = id.parse().unwrap_or_default();
        for run in std::iter::once(&mut self.shown).chain(self.latest.as_mut()) {
            if let Some(message) = run.messages.get_mut(&order)
                && message.pinned != pinned
            {
                message.pinned = pinned;
            }
        }
        self.rendered.remove(&order);
    }

    pub fn deleted(&mut self, id: &str) {
        let order = id.parse().unwrap_or_default();
        self.deleted.insert(order);
        for run in std::iter::once(&mut self.shown).chain(self.latest.as_mut()) {
            run.messages.remove(&order);
        }
    }
}
