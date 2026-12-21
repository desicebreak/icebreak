use super::*;

impl OpenChannel {
    /// Adds this account's reaction, or removes it if it is there. The
    /// change shows when the gateway reports it.
    pub fn react(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        key: &str,
    ) {
        let Some(message) =
            sent_id(item).and_then(|id| self.message(id.parse().unwrap_or_default()))
        else {
            return;
        };
        // A custom emoji picked comes as `name:id`, which a reaction shown has
        // as its API form.
        let known = message
            .reactions
            .iter()
            .find(|reaction| reaction.key == key || reaction.emoji == key);
        let emoji = known
            .map_or(key, |reaction| reaction.emoji.as_str())
            .to_owned();
        let add = !known.is_some_and(|reaction| reaction.me);
        let pending = (message.id.clone(), emoji.clone());
        if !self.reacting.lock().unwrap().insert(pending.clone()) {
            return;
        }
        let (discord, done, reacting) = (discord.clone(), done.clone(), self.reacting.clone());
        let (room, channel, id) = (self.room.clone(), self.channel.clone(), message.id.clone());
        tokio::spawn(async move {
            let result = discord.react(&channel, &id, &emoji, add).await;
            reacting.lock().unwrap().remove(&pending);
            if let Err(error) = result {
                let _ = done.send(Done::Failed {
                    room,
                    message: error.to_string(),
                });
            }
        });
    }

    /// Removes `user`'s reaction to `item` with `key`, as a moderator.
    pub fn remove_reactor(
        &self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        key: &str,
        user: String,
    ) {
        let Some(message) =
            sent_id(item).and_then(|id| self.message(id.parse().unwrap_or_default()))
        else {
            return;
        };
        let Some(emoji) = message
            .reactions
            .iter()
            .find(|reaction| reaction.key == key)
            .map(|reaction| reaction.emoji.clone())
        else {
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel, id) = (self.room.clone(), self.channel.clone(), message.id.clone());
        tokio::spawn(async move {
            if let Err(error) = discord.remove_reaction(&channel, &id, &emoji, &user).await {
                let _ = done.send(Done::Failed {
                    room,
                    message: format!("Couldn't remove the reaction: {error}"),
                });
            }
        });
    }

    /// Who reacted to `item` with `key`: a page of them, as
    /// [`RoomEvent::Reactors`].
    pub fn reactors(
        &self,
        discord: &Discord,
        events: &UnboundedSender<Event>,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
    ) {
        let emoji = sent_id(&item)
            .and_then(|id| self.message(id.parse().unwrap_or_default()))
            .and_then(|message| {
                let reaction = message
                    .reactions
                    .iter()
                    .find(|reaction| reaction.key == key)?;
                Some((message.id.clone(), reaction.emoji.clone()))
            });
        let room = self.room.clone();
        let Some((id, emoji)) = emoji else {
            let _ = events.send(Event::Room(RoomEvent::Reactors {
                room,
                item,
                key,
                after,
                limit,
                result: Err("That reaction is gone.".into()),
            }));
            return;
        };
        let (discord, events) = (discord.clone(), events.clone());
        let (guild, channel) = (self.guild.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord
                .reactors(&guild, &channel, &id, &emoji, after.as_deref(), limit)
                .await
                .map(|people| {
                    people
                        .into_iter()
                        .map(|person| icebreak_model::chat::Reactor {
                            id: person.id,
                            name: person.name,
                            username: person.username,
                            avatar: person.avatar,
                            me: person.me,
                        })
                        .collect()
                })
                .map_err(|error| {
                    tracing::warn!(error = format!("{error:#}"), "could not list reactions");
                    format!("Couldn't load who reacted: {error}")
                });
            let _ = events.send(Event::Room(RoomEvent::Reactors {
                room,
                item,
                key,
                after,
                limit,
                result,
            }));
        });
    }

    /// Votes for `answers` of `item`'s poll in place of this account's vote,
    /// or takes it back with none. The change shows when the gateway
    /// reports it.
    pub fn vote(
        &self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        answers: Vec<u64>,
    ) {
        let Some(message) = self.poll_message(item) else {
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel, id) = (self.room.clone(), self.channel.clone(), message.id.clone());
        tokio::spawn(async move {
            if let Err(error) = discord.vote(&channel, &id, &answers).await {
                let _ = done.send(Done::Failed {
                    room,
                    message: format!("Couldn't vote: {error}"),
                });
            }
        });
    }

    /// Closes this account's poll in `item` now.
    pub fn end_poll(&self, discord: &Discord, done: &UnboundedSender<Done>, item: &str) {
        let Some(message) = self.poll_message(item) else {
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        let (room, channel, id) = (self.room.clone(), self.channel.clone(), message.id.clone());
        tokio::spawn(async move {
            if let Err(error) = discord.end_poll(&channel, &id).await {
                let _ = done.send(Done::Failed {
                    room,
                    message: format!("Couldn't end the poll: {error}"),
                });
            }
        });
    }

    /// Who voted for `answer` of `item`'s poll: a page of them, as
    /// [`RoomEvent::Reactors`] with the answer's id as its key.
    pub fn voters(
        &self,
        discord: &Discord,
        events: &UnboundedSender<Event>,
        item: String,
        answer: u64,
        after: Option<String>,
        limit: u32,
    ) {
        let room = self.room.clone();
        let key = answer.to_string();
        let Some(id) = self.poll_message(&item).map(|message| message.id.clone()) else {
            let _ = events.send(Event::Room(RoomEvent::Reactors {
                room,
                item,
                key,
                after,
                limit,
                result: Err("That poll is gone.".into()),
            }));
            return;
        };
        let (discord, events) = (discord.clone(), events.clone());
        let (guild, channel) = (self.guild.clone(), self.channel.clone());
        tokio::spawn(async move {
            let result = discord
                .voters(&guild, &channel, &id, answer, after.as_deref(), limit)
                .await
                .map(|people| {
                    people
                        .into_iter()
                        .map(|person| icebreak_model::chat::Reactor {
                            id: person.id,
                            name: person.name,
                            username: person.username,
                            avatar: person.avatar,
                            me: person.me,
                        })
                        .collect()
                })
                .map_err(|error| {
                    tracing::warn!(error = format!("{error:#}"), "could not list voters");
                    format!("Couldn't load who voted: {error}")
                });
            let _ = events.send(Event::Room(RoomEvent::Reactors {
                room,
                item,
                key,
                after,
                limit,
                result,
            }));
        });
    }

    /// The loaded message `item` names, when it has a poll.
    fn poll_message(&self, item: &str) -> Option<&Message> {
        sent_id(item)
            .and_then(|id| self.message(id.parse().unwrap_or_default()))
            .filter(|message| message.poll.is_some())
    }
}
