//! Discord's HTTP API, called the way the web client calls it.

use std::fmt::Write as _;

use std::{
    path::Path,
    sync::{Arc, RwLock},
};

use tokio::io::AsyncReadExt as _;

use anyhow::{Context, Result, anyhow, bail};

use reqwest::{
    Client, Method, RequestBuilder, Response, StatusCode,
    header::{self, HeaderName, HeaderValue},
};

use serde::Deserialize;

use serde_json::{Value, json};

use crate::{
    captcha::{self, Captcha},
    mfa,
};

use icebreak_discord_proto::{
    client,
    limits::{self, Limits, Refusals, Stopped},
    scheduled_event,
    search::{self, Params as _},
};

mod authorize_connection;
mod discoverable_guilds;
mod game_list;
mod incident_actions;
mod integrations;
mod members_page;
mod new;
mod profile;
mod read_json;
mod reporting;
mod saved_messages;
mod server_games;
mod server_managing;
mod sign_in;
mod top_emojis;
mod vanity;

pub(crate) use game_list::*;
pub use read_json::*;
pub use sign_in::Rejected;

const API: &str = "https://discord.com/api/v9";

/// The web client's page, which carries its build number.
const WEB_APP: &str = "https://discord.com/app";

const UNAUTHORIZED: &str = "Discord rejected the login. Link Discord again.";

/// A public server returned by Discord's Server Discovery endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoverableGuild {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub splash: Option<String>,
    pub members: u64,
    pub online: u64,
    pub vanity_url: Option<String>,
    pub verified: bool,
    pub partnered: bool,
}

/// One page of Server Discovery results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryPage {
    pub guilds: Vec<DiscoverableGuild>,
    pub total: u64,
}

/// How a message goes, besides what it says.
#[derive(Clone, Copy, Debug)]
pub struct Sending<'a> {
    /// Matches the message to its echo from the gateway.
    pub nonce: &'a str,
    /// The message it replies to, in the same channel.
    pub reply: Option<&'a str>,
    /// Whether a reply notifies the author of what it replies to.
    pub ping_reply: bool,
    /// Notifies nobody, as `@silent` does.
    pub silent: bool,
}

/// A poll to post, as Discord's "Create a Poll" dialog makes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewPoll {
    pub question: String,
    pub answers: Vec<NewAnswer>,
    /// How long it takes votes, in hours: up to 32 days'.
    pub hours: u32,
    pub multiselect: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewAnswer {
    pub text: String,
    /// The emoji itself, or a custom one's `name:id`, as a reaction takes it.
    pub emoji: Option<String>,
}

impl NewPoll {
    /// The poll as a message's `poll` field takes it. A custom emoji goes
    /// by its id alone, as Discord's client sends it.
    fn body(&self) -> Value {
        let answers: Vec<Value> = self
            .answers
            .iter()
            .map(|answer| {
                let mut media = json!({"text": answer.text});
                match answer.emoji.as_deref().map(|emoji| emoji.split_once(':')) {
                    Some(Some((_, id))) => media["emoji"] = json!({"id": id, "name": ""}),
                    Some(None) => media["emoji"] = json!({"name": answer.emoji}),
                    None => {}
                }
                json!({"poll_media": media})
            })
            .collect();
        json!({
            "question": {"text": self.question},
            "answers": answers,
            "allow_multiselect": self.multiselect,
            "duration": self.hours,
            "layout_type": 1,
        })
    }
}

/// The message flag of `@silent`: no push or desktop notifications.
const SUPPRESS_NOTIFICATIONS: u64 = 1 << 12;

/// The type of a message reference that forwards the message, rather than
/// replying to it.
const FORWARD: u64 = 1;

/// The most messages one history request returns.
pub const PAGE: usize = 50;

/// The most mentions one request to the Mentions inbox returns: Discord's
/// whole page, up to which Icebreak keeps them.
pub const MENTIONS_PAGE: usize = 100;

/// How many archived threads a page of a channel's list of threads holds,
/// as Discord's client asks for them.
pub const THREAD_PAGE: u32 = 25;

/// How many bans Bans fetches at a time, as Discord's client does; a
/// batch this full may have more after it.
pub const BANS_PAGE: usize = 1000;

