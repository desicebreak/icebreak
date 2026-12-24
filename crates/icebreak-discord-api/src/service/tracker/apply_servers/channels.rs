use super::*;

impl Tracker {
    pub(super) fn apply_channels(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::ChannelCreate | Event::ChannelUpdate | Event::ChannelDelete
                if data["guild_id"].is_null() =>
            {
                let Some(id) = data["id"].as_str() else {
                    return false;
                };
                match *event {
                    Event::ChannelDelete => {
                        let before = self.private.len();
                        self.private.retain(|private| private.id != id);
                        if self.private.len() != before {
                            self.rebuild_private_users();
                            true
                        } else {
                            false
                        }
                    }
                    Event::ChannelUpdate => self.update_private(data),
                    _ => self.put_private(data),
                }
            }
            Event::ChannelRecipientAdd | Event::ChannelRecipientRemove => {
                let (Some(channel), Some(user)) =
                    (data["channel_id"].as_str(), data["user"]["id"].as_str())
                else {
                    return false;
                };
                self.learn_user(&data["user"]);
                let (add_user, removed) = {
                    let Some(private) = self
                        .private
                        .iter_mut()
                        .find(|private| private.id == channel)
                    else {
                        return false;
                    };
                    if *event == Event::ChannelRecipientAdd && user != self.me {
                        if private.recipients.iter().any(|known| known == user) {
                            (false, false)
                        } else {
                            private.recipients.push(user.to_owned());
                            ready::sort_snowflakes(&mut private.recipients);
                            (true, false)
                        }
                    } else {
                        let before = private.recipients.len();
                        private.recipients.retain(|known| known != user);
                        (false, private.recipients.len() != before)
                    }
                };
                if add_user {
                    self.private_users.insert(user.to_owned());
                } else if removed {
                    self.rebuild_private_users();
                }
                add_user || removed
            }
            // A DM moves to the top of the list with each new message.
            Event::MessageCreate if data["guild_id"].is_null() => {
                let channel = data["channel_id"].as_str().unwrap_or_default();
                self.private.iter().any(|private| private.id == channel)
            }
            Event::ChannelCreate | Event::ChannelUpdate | Event::ChannelDelete => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let Some(known) = self.servers.iter().find(|server| server.id == guild) else {
                    return false;
                };
                if *event == Event::ChannelDelete {
                    let had = known.channel(id).is_some()
                        || known.categories.contains_key(id)
                        || known
                            .threads
                            .iter()
                            .any(|thread| thread.parent.as_deref() == Some(id));
                    if had && let Some(server) = self.server_mut(guild) {
                        server.remove_channel(id);
                    }
                    let stopped = self.voice_start(id, None);
                    had || stopped
                } else if known.will_change_channel(data) {
                    self.server_mut(guild)
                        .is_some_and(|server| server.put_channel_changed(data))
                } else {
                    false
                }
            }
            // The answer to op 43, which lists each of the server's voice
            // channels, with a start time only while one is busy.
            // The answer is whole: a voice channel of the server it gives no
            // time has no call going on.
            Event::ChannelInfo => {
                let given: HashMap<&str, u64> = data["channels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|channel| {
                        Some((
                            channel["id"].as_str()?,
                            start_time(&channel["voice_start_time"])?,
                        ))
                    })
                    .collect();
                let quiet: Vec<String> = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.servers.iter().find(|server| server.id == guild))
                    .into_iter()
                    .flat_map(|server| &server.voice_channels)
                    .filter(|channel| {
                        !given.contains_key(channel.id.as_str())
                            && self.voice_started.contains_key(&channel.id)
                    })
                    .map(|channel| channel.id.clone())
                    .collect();
                let mut changed = false;
                for channel in quiet {
                    changed |= self.voice_start(&channel, None);
                }
                for (channel, started) in given {
                    changed |= self.voice_start(channel, Some(started));
                }
                changed
            }
            Event::ThreadCreate | Event::ThreadUpdate | Event::ThreadDelete => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let Some(known) = self.servers.iter().find(|server| server.id == guild) else {
                    return false;
                };
                if *event == Event::ThreadDelete {
                    if known.channel(id).is_some()
                        && let Some(server) = self.server_mut(guild)
                    {
                        server.remove_channel(id);
                        true
                    } else {
                        false
                    }
                } else if known.will_change_thread(data) {
                    self.server_mut(guild)
                        .is_some_and(|server| server.put_thread_changed(data))
                } else {
                    false
                }
            }
            Event::ThreadListSync => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                let threads = data["threads"].as_array().map_or(&[][..], Vec::as_slice);
                let members = data["members"].as_array().map_or(&[][..], Vec::as_slice);
                let recent = data["most_recent_messages"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice);
                let needs_server = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .is_some_and(|server| {
                        !members.is_empty()
                            || !recent.is_empty()
                            || threads
                                .iter()
                                .any(|thread| server.will_change_thread(thread))
                    });
                let mut changed = false;
                if needs_server && let Some(server) = self.server_mut(guild) {
                    for thread in threads {
                        changed |= server.put_thread_changed(thread);
                    }
                    for member in members {
                        if let Some(thread) =
                            member["id"].as_str().and_then(|id| server.thread_mut(id))
                        {
                            changed |= thread.join_changed(member);
                        }
                    }
                    // Each thread's newest message, which its row in a list of
                    // threads shows.
                    for message in recent {
                        if let Some(thread) = message["channel_id"]
                            .as_str()
                            .and_then(|id| server.thread_mut(id))
                        {
                            changed |= thread.sent_changed(message);
                        }
                    }
                }
                if !recent.is_empty() {
                    let mut names = self.write_names();
                    let before = names.version();
                    for message in recent {
                        names.learn_message(Some(guild), message);
                    }
                    changed |= names.version() != before;
                }
                changed
            }
            Event::ThreadMemberUpdate => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let has_thread = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .is_some_and(|server| server.threads.iter().any(|thread| thread.id == id));
                if !has_thread {
                    return false;
                }
                self.server_mut(guild)
                    .and_then(|server| server.thread_mut(id))
                    .is_some_and(|thread| thread.join_changed(data))
            }
            // Whether this account joined or left; others' only change
            // the thread's member count, which Icebreak doesn't show.
            Event::ThreadMembersUpdate => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let me = self.me.clone();
                let added = data["added_members"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|member| member["user_id"] == me.as_str());
                let removed = data["removed_member_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|user| *user == me.as_str());
                let count = data["member_count"]
                    .as_u64()
                    .and_then(|count| u32::try_from(count).ok());
                let preview = ready::member_preview(&data["member_ids_preview"]);
                let known = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .and_then(|server| server.threads.iter().find(|thread| thread.id == id))
                    .and_then(|thread| thread.thread.as_deref());
                // Someone else coming or going changes only the count a
                // list of threads shows.
                let recounted = known.is_some_and(|known| {
                    count.is_some_and(|count| count != known.members)
                        || preview
                            .as_ref()
                            .is_some_and(|preview| *preview != known.member_preview)
                });
                if added.is_none() && !removed && !recounted {
                    return false;
                }
                if let Some(member) = added {
                    self.unreads.joined_thread_for(guild, id, member);
                }
                let Some(thread) = self
                    .server_mut(guild)
                    .and_then(|server| server.thread_mut(id))
                else {
                    return false;
                };
                if let Some(count) = count {
                    thread.members = count;
                }
                if let Some(preview) = preview {
                    thread.member_preview = preview;
                }
                match added {
                    Some(member) => thread.join(member),
                    None if removed => thread.leave(),
                    None => {}
                }
                true
            }
            // A thread counts its messages, which its first message in its
            // channel shows; Discord doesn't send the thread again for it.
            Event::MessageCreate | Event::MessageDelete => {
                let (Some(guild), Some(channel)) =
                    (data["guild_id"].as_str(), data["channel_id"].as_str())
                else {
                    return false;
                };
                let known = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .is_some_and(|server| server.threads.iter().any(|thread| thread.id == channel));
                if !known {
                    return false;
                }
                let Some(thread) = self
                    .server_mut(guild)
                    .and_then(|server| server.thread_mut(channel))
                else {
                    return false;
                };
                // Its first message isn't counted: one pointing at the
                // message it was started from, or a forum post's own, which
                // has the post's id.
                let starter = data["type"] == 21;
                let counted = !starter && data["id"].as_str() != Some(channel);
                if *event == Event::MessageCreate {
                    thread.messages += u64::from(counted);
                    if !starter {
                        thread.sent(data);
                    }
                    // A message opens an archived thread again.
                    thread.archived = false;
                } else if counted {
                    thread.messages = thread.messages.saturating_sub(1);
                }
                true
            }
            _ => false,
        }
    }
}
