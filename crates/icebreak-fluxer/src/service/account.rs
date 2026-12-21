//! One account's runtime: its session, its limits, its state, and the
//! operations the window asks it for.
//!
//! Every operation here goes through [`crate::client::Client`], so it names an
//! operation from the catalog, carries this account's own token, is limited by
//! this account's own buckets, and — for anything outside the window's reach —
//! is refused before a request exists. Nothing here opens a socket: the
//! transport is the caller's, which is what lets the conformance tests drive a
//! whole account against the fake.

use std::time::Instant;

use serde_json::{Value, json};

use crate::api::catalog::{self, Operation};
use crate::client::{Client, Page};
use crate::error::Error;
use crate::http::rate_limit::Limiter;
use crate::http::{Bounds, Session, Transport};
use crate::id::FluxerAccountKey;
use crate::instance::Discovered;
use crate::model::{
    Category, Channel, Expression, Gif, Guild, Id, Message, Snapshot, Tracker, User,
};

/// What an account needs to exist.
pub struct Parts {
    /// Who the account is.
    pub key: FluxerAccountKey,
    /// What its instance published.
    pub discovered: Discovered,
    /// Its token and headers.
    pub session: Session,
    /// How long it may be asked to wait.
    pub retry_cap: std::time::Duration,
    /// How many messages of an open room it keeps.
    pub max_messages: usize,
    /// How many rooms it may have open at once.
    pub max_open_rooms: usize,
    /// How many guilds may keep their members at once.
    pub max_active_guilds: usize,
    /// What one response may cost.
    pub bounds: Bounds,
}

/// One signed-in account.
pub struct Account {
    key: FluxerAccountKey,
    discovered: Discovered,
    session: Session,
    limiter: Limiter,
    tracker: Tracker,
    bounds: Bounds,
    /// The last Gateway sequence the tracker applied, which a resume names.
    sequence: Option<u64>,
}

