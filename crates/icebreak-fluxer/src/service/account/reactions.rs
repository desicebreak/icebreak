use super::{Account, Error, Id, Transport, User, named, read_list};

impl Account {
    /// Who reacted to a message with `emoji`, as many as the instance lists
    /// at once.
    pub fn reactors(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
        emoji: &str,
    ) -> Result<Vec<User>, Error> {
        let operation =
            named("GET /v1/channels/{channel_id}/messages/{message_id}/reactions/{}/users")?;
        let body = self
            .client(transport)
            .call(operation, &[room.as_str(), message.as_str(), emoji])?;
        read_list("user", &body)
    }
}
