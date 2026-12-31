//! The page a channel opens on, loaded before it opens: one with more unread
//! than its newest page holds opens around the last message read.

use super::*;
use std::ops::Bound;

/// The page around the last message read, asked for ahead of a click.
pub(in super::super) struct Ahead {
    order: u64,
    /// Its messages, which follow live events until it opens; none until
    /// they come.
    page: Option<(Page, BTreeMap<u64, Message>)>,
    /// The channel opened before the page came, as this
    /// [`OpenChannel::generation`].
    opened: Option<u64>,
}

impl OpenChannel {
    /// Loads what the channel opens on ahead of a click: its latest page,
    /// and the one around the last message `read` when that's further back.
    pub(in super::super) fn load_ahead(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        read: Option<u64>,
    ) {
        // First, so nothing sent after the page is missed.
        discord.follow(&self.guild);
        if !self.synced {
            self.refresh(discord, done);
        }
        self.opens_at = read;
        let Some(order) = read.filter(|order| !self.reaches(*order) && !self.has_ahead(*order))
        else {
            return;
        };
        if discord.snapshots().borrow().status != Status::Online {
            return;
        }
        self.ahead = Some(Ahead {
            order,
            page: None,
            opened: None,
        });
        let (discord, done) = (discord.clone(), done.clone());
        let (room, guild, channel) = (self.room.clone(), self.guild.clone(), self.channel.clone());
        self.tasks.spawn(async move {
            let around = order.to_string();
            let result = discord
                .history(&guild, &channel, Span::Around(&around))
                .await
                .map_err(|error| error.to_string());
            let _ = done.send(Done::Ahead {
                room,
                order,
                result,
            });
        });
    }

    /// The page around `order` is here, or on its way.
    fn has_ahead(&self, order: u64) -> bool {
        self.ahead
            .as_ref()
            .is_some_and(|ahead| ahead.order == order)
    }

    /// Whether anything is still on its way of what it opens on.
    pub(in super::super) fn asked(&self) -> bool {
        let ahead = self.ahead.as_ref();
        self.latest_request.is_some() || ahead.is_some_and(|ahead| ahead.page.is_none())
    }

    /// Whether it opens on what's here or on its way, with `read` the last
    /// message read.
    pub(in super::super) fn opens_ready(&self, read: Option<u64>) -> bool {
        (self.synced || self.latest_request.is_some())
            && read.is_none_or(|order| self.reaches(order) || self.has_ahead(order))
    }

    /// The channel opens around `order`: gives it the page loaded ahead, once
    /// it's here. False when there's none.
    pub(super) fn open_ahead(&mut self, done: &UnboundedSender<Done>, order: u64) -> bool {
        let Some(mut ahead) = self.ahead.take_if(|ahead| ahead.order == order) else {
            return false;
        };
        if let Some((mut page, messages)) = ahead.page.take() {
            page.messages = messages.into_values().collect();
            self.around_came(done, order, self.generation, Ok(page));
        } else {
            ahead.opened = Some(self.generation);
            self.ahead = Some(ahead);
        }
        true
    }

    /// The page around `order` came, or can't be had.
    pub(in super::super) fn ahead_came(
        &mut self,
        done: &UnboundedSender<Done>,
        order: u64,
        result: Result<Page, String>,
    ) {
        let Some(mut ahead) = self.ahead.take_if(|ahead| ahead.order == order) else {
            return;
        };
        if let Some(generation) = ahead.opened {
            self.around_came(done, order, generation, result);
        } else if let Ok(mut page) = result {
            let messages = std::mem::take(&mut page.messages);
            let messages = messages
                .into_iter()
                .map(|message| (message.order(), message));
            ahead.page = Some((page, messages.collect()));
            self.ahead = Some(ahead);
        }
    }

    /// As if the page had been asked for as the channel opened.
    fn around_came(
        &self,
        done: &UnboundedSender<Done>,
        order: u64,
        generation: u64,
        result: Result<Page, String>,
    ) {
        let _ = done.send(Done::History {
            room: self.room.clone(),
            load: Load::Around(order),
            generation,
            result,
        });
    }

    /// Has the page loaded ahead follow a live event, as messages kept do.
    pub(super) fn ahead_live(&mut self, event: &Live) {
        if let Some((_, messages)) = self.ahead.as_mut().and_then(|ahead| ahead.page.as_mut()) {
            let _ = change(messages, &self.channel, event);
        }
    }

    /// The addresses of the previews and avatars of the `count` messages it
    /// opens on.
    pub(in super::super) fn media_ahead(&self, names: &Names, count: usize) -> Vec<String> {
        let ahead = self.ahead.as_ref().and_then(|ahead| ahead.page.as_ref());
        if ahead.is_none() && self.ahead.is_some() {
            // Its latest page came first, and isn't what it opens on.
            return vec![];
        }
        let messages = ahead.map_or(&self.shown.messages, |(_, messages)| messages);
        let read = self.opens_at.unwrap_or(u64::MAX);
        // Few unread show under the ones before them.
        let unread = messages.range((Bound::Excluded(read), Bound::Unbounded));
        let before = messages.range(..=read).rev();
        self.media_of(
            names,
            unread.chain(before).take(count).map(|(_, message)| message),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discord_text::tests::sends::{ids, message, page, shown};

    /// A channel read up to 2, with the page around it asked for ahead.
    fn guessed() -> OpenChannel {
        let mut open = OpenChannel::new("discord:10:11").unwrap();
        open.loaded(Load::Latest, shown(page(100..=149)));
        open.opens_at = Some(2);
        open.ahead = Some(Ahead {
            order: 2,
            page: None,
            opened: None,
        });
        open
    }

    fn opened(finished: &mut tokio::sync::mpsc::UnboundedReceiver<Done>) -> Option<(u64, Page)> {
        match finished.try_recv() {
            Ok(Done::History {
                load: Load::Around(2),
                generation,
                result: Ok(page),
                ..
            }) => Some((generation, page)),
            _ => None,
        }
    }

    #[test]
    fn a_page_loaded_ahead_is_there_as_the_channel_opens_and_up_to_date() {
        let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let mut open = guessed();
        assert!(open.asked() && open.opens_ready(Some(2)));
        assert!(!open.opens_ready(Some(9)), "read up to elsewhere since");
        open.ahead_came(&done, 2, Ok(shown(page(1..=6))));
        assert!(!open.asked());
        assert!(finished.try_recv().is_err(), "it isn't open yet");
        open.live(&Live::Deleted {
            channel: "11".into(),
            id: "4".into(),
        });
        let mut edited = message("5", None);
        edited.content = "changed".into();
        open.live(&Live::Updated(edited));

        assert!(open.open_ahead(&done, 2));
        let (generation, page) = opened(&mut finished).expect("at once");
        assert_eq!(generation, open.generation);
        assert_eq!(page.messages[3].content, "changed");
        open.loaded(Load::Around(2), page);
        assert_eq!(ids(&open), [1, 2, 3, 5, 6]);
        assert!(!open.open_ahead(&done, 2), "used up");
    }

    #[test]
    fn a_page_still_on_its_way_shows_as_it_comes() {
        let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
        let mut open = guessed();
        assert!(open.open_ahead(&done, 2));
        assert!(finished.try_recv().is_err());
        open.ahead_came(&done, 2, Ok(shown(page(1..=6))));
        assert!(opened(&mut finished).is_some());
        assert!(!open.asked());
    }
}