impl Account {
    /// An account with no state yet, which its first `READY` fills.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            key: parts.key,
            discovered: parts.discovered,
            session: parts.session,
            limiter: Limiter::new(parts.retry_cap),
            tracker: Tracker::new(
                parts.max_messages,
                parts.max_open_rooms,
                parts.max_active_guilds,
            ),
            bounds: parts.bounds,
            sequence: None,
        }
    }

    /// Who the account is.
    #[must_use]
    pub const fn key(&self) -> &FluxerAccountKey {
        &self.key
    }

    /// What this account knows, as the tracker has applied it.
    #[must_use]
    pub const fn snapshot(&self) -> &Snapshot {
        &self.tracker.snapshot
    }

    /// What its instance published.
    #[must_use]
    pub const fn discovered(&self) -> &Discovered {
        &self.discovered
    }

    /// The sequence the tracker has applied, which a resume names.
    #[must_use]
    pub const fn sequence(&self) -> Option<u64> {
        self.sequence
    }

    /// Applies a dispatch and records its sequence.
    ///
    /// The sequence is what the Gateway's next heartbeat and any resume name,
    /// so an event is acknowledged here and nowhere else.
    pub fn apply(
        &mut self,
        sequence: Option<u64>,
        event: &crate::gateway::Event,
    ) -> crate::model::Applied {
        let applied = self.tracker.apply(sequence, event);
        if matches!(
            applied,
            crate::model::Applied::Now | crate::model::Applied::Ignored
        ) && let Some(sequence) = sequence
        {
            self.sequence = Some(sequence);
        }
        applied
    }

    /// Opens a room, which starts keeping its messages.
    pub fn open_room(&mut self, room: Id) {
        self.tracker.snapshot.open_room(room);
    }

    /// Closes it, forgetting its messages.
    pub fn close_room(&mut self, room: &Id) {
        self.tracker.snapshot.close_room(room);
    }

    /// Closes every open room, which is what leaving the window's rooms does.
    pub fn close_room_everywhere(&mut self) {
        let open: Vec<Id> = self
            .tracker
            .snapshot
            .open_rooms()
            .into_iter()
            .cloned()
            .collect();
        for room in open {
            self.tracker.snapshot.close_room(&room);
        }
    }

    /// A client for one call, borrowing this account's session and limits.
    #[must_use]
    pub fn client<'a>(&'a mut self, transport: &'a dyn Transport) -> Client<'a> {
        Client {
            session: &self.session,
            limiter: &mut self.limiter,
            transport,
            endpoints: &self.discovered.endpoints,
            bounds: self.bounds,
        }
    }

    /// The account's own user, which `READY` normally brought already.
    pub fn me(&mut self, transport: &dyn Transport) -> Result<User, Error> {
        let operation = named("GET /v1/users/@me")?;
        let body = self.client(transport).call(operation, &[])?;
        let me = crate::model::read::<User>("user", &body)?;
        self.tracker.snapshot.me = Some(me.clone());
        Ok(me)
    }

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
        let operation = named("GET /v1/channels/{channel_id}/messages")?;
        let items = self
            .client(transport)
            .paged(operation, &[room.as_str()], page, pages)?;
        let messages: Vec<Message> = items
            .iter()
            .filter_map(|item| crate::model::read::<Message>("message", item).ok())
            .collect();
        self.tracker.snapshot.open_room(room.clone());
        for message in &messages {
            self.tracker.snapshot.put_message(message.clone());
        }
        Ok(messages)
    }

    /// Sends a message, answering with what the instance stored.
    ///
    /// The text is checked against the instance's own limit before it is sent,
    /// so an oversized message is refused here rather than by the server.
    pub fn send(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        body: &str,
        reply_to: Option<&Id>,
    ) -> Result<Message, Error> {
        let limit = self.discovered.limits.message_length;
        if limit > 0 && body.chars().count() > usize::try_from(limit).unwrap_or(usize::MAX) {
            return Err(Error::capability(format!(
                "this instance takes messages up to {limit} characters"
            )));
        }
        if body.trim().is_empty() {
            return Err(Error::validation("an empty message cannot be sent"));
        }
        let mut payload = json!({ "content": body });
        if let Some(reply_to) = reply_to {
            let object = payload.as_object_mut().expect("an object");
            object.insert(
                "message_reference".to_owned(),
                json!({ "message_id": reply_to.as_str() }),
            );
        }
        let operation = named("POST /v1/channels/{channel_id}/messages")?;
        let answer =
            self.client(transport)
                .call_with(operation, &[room.as_str()], &[], Some(&payload))?;
        let message = crate::model::read::<Message>("message", &answer)?;
        self.tracker.snapshot.put_message(message.clone());
        Ok(message)
    }

    /// Changes a message's text.
    pub fn edit(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
        body: &str,
    ) -> Result<Message, Error> {
        if body.trim().is_empty() {
            return Err(Error::validation("an empty message cannot be sent"));
        }
        let operation = named("PATCH /v1/channels/{channel_id}/messages/{message_id}")?;
        let answer = self.client(transport).call_with(
            operation,
            &[room.as_str(), message.as_str()],
            &[],
            Some(&json!({ "content": body })),
        )?;
        let message = crate::model::read::<Message>("message", &answer)?;
        self.tracker.snapshot.put_message(message.clone());
        Ok(message)
    }

    /// Deletes a message.
    pub fn delete(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
    ) -> Result<(), Error> {
        let operation = named("DELETE /v1/channels/{channel_id}/messages/{message_id}")?;
        self.client(transport)
            .call(operation, &[room.as_str(), message.as_str()])?;
        self.tracker.snapshot.remove_message(room, message);
        Ok(())
    }

    /// Reacts to a message.
    pub fn react(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
        emoji: &str,
    ) -> Result<(), Error> {
        let operation =
            named("PUT /v1/channels/{channel_id}/messages/{message_id}/reactions/{}/@me")?;
        self.client(transport)
            .call(operation, &[room.as_str(), message.as_str(), emoji])?;
        Ok(())
    }

    /// Takes a reaction back.
    pub fn unreact(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
        emoji: &str,
    ) -> Result<(), Error> {
        let operation =
            named("DELETE /v1/channels/{channel_id}/messages/{message_id}/reactions/{}/@me")?;
        self.client(transport)
            .call(operation, &[room.as_str(), message.as_str(), emoji])?;
        Ok(())
    }

    /// Marks the room read up to a message.
    pub fn mark_read(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        message: &Id,
    ) -> Result<(), Error> {
        let operation = named("POST /v1/channels/{channel_id}/messages/{message_id}/ack")?;
        self.client(transport)
            .call(operation, &[room.as_str(), message.as_str()])?;
        Ok(())
    }

    /// Says that this account is typing.
    pub fn typing(&mut self, transport: &dyn Transport, room: &Id) -> Result<(), Error> {
        let operation = named("POST /v1/channels/{channel_id}/typing")?;
        self.client(transport).call(operation, &[room.as_str()])?;
        Ok(())
    }

    /// Searches a guild's messages, or a direct message's, a page at a time.
    pub fn search(
        &mut self,
        transport: &dyn Transport,
        asked: &SearchAsked,
    ) -> Result<SearchPage, Error> {
        let operation = named(crate::api::messages::MessageRoute::Search.key())?;
        let (sort_by, sort_order) = match asked.order {
            SearchOrder::Newest => ("timestamp", "desc"),
            SearchOrder::Oldest => ("timestamp", "asc"),
            SearchOrder::Relevant => ("relevance", "desc"),
        };
        let mut body = json!({
            "scope": "current",
            "content": asked.query,
            "hits_per_page": SEARCH_PAGE,
            // The instance counts pages from one.
            "page": asked.page.saturating_add(1),
            "sort_by": sort_by,
            "sort_order": sort_order,
        });
        match &asked.guild {
            Some(guild) => body["context_guild_id"] = json!(guild.as_str()),
            None => body["context_channel_id"] = json!(asked.channel.as_str()),
        }
        let body = self
            .client(transport)
            .call_with(operation, &[], &[], Some(&body))?;
        if body.get("indexing").and_then(Value::as_bool) == Some(true) {
            return Ok(SearchPage {
                indexing: true,
                ..SearchPage::default()
            });
        }
        let messages = match body.get("messages") {
            Some(messages) => read_list::<Message>("message", messages)?,
            None => Vec::new(),
        };
        let total = body
            .get("total")
            .and_then(Value::as_u64)
            .map_or(messages.len() as u32, |total| {
                u32::try_from(total).unwrap_or(u32::MAX)
            });
        Ok(SearchPage {
            messages,
            total,
            indexing: false,
        })
    }

    /// A guild's members, paged.
    ///
    /// `pages` follows the list past its first page, which is what a member
    /// sidebar needs: a guild of six hundred people is six pages, and reading
    /// one would show a hundred.
    pub fn members(
        &mut self,
        transport: &dyn Transport,
        guild: &Id,
        page: &Page,
        pages: usize,
    ) -> Result<Vec<Value>, Error> {
        let operation = named("GET /v1/guilds/{guild_id}/members")?;
        self.client(transport)
            .paged(operation, &[guild.as_str()], page, pages)
    }

    /// Bans someone from a guild.
    pub fn ban(&mut self, transport: &dyn Transport, guild: &Id, user: &Id) -> Result<(), Error> {
        let operation = named("PUT /v1/guilds/{guild_id}/bans/{user_id}")?;
        self.client(transport)
            .call(operation, &[guild.as_str(), user.as_str()])?;
        Ok(())
    }

    /// Pardons them.
    pub fn unban(&mut self, transport: &dyn Transport, guild: &Id, user: &Id) -> Result<(), Error> {
        let operation = named("DELETE /v1/guilds/{guild_id}/bans/{user_id}")?;
        self.client(transport)
            .call(operation, &[guild.as_str(), user.as_str()])?;
        Ok(())
    }

    /// Writes a note about someone, which only this account sees.
    pub fn set_note(
        &mut self,
        transport: &dyn Transport,
        user: &Id,
        note: &str,
    ) -> Result<(), Error> {
        let operation = named("PUT /v1/users/@me/notes/{target_id}")?;
        self.client(transport).call_with(
            operation,
            &[user.as_str()],
            &[],
            Some(&json!({ "note": note })),
        )?;
        Ok(())
    }

    /// This account's own settings.
    pub fn settings(&mut self, transport: &dyn Transport) -> Result<Value, Error> {
        let operation = named("GET /v1/users/@me/settings")?;
        self.client(transport).call(operation, &[])
    }

    /// The regions a call here may use.
    pub fn call_regions(&mut self, transport: &dyn Transport, room: &Id) -> Result<Value, Error> {
        let operation = named("GET /v1/channels/{channel_id}/rtc-regions")?;
        self.client(transport).call(operation, &[room.as_str()])
    }

    /// How long between messages in this room, when the instance says.
    pub fn slowmode(&mut self, transport: &dyn Transport, room: &Id) -> Result<Value, Error> {
        let operation = named("GET /v1/channels/{channel_id}/slowmode")?;
        self.client(transport).call(operation, &[room.as_str()])
    }

    /// Asks the instance for the grant that joins `room`'s call.
    ///
    /// The grant names the call's endpoint and token; it is the only thing a
    /// call needs from Fluxer, and it comes from this account's own session.
    pub fn call_grant(
        &mut self,
        transport: &dyn Transport,
        room: &Id,
        guild: Option<&Id>,
    ) -> Result<crate::voice::Answered, Error> {
        let operation = named("POST /v1/voice/join")?;
        let mut body = json!({ "channel_id": room.as_str() });
        if let Some(guild) = guild {
            body["guild_id"] = json!(guild.as_str());
        }
        let answer = self
            .client(transport)
            .call_with(operation, &[], &[], Some(&body))?;
        // The instance answers with the grant itself, or under `voice`.
        let grant = crate::model::read::<crate::voice::Grant>("grant", &answer)?;
        Ok(crate::voice::Answered {
            grant,
            // Fluxer's own transport key is the instance's, not end-to-end
            // encryption, and this stays false so the window can never say
            // otherwise.
            e2e: false,
            peer_to_peer: answer
                .get("peer_to_peer")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            transport_key: answer
                .get("transport_key")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    /// Signs this account out, everywhere the instance allows.
    pub fn logout(&mut self, transport: &dyn Transport) -> Result<(), Error> {
        let operation = named("POST /v1/auth/logout")?;
        let _ = self.client(transport).call(operation, &[]);
        self.limiter.clear();
        self.session.token.wipe();
        Ok(())
    }

    /// Whether a bucket is over its limit, and for how long.
    #[must_use]
    pub fn wait(&self, operation: &Operation) -> Option<std::time::Duration> {
        let bucket = crate::http::rate_limit::Bucket::new(operation.template, None::<String>);
        self.limiter.wait_for(&bucket, Instant::now())
    }
}

/// The operation a key names, refusing one this build does not have typed.
fn named(key: &str) -> Result<&'static Operation, Error> {
    catalog::find(key)
        .ok_or_else(|| Error::unsupported(format!("{key} is not a documented operation")))
}

/// A list of models from an answer that may be bare or under a name.
/// How many guilds a page of discovery holds, the most Fluxer gives.
pub const DISCOVERY_PAGE: u32 = 48;

/// A guild an instance lists for anybody to join.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Listed {
    /// The guild.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// Its icon's hash.
    #[serde(default)]
    pub icon: Option<String>,
    /// What it says about itself.
    #[serde(default)]
    pub description: Option<String>,
    /// How many members it has.
    #[serde(default)]
    pub member_count: u64,
    /// How many of them are online.
    #[serde(default)]
    pub online_count: u64,
}