/// What a members search gave: Discord's answer, or the seconds to wait
/// while it indexes the server.
#[derive(Debug)]
pub enum MembersSearch {
    Found(Value),
    Indexing(f64),
}

/// What a search of messages gave: Discord's page, or its answer that it's
/// still indexing, with the whole seconds its `Retry-After` asks to wait.
#[derive(Debug)]
pub enum Searched {
    Page(Value),
    Indexing(Option<u64>),
}

/// How many audit log entries Audit Log fetches at a time, as Discord's
/// client does; a page this full may have older ones.
pub const AUDIT_PAGE: usize = 50;

/// How many posts' messages Discord's client asks a forum for at a time.
pub const POSTS_PER_ASK: usize = 10;

/// Which of a channel's messages a page holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span<'a> {
    /// The newest.
    Latest,
    /// Those before a snowflake.
    Before(&'a str),
    /// Those after a snowflake, which Discord's client asks for as the
    /// timeline scrolls down through older messages.
    After(&'a str),
    /// Those on both sides of a snowflake, as for a jump to a message;
    /// Discord answers even when no message has it.
    Around(&'a str),
}

#[derive(Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
}

/// A file uploaded to Discord's storage, ready to attach to a message.
pub struct Upload {
    pub filename: String,
    pub uploaded_filename: String,
    /// Its alt text.
    pub description: Option<String>,
}

/// A file on disk to send.
#[derive(Clone, Debug)]
pub struct LocalFile {
    /// The name it goes under.
    pub name: String,
    pub path: std::path::PathBuf,
    /// How large it was when chosen: one that changed since isn't sent.
    pub size: Option<u64>,
    /// Its alt text.
    pub description: Option<String>,
}

impl From<(String, std::path::PathBuf)> for LocalFile {
    fn from((name, path): (String, std::path::PathBuf)) -> Self {
        Self {
            name,
            path,
            size: None,
            description: None,
        }
    }
}

/// The most files one message can carry.
/// A message's flag for a voice message (docs.discord.food, resources/message,
/// Message Flags): its audio attachment is shown as one.
pub const IS_VOICE_MESSAGE: u64 = 1 << 13;

pub const MAX_FILES: usize = 10;

/// The most channels one bulk read acknowledgement carries.
pub const ACK_BULK_LIMIT: usize = 100;

const MIB: u64 = 1024 * 1024;

/// The largest file this account may send, in bytes: by its Nitro, as
/// [`crate::service::Account::premium_type`], or in a server boosted to
/// `premium_tier` 2 or 3, by the server's, whichever allows more. These are
/// Discord's limits since August 2026. Its client's own constant without
/// Nitro is still 10 MiB, but the client raises every limit to at least
/// 20 MiB before checking a file or naming the limit.
pub fn upload_limit(premium_type: u8, premium_tier: Option<u8>) -> u64 {
    let own = match premium_type {
        2 => 500 * MIB,
        1 | 3 => 50 * MIB,
        _ => 20 * MIB,
    };
    let boosted = match premium_tier {
        Some(3) => 100 * MIB,
        Some(2) => 50 * MIB,
        _ => 0,
    };
    own.max(boosted)
}

/// The longest message this account may send or edit to, in characters, by
/// its Nitro, as [`crate::service::Account::premium_type`]: 4,000 with
/// Nitro (2) alone, whose perks are the only ones in Discord's client with
/// `INCREASED_MESSAGE_LENGTH`; 2,000 without, or with Nitro Classic (1) or
/// Nitro Basic (3).
pub fn message_limit(premium_type: u8) -> usize {
    match premium_type {
        2 => 4000,
        _ => 2000,
    }
}

/// Discord answered a download with this error status.
#[derive(Debug)]
pub struct Refused(pub StatusCode);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Discord answered {}", self.0)
    }
}

impl std::error::Error for Refused {}

impl Refused {
    /// Whether the host asked to be asked less.
    pub fn rate_limited(&self) -> bool {
        self.0 == StatusCode::TOO_MANY_REQUESTS
    }

    /// Whether the address may not be asked for, as once its signature ran
    /// out.
    pub fn forbidden(&self) -> bool {
        self.0 == StatusCode::FORBIDDEN
    }

    /// Whether the file isn't there any more.
    pub fn gone(&self) -> bool {
        matches!(self.0, StatusCode::NOT_FOUND | StatusCode::GONE)
    }
}

