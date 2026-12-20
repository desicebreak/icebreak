use super::*;

impl OpenChannel {
    /// Its newest messages to keep on disk, once they've changed. An answer
    /// only this account sees is never kept: it lives as long as the app.
    pub(in super::super) fn take_changes(&mut self) -> Option<(String, Vec<Message>)> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let newest = &self.latest.as_ref().unwrap_or(&self.shown).messages;
        let kept = || newest.values().filter(|message| !message.ephemeral);
        let skip = kept()
            .count()
            .saturating_sub(icebreak_discord_api::cache::CHANNEL_MESSAGES);
        Some((self.channel.clone(), kept().skip(skip).cloned().collect()))
    }

    /// Hides the ephemeral message `item` for good, as Discord's "Dismiss
    /// message" does, asking Discord nothing: there's no endpoint for it.
    /// Returns whether it was here to hide.
    pub fn dismiss(&mut self, item: &str) -> bool {
        let Some(order) = item
            .strip_prefix("d:")
            .and_then(|id| id.parse::<u64>().ok())
        else {
            return false;
        };
        if !self.message(order).is_some_and(|message| message.ephemeral) {
            return false;
        }
        self.shown.messages.remove(&order);
        if let Some(latest) = &mut self.latest {
            latest.messages.remove(&order);
        }
        self.rendered.remove(&order);
        // An update the app sends after, as to a deferred answer, finds
        // nothing to change; this keeps a page from bringing it back.
        self.deleted.insert(order);
        true
    }

    pub(super) fn insert(&mut self, message: Message) {
        if self.deleted.contains(&message.order()) {
            return;
        }
        self.dirty = true;
        if let Some(nonce) = &message.nonce {
            self.pending.retain(|pending| &pending.nonce != nonce);
        }
        self.rendered.remove(&message.order());
        self.shown.messages.insert(message.order(), message);
    }

    /// Adds a message to the newest kept while a window shows.
    pub(super) fn insert_latest(&mut self, message: Message) {
        if self.deleted.contains(&message.order()) {
            return;
        }
        if let Some(nonce) = &message.nonce {
            self.pending.retain(|pending| &pending.nonce != nonce);
        }
        if let Some(latest) = &mut self.latest {
            self.dirty = true;
            latest.messages.insert(message.order(), message);
        }
    }

    /// A loaded message, shown or kept.
    pub(in super::super) fn message(&self, order: u64) -> Option<&Message> {
        self.shown
            .messages
            .get(&order)
            .or_else(|| self.latest.as_ref()?.messages.get(&order))
    }

    /// Applies a gateway event; returns whether the shown messages changed.
    pub fn live(&mut self, event: &Live) -> bool {
        if let Live::Deleted { channel, id } = event
            && *channel == self.channel
        {
            self.deleted.insert(id.parse().unwrap_or_default());
        }
        // The newest kept behind a window follow it as a closed channel's do.
        if self.latest.is_some() {
            if let Live::Created(message) = event
                && message.channel_id == self.channel
            {
                self.insert_latest(message.clone());
            } else if let Some(latest) = &mut self.latest {
                self.dirty |= change(&mut latest.messages, &self.channel, event).is_some();
            }
            if let Some(latest) = &mut self.latest {
                latest.keep_newest(KEPT_MESSAGES);
            }
        }
        let changed = self.apply_live(event);
        self.dirty |= changed;
        changed
    }

    /// Whether a name, avatar or role its messages show changed since they
    /// were rendered, as a member list teaches them; it's dirty if so.
    pub(in super::super) fn names_changed(&mut self, discord: &Discord) -> bool {
        let changed = discord.names_version() != self.rendered_with.names;
        self.dirty |= changed;
        changed
    }

    fn apply_live(&mut self, event: &Live) -> bool {
        match event {
            // A window of older messages takes no new ones.
            Live::Created(message) if message.channel_id == self.channel => {
                if self.detached() {
                    return false;
                }
                self.insert(message.clone());
                true
            }
            // Rendered with what Names has, which publishing checks.
            Live::Names => true,
            _ => match change(&mut self.shown.messages, &self.channel, event) {
                Some(order) => {
                    self.rendered.remove(&order);
                    true
                }
                None => false,
            },
        }
    }

    /// Lets go of the oldest messages well above those in view, once a
    /// busy channel holds [`LET_GO_AFTER`] more than it keeps, so following
    /// it doesn't hold every message that came; returns whether any went.
    /// Only for a timeline that follows its newest message: rows above go
    /// without moving it then. They load again as the timeline nears them.
    pub(in super::super) fn let_go_above_view(&mut self) -> bool {
        let messages = &self.shown.messages;
        if self.detached() || messages.len() <= KEPT_MESSAGES + LET_GO_AFTER {
            return false;
        }
        // Without a view, nothing is known to be off screen.
        let Some(oldest) = self.visible.iter().min() else {
            return false;
        };
        let in_view = messages.range(oldest..).count();
        let keep = (in_view + KEPT_ABOVE_VIEW).max(KEPT_MESSAGES);
        if messages.len() <= keep + LET_GO_AFTER {
            return false;
        }
        self.shown.keep_newest(keep);
        true
    }
}
