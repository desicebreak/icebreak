use super::*;

impl Account {
    /// The guilds this account is in, as the instance lists them.
    ///
    /// Every guild is put into the snapshot, so a list built from this call and
    /// one built from dispatches agree.
    pub fn guilds(&mut self, transport: &dyn Transport) -> Result<Vec<Guild>, Error> {
        let operation = named("GET /v1/users/@me/guilds")?;
        let body = self.client(transport).call(operation, &[])?;
        let guilds = read_list::<Guild>("guild", &body)?;
        for guild in &guilds {
            self.tracker.snapshot.put_guild(guild.clone());
        }
        Ok(guilds)
    }

    /// One piece of media, by the address a message gave for it.
    ///
    /// The address is the instance's own, so nothing else is trusted for it;
    /// the answer is bounded and its type checked, because a file a message
    /// carries is only as good as what the instance serves.
    pub fn picture(&mut self, transport: &dyn Transport, url: &str) -> Result<Vec<u8>, Error> {
        let address = url::Url::parse(url)
            .map_err(|err| Error::validation(format!("not a media address: {err}")))?;
        let request = crate::http::Request {
            method: crate::http::Method::Get,
            url: address.to_string(),
            headers: Vec::new(),
            body: None,
        };
        let answer = transport.execute(&request, &crate::http::Bounds::default())?;
        if !(200..300).contains(&answer.status) {
            return Err(answer.error());
        }
        Ok(answer.body)
    }

    /// The direct messages this account has open.
    ///
    /// A private channel names no guild, so it is a room of its own beside the
    /// guilds': the same list holds both, and a room's id says which it is.
    pub fn direct_messages(&mut self, transport: &dyn Transport) -> Result<Vec<Channel>, Error> {
        let operation = named("GET /v1/users/@me/channels")?;
        let body = self.client(transport).call(operation, &[])?;
        let channels: Vec<Channel> = read_list("channel", &body)?;
        Ok(channels
            .into_iter()
            .filter(|channel| !channel.kind.holds_channels())
            .collect())
    }

    /// The channels this account may see in `guild`.
    ///
    /// A guild's own list, read through the account's session: it is what turns
    /// a guild into rooms, so a room list has somewhere to go.
    pub fn channels(
        &mut self,
        transport: &dyn Transport,
        guild: &Id,
    ) -> Result<Vec<Channel>, Error> {
        let operation = named("GET /v1/guilds/{guild_id}/channels")?;
        let body = self.client(transport).call(operation, &[guild.as_str()])?;
        read_list::<Channel>("channel", &body)
    }

    /// The channels this account may see in each guild of `guilds`, fetched
    /// concurrently while preserving guild order and rate-limit observations.
    pub(crate) fn channels_many(
        &mut self,
        http: &crate::transport::Http,
        guilds: &[Id],
    ) -> Result<Vec<Vec<Channel>>, Error> {
        const MAX_CONCURRENT_CHANNELS: usize = 8;
        if guilds.is_empty() {
            return Ok(Vec::new());
        }
        let operation = named("GET /v1/guilds/{guild_id}/channels")?;
        let bounds = self.bounds;
        let calls: Vec<_> = {
            let client = self.client(http);
            guilds
                .iter()
                .map(|guild| client.prepare(operation, &[guild.as_str()], &[], None, None))
                .collect::<Result<_, _>>()?
        };
        let handle = tokio::runtime::Handle::try_current().map_err(|_| {
            Error::transport("the Fluxer transport was used outside a Tokio runtime")
        })?;
        let responses: Vec<Result<crate::http::Response, Error>> =
            tokio::task::block_in_place(|| {
                handle.block_on(async {
                    use futures_util::stream::{self, StreamExt as _};
                    stream::iter(
                        calls
                            .iter()
                            .map(|call| http.execute_async(&call.request, &bounds)),
                    )
                    .buffered(MAX_CONCURRENT_CHANNELS)
                    .collect()
                    .await
                })
            });
        let mut client = self.client(http);
        let mut out = Vec::with_capacity(calls.len());
        let mut first_err = None;
        for (call, response) in calls.iter().zip(responses) {
            let body = match response.and_then(|response| client.finish(call, response)) {
                Ok(body) => body,
                Err(err) => {
                    first_err.get_or_insert(err);
                    continue;
                }
            };
            match read_list::<Channel>("channel", &body) {
                Ok(channels) => out.push(channels),
                Err(err) => {
                    first_err.get_or_insert(err);
                }
            }
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(out)
    }

    /// A room's pinned messages.
    ///
    /// Each may come as the message itself or inside an entry that says when
    /// it was pinned; both are read.
    pub fn pins(&mut self, transport: &dyn Transport, room: &Id) -> Result<Vec<Message>, Error> {
        let operation = named(crate::api::messages::MessageRoute::Pins.key())?;
        let body = self.client(transport).call(operation, &[room.as_str()])?;
        let items = match &body {
            Value::Array(items) => items.as_slice(),
            Value::Object(object) => object
                .get("items")
                .or_else(|| object.get("messages"))
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice),
            _ => &[],
        };
        items
            .iter()
            .map(|item| {
                crate::model::read::<Message>("message", item.get("message").unwrap_or(item))
            })
            .collect()
    }

