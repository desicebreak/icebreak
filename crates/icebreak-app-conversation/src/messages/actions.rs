//! Acting on messages: reactions, deleting, forwarding and attachments.

use super::*;
use icebreak_model::chat::plain_snippet;

#[doc(hidden)]
pub trait MessagesActions {
    fn react(&mut self, item: String, key: String) -> Vec<Effect>;
    fn request_delete(&mut self, item: String) -> Vec<Effect>;
    fn delete_now(&mut self, item: String) -> Vec<Effect>;
    /// Marks a Discord message's channel unread from it on, as Discord's
    /// client does: read up to the newest message loaded before it, or
    /// else up to the millisecond before it, with as many mentions as the
    /// loaded messages after that call on this account, every one in a DM.
    /// The "New" divider goes above it, and the channel stays unread while
    /// it shows.
    fn mark_unread(&mut self, item: String) -> Vec<Effect>;
    fn pin_message(&mut self, item: String) -> Vec<Effect>;
    fn suppress_embeds(&mut self, item: String) -> Vec<Effect>;
    fn start_forward(&mut self, item: String) -> Vec<Effect>;
    /// Chooses a conversation to forward to, up to [`FORWARD_LIMIT`] of
    /// them, or leaves one chosen out.
    fn choose_forward(&mut self, target: String) -> Vec<Effect>;
    /// Searches the forward dialog's places for `query`. Those chosen by
    /// then list first once it's empty again.
    fn search_forward(&mut self, query: String) -> Vec<Effect>;
    fn confirm_delete(&mut self) -> Vec<Effect>;
    fn save_attachment(&self, item: String, index: usize, path: PathBuf) -> Vec<Effect>;
    fn copy_attachment(&self, item: String, index: usize) -> Vec<Effect>;
    /// Forwards the message to the conversations chosen, then `note` to
    /// each as a message of its own, as Discord's client does: the dialog
    /// closes, and with one conversation chosen, it opens. Discord's slowmode
    /// channels get the forward alone.
    fn forward(&mut self, note: String) -> Vec<Effect>;
    /// Notes a forward's result in one conversation. Once each of them has
    /// answered, the dialog opens again for those it failed in, with why.
    fn forwarded(&mut self, request: u64, room: String, result: Result<(), ForwardFailure>);
}
impl MessagesActions for Application {
    fn react(&mut self, item: String, key: String) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let Some(message) = self
            .state
            .message(&item)
            .filter(|message| message.can_react)
        else {
            return vec![];
        };
        let there = message
            .reactions
            .iter()
            .find(|reaction| reaction.key == key);
        let adding = !there.is_some_and(|reaction| reaction.mine);
        // A reaction nobody added yet needs leave to add any; adding to one
        // there, or taking one's own back, doesn't.
        let allowed = match self.state.reacts_in(&room) {
            Reacts::Any => true,
            Reacts::Existing => there.is_some(),
            Reacts::None => false,
        };
        if !allowed {
            return vec![];
        }
        // A new custom emoji reaction must also be usable in this room (same
        // server, or Nitro with Use External Emojis). Adding to one already
        // on the message needs neither.
        if there.is_none()
            && Network::of(&room)
                .info()
                .servers
                .contains(ServerCapability::Expressions)
            && let Some((_, id)) = key.rsplit_once(':')
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && !id.is_empty()
            && !self
                .emoji_by_id_in(Some(&room), &HashSet::from([id]))
                .first()
                .is_some_and(|emoji| emoji.usable)
        {
            return vec![];
        }
        if adding {
            *self.reaction_uses.entry(key.clone()).or_default() += 1;
        }
        if self.state.preview {
            self.update_sample(&room, &item, |message| {
                if let Some(index) = message
                    .reactions
                    .iter()
                    .position(|reaction| reaction.key == key)
                {
                    let reaction = &mut message.reactions[index];
                    reaction.mine = !reaction.mine;
                    reaction.count = if reaction.mine {
                        reaction.count + 1
                    } else {
                        reaction.count.saturating_sub(1)
                    };
                    if reaction.count == 0 {
                        message.reactions.remove(index);
                    }
                } else {
                    message.reactions.push(Reaction {
                        key,
                        count: 1,
                        mine: true,
                    });
                }
            });
            vec![]
        } else {
            vec![Effect::Backend(Command::Room(RoomCommand::React {
                room,
                item,
                key,
            }))]
        }
    }

    fn request_delete(&mut self, item: String) -> Vec<Effect> {
        if self
            .state
            .message(&item)
            .is_some_and(|message| message.can_delete)
        {
            self.state.confirm_delete = Some(item);
        }
        vec![]
    }

    fn delete_now(&mut self, item: String) -> Vec<Effect> {
        if !self
            .state
            .message(&item)
            .is_some_and(|message| message.can_delete)
        {
            return vec![];
        }
        if self.state.confirm_delete.as_ref() == Some(&item) {
            self.state.confirm_delete = None;
        }
        self.delete_message(item)
    }

    fn mark_unread(&mut self, item: String) -> Vec<Effect> {
        if !self.marks_unread(&item) {
            return vec![];
        }
        let (Some(room), Some(order)) =
            (self.state.room_of(&item).cloned(), ids::item_order(&item))
        else {
            return vec![];
        };
        let aside = self
            .state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.room == room);
        let (last, mentions) = {
            let messages = match &self.state.aside {
                Some(beside) if aside => &beside.messages,
                _ => &self.state.messages,
            };
            let last = messages
                .iter()
                .filter_map(|message| ids::item_order(&message.item))
                .filter(|&earlier| earlier < order)
                .max()
                .unwrap_or(((order >> 22).saturating_sub(1)) << 22);
            let dm = ids::split_room(&room).is_some_and(|(guild, _)| guild == ids::DM);
            let mentions = messages
                .iter()
                .filter(|message| {
                    ids::item_order(&message.item).is_some_and(|later| later > last)
                        && !message.own
                        && (dm || message.mentions_me)
                })
                .count() as u64;
            (last, mentions)
        };
        self.held_unread = Some(room.clone());
        if !aside {
            self.state.first_unread = Some(item);
            self.state.caught_up = false;
        }
        vec![Effect::Backend(Command::Room(RoomCommand::MarkUnread {
            room,
            last,
            mentions,
            sync: self.state.sync_discord_reads,
        }))]
    }

    fn pin_message(&mut self, item: String) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let Some(pinned) = self
            .state
            .message(&item)
            .filter(|message| message.can_pin)
            .map(|message| !message.pinned)
        else {
            return vec![];
        };
        if self.state.preview {
            self.update_sample(&room, &item, |message| message.pinned = pinned);
            vec![]
        } else {
            vec![Effect::Backend(Command::Room(RoomCommand::Pin {
                room,
                item,
                pinned,
            }))]
        }
    }

    fn suppress_embeds(&mut self, item: String) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let allowed = self
            .state
            .message(&item)
            .is_some_and(|message| message.can_suppress_embeds);
        if !allowed {
            return vec![];
        }
        if self.state.preview {
            self.update_sample(&room, &item, |message| {
                message.flags |= 1 << 2;
                message.embeds.clear();
                message.cards.retain(|card| !card.from_embed);
                message
                    .attachments
                    .retain(|attachment| !attachment.from_embed);
                message.can_suppress_embeds = false;
            });
            vec![]
        } else {
            vec![Effect::Backend(Command::Room(
                RoomCommand::SuppressEmbeds { room, item },
            ))]
        }
    }

    fn start_forward(&mut self, item: String) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        // An end-to-end encrypted network (Matrix) forwards only from a verified
        // device.
        let network = Network::of(&room).info();
        let open = !network.rooms.contains(Capability::Encryption);
        let allowed = self.state.preview || self.state.primary().trusted || open;
        self.state.forwarding = self
            .state
            .message(&item)
            .filter(|message| allowed && message.can_forward)
            .map(|message| Forwarding {
                quote: match message.attachments.first() {
                    Some(attachment) if message.body.is_empty() => attachment.name.clone(),
                    _ => plain_snippet(&message.body),
                },
                room,
                item,
                ..Default::default()
            });
        // The dialog ranks places by how much they're used, where the
        // network's settings count it, as Discord's does.
        if self.state.forwarding.is_some()
            && network.accounts.contains(AccountCapability::PlacesUsed)
        {
            return self.ask_places_used();
        }
        vec![]
    }

    fn choose_forward(&mut self, target: String) -> Vec<Effect> {
        let allowed = self.state.forwarding.as_ref().is_some_and(|forwarding| {
            self.state
                .rooms
                .iter()
                .any(|room| room.id == target && self.state.can_forward_to(&forwarding.room, room))
        });
        if let Some(forwarding) = &mut self.state.forwarding {
            if let Some(at) = forwarding.chosen.iter().position(|id| *id == target) {
                forwarding.chosen.remove(at);
            } else if allowed && forwarding.chosen.len() < FORWARD_LIMIT {
                forwarding.chosen.push(target);
                // Choosing one clears the search, as in Discord's dialog,
                // which then lists those chosen first.
                if !forwarding.query.is_empty() {
                    forwarding.query.clear();
                    forwarding.pinned = forwarding.chosen.clone();
                }
            }
        }
        vec![]
    }

    fn search_forward(&mut self, query: String) -> Vec<Effect> {
        if let Some(forwarding) = &mut self.state.forwarding
            && forwarding.query != query
        {
            forwarding.query = query;
            forwarding.pinned = forwarding.chosen.clone();
        }
        vec![]
    }

    fn confirm_delete(&mut self) -> Vec<Effect> {
        let Some(item) = self.state.confirm_delete.take() else {
            return vec![];
        };
        self.delete_message(item)
    }

    fn save_attachment(&self, item: String, index: usize, path: PathBuf) -> Vec<Effect> {
        if self.state.preview
            || !self
                .state
                .message(&item)
                .is_some_and(|message| index < message.attachments.len())
        {
            return vec![];
        }
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        vec![Effect::Backend(Command::Media(
            MediaCommand::SaveAttachment {
                room,
                item,
                index,
                path,
            },
        ))]
    }

    fn copy_attachment(&self, item: String, index: usize) -> Vec<Effect> {
        if self.state.preview
            || !self
                .state
                .message(&item)
                .and_then(|message| message.attachments.get(index))
                .is_some_and(|attachment| attachment.url.is_some())
        {
            return vec![];
        }
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        vec![Effect::Backend(Command::Media(
            MediaCommand::CopyAttachment { room, item, index },
        ))]
    }

    fn forward(&mut self, note: String) -> Vec<Effect> {
        let Some(mut forwarding) = self
            .state
            .forwarding
            .take_if(|forwarding| !forwarding.chosen.is_empty())
        else {
            return vec![];
        };
        // Discord's `@silent` at the start notifies nobody of either.
        let silent_note = note
            .strip_prefix("@silent")
            .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
            .filter(|_| {
                Network::of(&forwarding.room)
                    .info()
                    .rooms
                    .contains(Capability::Silent)
            });
        let silent = silent_note.is_some();
        let added = silent_note.unwrap_or(&note).trim();
        self.forward_request = self.forward_request.wrapping_add(1);
        let request = self.forward_request;
        let mut effects = vec![];
        for target in &forwarding.chosen {
            let slowed = self
                .state
                .rooms
                .iter()
                .any(|room| room.id == *target && room.slowed);
            let note = (!added.is_empty() && !slowed).then(|| added.to_owned());
            if self.state.preview {
                self.forward_sample(&forwarding, target, note);
            } else {
                effects.push(Effect::Backend(Command::Room(RoomCommand::Forward {
                    request,
                    room: forwarding.room.clone(),
                    item: forwarding.item.clone(),
                    target: target.clone(),
                    note,
                    silent,
                })));
            }
        }
        if let [target] = forwarding.chosen.as_slice() {
            effects.extend(self.dispatch(Action::OpenChat(target.clone())));
        }
        forwarding.note = note;
        forwarding.error = None;
        if self.state.preview {
            self.state.notice = Some("Message forwarded.".into());
        } else {
            self.forwards.push(ForwardSent {
                request,
                waiting: forwarding.chosen.clone(),
                failed: vec![],
                notes_unsent: vec![],
                forwarding,
            });
        }
        effects
    }

    fn forwarded(&mut self, request: u64, room: String, result: Result<(), ForwardFailure>) {
        let Some(at) = self
            .forwards
            .iter()
            .position(|sent| sent.request == request && sent.waiting.contains(&room))
        else {
            return;
        };
        let sent = &mut self.forwards[at];
        sent.waiting.retain(|waiting| *waiting != room);
        match result {
            Ok(()) => {}
            Err(ForwardFailure::Forward(why)) => sent.failed.push((room, why)),
            Err(ForwardFailure::Note(why)) => sent.notes_unsent.push((room, why)),
        }
        if !sent.waiting.is_empty() {
            return;
        }
        let ForwardSent {
            mut forwarding,
            failed,
            notes_unsent,
            ..
        } = self.forwards.remove(at);
        let places = |rooms: &[(String, String)]| {
            rooms
                .iter()
                .map(|(id, _)| {
                    self.state
                        .rooms
                        .iter()
                        .find(|room| room.id == *id)
                        .map_or_else(|| id.clone(), |room| self.state.destination(room))
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (unsent, unforwarded) = (places(&notes_unsent), places(&failed));
        if let Some((_, why)) = notes_unsent.first() {
            self.state.notice = Some(format!(
                "Forwarded, but the message you added didn't go to {unsent}: {why}"
            ));
        } else if failed.is_empty() {
            self.state.notice = Some("Message forwarded.".into());
        }
        let Some((_, why)) = failed.first() else {
            return;
        };
        forwarding.error = Some(format!(
            "The message couldn't be forwarded to {unforwarded}: {why}"
        ));
        forwarding.chosen = failed.into_iter().map(|(id, _)| id).collect();
        // They list first, as Discord's dialog opens again with them chosen.
        forwarding.query.clear();
        forwarding.pinned.clone_from(&forwarding.chosen);
        // Another forward's dialog, opened since, stays.
        if self.state.forwarding.is_none() {
            self.state.forwarding = Some(forwarding);
        }
    }
}
