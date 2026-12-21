use super::{Account, Error, Id, Message, Page, Transport, named};

impl Account {
    /// A room's messages, newest first, each once.
    ///
    /// `pages` bounds the walk, so opening a room with a thousand messages does
    /// not read all of them; the room's own bound keeps what arrives.
    pub fn history(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        page: &Page,
        pages: usize,
    ) -> Result<Vec<Message>, Error> {
        let messages = self.fetch_history(transport, room, page, pages)?;
        self.tracker.snapshot.open_room(room.clone());
        for message in &messages {
            self.tracker.snapshot.put_message(message.clone());
        }
        Ok(messages)
    }

    /// Fetch without retaining a second timeline when the caller owns the cache.
    pub(crate) fn fetch_history(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        page: &Page,
        pages: usize,
    ) -> Result<Vec<Message>, Error> {
        let operation = named("GET /v1/channels/{channel_id}/messages")?;
        let items = self
            .client(transport)
            .paged(operation, &[room.as_str()], page, pages)?;
        let messages: Vec<Message> = items
            .iter()
            .filter_map(|item| crate::model::read::<Message>("message", item).ok())
            .collect();
        Ok(messages)
    }
}