    /// A guild's active threads.
    pub fn threads(
        &mut self,
        transport: &dyn Transport,
        guild: &Id,
    ) -> Result<Vec<Channel>, Error> {
        let operation = named(crate::api::threads::ThreadRoute::Active.key())?;
        let body = self.client(transport).call(operation, &[guild.as_str()])?;
        read_list::<Channel>("thread", &body)
    }

    /// A channel's archived public threads, a page at a time.
    pub fn archived_threads(
        &mut self,
        transport: &dyn Transport,
        channel: &Id,
        page: &Page,
    ) -> Result<Vec<Channel>, Error> {
        let operation = named(crate::api::threads::ThreadRoute::ArchivedPublic.key())?;
        // `paged` hands back the items themselves, already deduplicated by id,
        // so they are read as they are rather than looked up in a wrapper.
        self.client(transport)
            .paged(operation, &[channel.as_str()], page, 1)?
            .into_iter()
            .map(|item| crate::model::read::<Channel>("thread", &item))
            .collect()
    }

    /// Starting a thread in a channel.
    pub fn create_thread(
        &mut self,
        transport: &dyn Transport,
        channel: &Id,
        name: &str,
        private: bool,
    ) -> Result<Channel, Error> {
        let operation = named(crate::api::threads::ThreadRoute::Create.key())?;
        let body = self.client(transport).call_with(
            operation,
            &[channel.as_str()],
            &[],
            Some(&json!({ "name": name, "type": if private { 12 } else { 11 } })),
        )?;
        crate::model::read::<Channel>("channel", &body)
    }

    /// Joining a thread.
    pub fn join_thread(&mut self, transport: &dyn Transport, channel: &Id) -> Result<(), Error> {
        let operation = named(crate::api::threads::ThreadRoute::Join.key())?;
        self.client(transport)
            .call(operation, &[channel.as_str()])
            .map(|_| ())
    }

    /// Leaving a thread.
    pub fn leave_thread(&mut self, transport: &dyn Transport, channel: &Id) -> Result<(), Error> {
        let operation = named(crate::api::threads::ThreadRoute::Leave.key())?;
        self.client(transport)
            .call(operation, &[channel.as_str()])
            .map(|_| ())
    }

    /// A guild's emoji and stickers, which a composer offers.
    pub fn expressions(
        &mut self,
        transport: &dyn Transport,
        guild: &Id,
    ) -> Result<(Vec<Expression>, Vec<Expression>), Error> {
        let emojis = named(crate::api::expressions::ExpressionRoute::Emojis.key())?;
        let stickers = named(crate::api::expressions::ExpressionRoute::Stickers.key())?;
        let mut client = self.client(transport);
        let emoji = client.call(emojis, &[guild.as_str()])?;
        let sticker = client.call(stickers, &[guild.as_str()])?;
        Ok((
            read_list::<Expression>("emoji", &emoji)?,
            read_list::<Expression>("sticker", &sticker)?,
        ))
    }

    /// A page of the guilds an instance lists for anybody to join, from
    /// `offset`, those matching `query` in `category` when given.
    pub fn discover(
        &mut self,
        transport: &dyn Transport,
        query: &str,
        category: Option<u32>,
        offset: u32,
    ) -> Result<ListedPage, Error> {
        let operation = named(crate::api::discovery::DiscoveryRoute::Guilds.key())?;
        let mut params = vec![
            ("limit", DISCOVERY_PAGE.to_string()),
            ("offset", offset.to_string()),
        ];
        let query = query.trim();
        if !query.is_empty() {
            params.push(("query", query.chars().take(100).collect()));
        }
        if let Some(category) = category {
            params.push(("category", category.to_string()));
        }
        let body = self
            .client(transport)
            .call_with(operation, &[], &params, None)?;
        let guilds = match body.get("guilds") {
            Some(guilds) => read_list::<Listed>("guild", guilds)?,
            None => Vec::new(),
        };
        let total = body
            .get("total")
            .and_then(Value::as_u64)
            .unwrap_or(guilds.len() as u64);
        Ok(ListedPage { guilds, total })
    }

    /// The categories an instance sorts its listed guilds by.
    pub fn discovery_categories(
        &mut self,
        transport: &dyn Transport,
    ) -> Result<Vec<Category>, Error> {
        let operation = named(crate::api::discovery::DiscoveryRoute::Categories.key())?;
        let body = self.client(transport).call(operation, &[])?;
        read_list::<Category>("category", &body)
    }

    /// Joining a listed guild, which the instance answers with nothing: the
    /// guild itself comes over the Gateway.
    pub fn join_discovered(&mut self, transport: &dyn Transport, guild: &Id) -> Result<(), Error> {
        let operation = named(crate::api::discovery::DiscoveryRoute::Join.key())?;
        self.client(transport)
            .call(operation, &[guild.as_str()])
            .map(|_| ())
    }

    /// Searching the instance's GIF provider, or with no query, what is
    /// trending there. Fluxer answers with one page of at most fifty.
    pub fn gifs(&mut self, transport: &dyn Transport, query: &str) -> Result<Vec<Gif>, Error> {
        let query = query.trim();
        let body = if query.is_empty() {
            let operation = named(crate::api::gifs::GifRoute::Trending.key())?;
            self.client(transport).call(operation, &[])?
        } else {
            let operation = named(crate::api::gifs::GifRoute::Search.key())?;
            let query: String = query.chars().take(256).collect();
            self.client(transport)
                .call_with(operation, &[], &[("q", query)], None)?
        };
        read_list::<Gif>("gif", &body)
    }
}