/// Part of a file from [`Api::download_part`], its bytes as they arrive.
pub struct FilePart<S> {
    /// Where its bytes start in the file: 0 when the server sent the whole
    /// file in place of the part asked for.
    pub start: u64,
    /// The whole file's size, when the server says.
    pub size: Option<u64>,
    pub chunks: S,
}

/// A `Content-Range` header's first byte and the file's whole size, when it
/// gives one: `bytes 100-199/1000` or `bytes 100-199/*`.
fn content_range(value: &str) -> Option<(u64, Option<u64>)> {
    let (range, size) = value.strip_prefix("bytes ")?.split_once('/')?;
    let start = range.split_once('-')?.0.trim().parse().ok()?;
    let size = match size.trim() {
        "*" => None,
        size => Some(size.parse().ok()?),
    };
    Some((start, size))
}

/// A download larger than it was allowed to be.
#[derive(Debug)]
pub struct TooLarge;

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the file is too large")
    }
}

impl std::error::Error for TooLarge {}

/// A download that Discord stopped answering for [`STALL`], given up so it
/// doesn't hold its turn.
#[derive(Debug)]
pub struct Stalled;

impl std::fmt::Display for Stalled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Discord stopped sending the file")
    }
}

impl std::error::Error for Stalled {}

/// How long a download may wait for Discord's next bytes. A connection lost
/// to a network change or sleep sends nothing more, and without a limit its
/// downloads would hold their turns, and every download after them would
/// wait, until Icebreak closed.
const STALL: std::time::Duration = std::time::Duration::from_secs(20);

/// Discord's own code and words for a refusal, in its error's chain: `{:#}`
/// shows them, and [`code`] finds the code.
#[derive(Debug)]
pub struct DiscordError {
    pub code: u64,
    pub message: String,
}

impl std::fmt::Display for DiscordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "code {}: {}", self.code, self.message)
    }
}

impl std::error::Error for DiscordError {}

/// The code Discord refused a request with, if it gave one.
pub fn code(error: &anyhow::Error) -> Option<u64> {
    error
        .downcast_ref::<DiscordError>()
        .map(|refusal| refusal.code)
}

/// Whether a failed [`Api::download`] may work if tried later: Discord was
/// out of reach, failed or asked Icebreak to slow down, rather than refusing the
/// file or Icebreak refusing what came.
pub fn may_work_later(error: &anyhow::Error) -> bool {
    match error.downcast_ref::<Refused>() {
        Some(Refused(status)) => {
            status.is_server_error()
                || matches!(
                    *status,
                    StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
                )
        }
        None => {
            error.downcast_ref::<reqwest::Error>().is_some()
                || error.downcast_ref::<Stalled>().is_some()
        }
    }
}

type CaptchaCallback = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// Clears the captcha notice when waiting for a browser solution ends or is dropped.
struct ClearCaptcha<'a>(&'a CaptchaCallback);

impl Drop for ClearCaptcha<'_> {
    fn drop(&mut self) {
        (self.0)(None);
    }
}

pub struct Api {
    http: Client,
    /// Empty without a login; Discord may refresh it in READY. Shared with the
    /// copies made for a plugin ([`Self::asking_for`]), as the limits are.
    token: std::sync::Arc<RwLock<String>>,
    /// The API's base URL: Discord's, or the test server's.
    pub(crate) base: String,
    limits: std::sync::Arc<Limits>,
    refusals: std::sync::Arc<Refusals>,
    /// Downloads going at once, so opening the emoji picker or a busy channel
    /// spreads its pictures out rather than asking for hundreds together.
    downloads: std::sync::Arc<tokio::sync::Semaphore>,
    /// Who the requests are for, when it isn't the person.
    asker: Option<limits::Asker>,
    /// [`STALL`], shorter in tests.
    stall: std::time::Duration,
    /// Called with `Some(url)` when Discord asks for a captcha on any request
    /// and with `None` once waiting ends.
    on_captcha: Option<CaptchaCallback>,
}

/// The most files Icebreak downloads from Discord at once. They share one HTTP/2
/// connection, as a browser's requests to one host do.
const DOWNLOADS: usize = 8;

mod plugin_rest;

#[cfg(test)]
mod tests;
