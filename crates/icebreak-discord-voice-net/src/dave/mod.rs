//! DAVE, Discord's end-to-end encryption, for calls and Go Live streams. Its
//! MLS handshake follows songbird's `driver/tasks/ws.rs` (ISC), which ran
//! calls before, but answers with the messages to send instead of sending
//! them.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    num::NonZeroU16,
};

use davey::{Codec, DaveSession, MediaType, ProposalsOperationType, SessionStatus};

use crate::rtp;

use serenity_voice_model::{
    Event,
    payload::{
        DaveMlsCommitWelcome, DaveMlsInvalidCommitWelcome, DaveMlsKeyPackage,
        DaveMlsProposalsOperationType, DaveTransitionReady,
    },
};

mod proposals_group;

#[cfg(test)]
use proposals_group::*;

/// A message for the voice gateway.
#[derive(Debug)]
pub enum Out {
    Json(Event),
    Binary(Event),
}

pub struct Dave {
    user_id: u64,
    /// The MLS group's id: a guess until the voice server's messages name it.
    channel_id: u64,
    session: Option<DaveSession>,
    version: u16,
    pending: HashMap<u16, u16>,
    /// Who the voice server says is connected, which proposals must match.
    users: HashSet<u64>,
    /// The group was made anew and has no key yet, as it stays while nobody
    /// else is connected: frames are held, which the log says once.
    keyless: bool,
    /// Why the last encrypted frame couldn't be read, for the stream's log.
    pub unreadable: Option<String>,
}

#[cfg(test)]
mod tests;