/// One page of discovery.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListedPage {
    /// The guilds on this page.
    pub guilds: Vec<Listed>,
    /// How many match in all.
    pub total: u64,
}

/// How many messages a page of search results holds, the most Fluxer gives.
pub const SEARCH_PAGE: u32 = 25;

/// The order search results come in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchOrder {
    /// The newest first.
    #[default]
    Newest,
    /// The oldest first.
    Oldest,
    /// The best matches first.
    Relevant,
}

/// One page of a search, as it was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAsked {
    /// The guild searched, or none for a direct message.
    pub guild: Option<Id>,
    /// The channel the search was started from.
    pub channel: Id,
    /// What to look for.
    pub query: String,
    /// In what order.
    pub order: SearchOrder,
    /// Which page, from 0.
    pub page: u32,
}

/// One page of search results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchPage {
    /// The messages found on this page.
    pub messages: Vec<Message>,
    /// How many were found in all.
    pub total: u32,
    /// The instance is still indexing what was searched, and found nothing yet.
    pub indexing: bool,
}

fn read_list<T: serde::de::DeserializeOwned>(what: &str, body: &Value) -> Result<Vec<T>, Error> {
    let items = match body {
        Value::Array(items) => items.clone(),
        Value::Object(object) => object
            .get("items")
            .or_else(|| object.get("guilds"))
            .or_else(|| object.get("channels"))
            .or_else(|| object.get("messages"))
            .or_else(|| object.get("threads"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Value::Null => Vec::new(),
        _ => return Err(Error::api("a list was not a list")),
    };
    items
        .iter()
        .map(|item| crate::model::read::<T>(what, item))
        .collect()
}

#[cfg(test)]
mod tests;

mod directory;
