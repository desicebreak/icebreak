use super::*;

impl Session<'_> {
    pub(super) async fn connect(&mut self) -> Result<()> {
        // This session shows the status the settings hold, as Discord's own apps do.
        self.show_presence().await?;
        self.shared.lists.publish_group(&self.tracker);
        self.ask_previews();
        self.shared
            .lists
            .connect(&self.tracker, &mut self.gateway)
            .await
    }

    pub(super) fn save_ready_state(&mut self) {
        self.shared.saved_unreads = self.tracker.unreads.save();
        self.shared.client_state.retain_servers(
            &self.tracker.servers,
            self.tracker.unreads.highest_last_message_id(),
        );
        cache::keep_ready_state(
            self.shared.client_state.clone(),
            self.shared.saved_unreads.clone(),
        );
    }

    pub(super) async fn run(mut self, requests: &mut mpsc::UnboundedReceiver<Request>) -> Ended {
        loop {
            let done = tokio::select! {
                () = self.publisher.due(), if self.publisher.stale() => {
                    self.publisher.publish(&mut self.tracker, &self.shared.lists);
                    self.quiets_changed();
                    Ok(())
                }
                request = requests.recv() => match request {
                    Some(request) => self.request(request).await,
                    None => {
                        self.save_ready_state();
                        self.gateway.close().await;
                        return Ended::Dropped;
                    }
                },
                () = self.status_ends.as_mut(), if self.tracker.custom_status.as_ref().is_some_and(|custom| custom.expires_at_ms.is_some()) => {
                    self.tracker.custom_status = None;
                    self.publisher.changed();
                    self.show_presence().await
                }
                () = activity_changed(&mut self.shared.activity) => self.show_presence().await,
                () = activity_changed(&mut self.shared.music) => self.show_presence().await,
                () = self.away_changes.as_mut(), if self.away_change.is_some() => {
                    self.show_presence().await
                }
                () = self.quiets.as_mut(), if self.quiet.is_some() => {
                    // Published again, it waits for the next.
                    self.quiet = None;
                    self.publisher.changed();
                    Ok(())
                }
                () = self.mutes_end.as_mut(), if self.mute_end.is_some() => {
                    self.publisher.changed();
                    self.mutes_changed();
                    Ok(())
                }
                tick = self.shared.lists.next_timer(), if self.shared.lists.has_timer() => match tick {
                    ListTick::Flush => {
                        self.shared.lists.flush(&self.tracker);
                        Ok(())
                    }
                    ListTick::Stale => {
                        // The list on screen went stale without Discord sending it.
                        self.shared.lists.refresh(&mut self.gateway).await
                    }
                },
                Some(found) = self.previews.1.recv() => {
                    if self.tracker.put_previews(&found) {
                        self.publisher.changed();
                    }
                    Ok(())
                }
                () = self.acks.send_when_due(), if self.acks.waiting() => Ok(()),
                () = self.streams.timed_out(), if self.streams.waiting() => Ok(()),
                () = self.join.timed_out(), if self.join.waiting() => Ok(()),
                event = self.gateway.next() => match event {
                    Ok(event) => self.event(event).await,
                    Err(error) => {
                        self.join.fail("Discord disconnected while joining voice.");
                        self.streams.fail("Discord disconnected while opening the stream.");
                        Err(error)
                    }
                },
            };
            if let Err(error) = done {
                self.save_ready_state();
                return Ended::Failed(error);
            }
        }
    }

    /// Acts on a request from the handle; an error ends the session.
    pub(super) async fn request(&mut self, request: Request) -> Result<()> {
        let gateway = &mut self.gateway;
        match request {
            Request::Reconnect => Ok(()),
            Request::Join {
                guild,
                channel,
                reply,
            } => {
                let sent = gateway.join_voice(server(&guild), &channel).await;
                self.join.start(guild, channel, reply);
                sent
            }
            Request::Leave { guild } => {
                // A call there on another client stays: no channel would
                // take it out of that one too.
                if !self.join.leave(&guild) && !self.tracker.in_voice_here(&guild) {
                    return Ok(());
                }
                gateway
                    .update_voice_state(server(&guild), None, false, false, false)
                    .await
            }
            Request::SelfState {
                guild,
                channel,
                mute,
                deaf,
                video,
            } => {
                gateway
                    .update_voice_state(server(&guild), Some(&channel), mute, deaf, video)
                    .await
            }
            // It opens once it lists, so it lists as on screen already.
            Request::OpenThread {
                guild,
                id,
                thread,
                beside,
            } => {
                if let Some(thread) = &thread {
                    self.tracker.put_thread(&guild, thread);
                }
                if beside {
                    self.tracker.beside(Some(&id));
                    self.shared.beside = Some((guild, id));
                } else {
                    self.tracker.view(&guild, Some(&id));
                    self.shared.viewing = Some((guild, id));
                }
                self.publisher.changed();
                Ok(())
            }
            Request::Heard(heard) => {
                self.shared.heard.clone_from(&heard);
                if self.tracker.hear(heard) {
                    self.publisher.changed();
                }
                Ok(())
            }
            Request::Beside { guild, thread } => {
                if self.tracker.beside(thread.as_deref()) {
                    self.publisher.changed();
                }
                self.shared.beside = thread.map(|thread| (guild, thread));
                Ok(())
            }
            Request::MemberRows {
                guild,
                channel,
                first,
                last,
            } => {
                let channel = self.tracker.listed_channel(&guild, channel);
                self.shared
                    .lists
                    .rows_in_view(gateway, (&guild, &channel), first, last)
                    .await
            }
            Request::Follow(guild) => self.shared.lists.follow(gateway, guild).await,
            Request::View { guild, channel } => {
                self.shared.viewing = channel.clone().map(|channel| (guild.clone(), channel));
                let threads = self.tracker.view(&guild, channel.as_deref());
                let channel = channel.map(|channel| self.tracker.listed_channel(&guild, channel));
                let listed = self
                    .shared
                    .lists
                    .view(&self.tracker, gateway, guild, channel)
                    .await?;
                if listed || threads {
                    self.publisher.changed();
                }
                Ok(())
            }
            Request::MarkRead {
                guild,
                channel,
                sync,
            } => {
                if let Some(message) = self.tracker.unreads.mark_read(&guild, &channel) {
                    self.publisher.changed();
                    if sync {
                        self.acks.read(channel, message);
                    }
                }
                Ok(())
            }
            Request::MarkUnread {
                channel,
                last,
                mentions,
                sync,
            } => {
                self.tracker.unreads.mark_unread(&channel, last, mentions);
                self.publisher.changed();
                // A read on its way would read it again.
                self.acks.forget(&channel);
                if sync {
                    let api = self.shared.api.clone();
                    tokio::spawn(async move {
                        let last = last.to_string();
                        if let Err(error) = api.ack_manual(&channel, &last, mentions).await {
                            tracing::warn!(%error, "could not mark a Discord channel unread");
                        }
                    });
                }
                Ok(())
            }
            Request::GoLive {
                guild,
                channel,
                reply,
            } => {
                self.streams
                    .go_live(gateway, &self.tracker, guild, channel, reply)
                    .await
            }
            Request::Watch { stream_key, reply } => {
                self.streams
                    .watch(gateway, &self.tracker, stream_key, reply)
                    .await
            }
            Request::EndStream { stream_key } => self.streams.end(gateway, &stream_key).await,
            Request::PauseStream { stream_key, paused } => {
                gateway.pause_stream(&stream_key, paused).await
            }
            Request::CustomStatus(custom) => {
                // The settings update that follows says the same; this
                // shows it without waiting.
                self.tracker.custom_status = custom;
                self.publisher.changed();
                self.custom_status_changed();
                self.show_presence().await
            }
            Request::Place {
                guild,
                placements,
                reply,
            } => {
                let was = self.tracker.place(&guild, &placements);
                if let Some(reply) = reply {
                    let _ = reply.send(was);
                }
                self.publisher.changed();
                Ok(())
            }
            Request::FileServer {
                server,
                source_folder,
                target,
                folder,
                before,
                reply,
            } => {
                let change =
                    self.tracker
                        .file_server(&server, source_folder, &target, folder, before);
                if change.is_some() {
                    self.publisher
                        .publish(&mut self.tracker, &self.shared.lists);
                }
                let _ = reply.send(change);
                Ok(())
            }
            Request::EditFolder {
                folder,
                name,
                color,
                reply,
            } => {
                let change = self.tracker.edit_folder(&folder, name.as_deref(), color);
                if change.is_some() {
                    self.publisher
                        .publish(&mut self.tracker, &self.shared.lists);
                }
                let _ = reply.send(change);
                Ok(())
            }
            Request::Favorites(encoded) => {
                self.tracker.favorite_settings(&encoded);
                self.publisher
                    .publish(&mut self.tracker, &self.shared.lists);
                Ok(())
            }
            Request::RestoreServerList(change) => {
                if self.tracker.restore_server_list(change) {
                    self.publisher
                        .publish(&mut self.tracker, &self.shared.lists);
                }
                Ok(())
            }
            Request::Status(status) => {
                self.tracker.status = status;
                self.publisher.changed();
                self.show_presence().await
            }
            Request::Inactive(since, show_idle, idle_after_ms) => {
                self.shared.inactive = since.map(|since| (since, show_idle, idle_after_ms));
                self.show_presence().await
            }
            Request::PluginActivity(activity) => {
                self.shared.plugin_activity = activity;
                self.show_presence().await
            }
            Request::PresenceFilter(filter) => {
                self.shared.presence_filter = filter;
                self.show_presence().await
            }
            Request::ShowGame(shown) => {
                // As with the status, the settings update that follows agrees.
                self.tracker.show_game = shown;
                self.publisher.changed();
                self.show_presence().await
            }
            Request::Session(reply) => {
                let _ = reply.send(self.tracker.session.clone());
                Ok(())
            }
            Request::Soundboard { guilds } => gateway.request_soundboard_sounds(&guilds).await,
            Request::Search {
                guild,
                query,
                reply,
            } => self.searches.start(gateway, &guild, &query, reply).await,
            Request::Members {
                guild,
                users,
                reply,
            } => {
                // Discord answers at most 100 users per request; a reply
                // waits for the first hundred.
                let mut chunks = users.chunks(100);
                if let (Some(reply), Some(users)) = (reply, chunks.next()) {
                    self.searches.members(gateway, &guild, users, reply).await?;
                }
                for users in chunks {
                    gateway.request_members(&guild, users, None, false).await?;
                }
                Ok(())
            }
            Request::Presence { guild, user, reply } => {
                self.searches.presence(gateway, &guild, &user, reply).await
            }
            Request::MemberRole {
                guild,
                mut users,
                role,
                add,
            } => {
                {
                    let mut names = self
                        .shared
                        .names
                        .write()
                        .unwrap_or_else(|error| error.into_inner());
                    users.retain(|user| names.change_member_role(&guild, user, &role, add));
                }
                if !users.is_empty() {
                    self.shared
                        .lists
                        .members_changed(&guild, users.iter().map(String::as_str));
                    let _ = self.shared.live.send(Live::Names);
                }
                Ok(())
            }
        }
    }

    /// Gives an answer only this account sees the server of its channel,
    /// which Discord may leave off it, so it isn't taken for a DM's.
    pub(super) fn place_ephemeral(&self, dispatch: &mut Dispatch) {
        let data = &mut dispatch.data;
        if !matches!(dispatch.event, Event::MessageCreate | Event::MessageUpdate)
            || !data["guild_id"].is_null()
            || data["flags"].as_u64().unwrap_or_default() & message::EPHEMERAL == 0
        {
            return;
        }
        let channel = data["channel_id"].as_str().unwrap_or_default();
        let guild = self
            .tracker
            .servers
            .iter()
            .find(|server| server.channel(channel).is_some())
            .map(|server| Value::from(server.id.as_str()));
        if let (Some(guild), Some(data)) = (guild, data.as_object_mut()) {
            data.insert("guild_id".into(), guild);
        }
    }
}
