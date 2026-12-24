//! Frames: the JSON envelope every message is, and the one decompressor a
//! connection keeps for its whole life.
//!
//! Fluxer compresses a connection with `zstd-stream`, which is a single stream
//! across the connection including Hello. A decoder is therefore made once when
//! the socket opens and kept: making one per frame would lose the dictionary
//! the frames after the first depend on.

use crate::error::Error;

/// What a frame asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opcode {
    /// An event the tracker applies.
    Dispatch,
    /// The client's heartbeat.
    Heartbeat,
    /// The client's identifcation.
    Identify,
    /// The client's presence.
    PresenceUpdate,
    /// The client's voice state.
    VoiceStateUpdate,
    /// Reserved, and never sent.
    VoiceServerPing,
    /// Resuming a session.
    Resume,
    /// Asking the client to reconnect and resume.
    Reconnect,
    /// Asking for many guild members at once.
    RequestGuildMembers,
    /// The session is gone and must be identified again.
    InvalidSession,
    /// The connection's first frame.
    Hello,
    /// The server's answer to a heartbeat.
    HeartbeatAck,
    /// A protocol error, which the client reports and stops on.
    GatewayError,
    /// A voice signal, which the voice layer reads.
    VoiceSignal,
    /// Asking for one channel's members.
    LazyRequest,
    /// Asking how many members a guild has.
    RequestGuildCounts,
    /// Asking how many members a channel has.
    RequestChannelMemberCounts,
    /// Asking for a forum's unread state.
    ForumUnread,
}

impl Opcode {
    /// The number on the wire.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Dispatch => 0,
            Self::Heartbeat => 1,
            Self::Identify => 2,
            Self::PresenceUpdate => 3,
            Self::VoiceStateUpdate => 4,
            Self::VoiceServerPing => 5,
            Self::Resume => 6,
            Self::Reconnect => 7,
            Self::RequestGuildMembers => 8,
            Self::InvalidSession => 9,
            Self::Hello => 10,
            Self::HeartbeatAck => 11,
            Self::GatewayError => 12,
            Self::VoiceSignal => 13,
            Self::LazyRequest => 14,
            Self::RequestGuildCounts => 15,
            Self::RequestChannelMemberCounts => 16,
            Self::ForumUnread => 17,
        }
    }

    /// The opcode a number names, if this build knows it.
    ///
    /// A number this build does not know is `None`, which the session records
    /// and ignores rather than failing on: an instance may add one before
    /// Icebreak knows it.
    #[must_use]
    pub const fn from_number(number: u8) -> Option<Self> {
        Some(match number {
            0 => Self::Dispatch,
            1 => Self::Heartbeat,
            2 => Self::Identify,
            3 => Self::PresenceUpdate,
            4 => Self::VoiceStateUpdate,
            5 => Self::VoiceServerPing,
            6 => Self::Resume,
            7 => Self::Reconnect,
            8 => Self::RequestGuildMembers,
            9 => Self::InvalidSession,
            10 => Self::Hello,
            11 => Self::HeartbeatAck,
            12 => Self::GatewayError,
            13 => Self::VoiceSignal,
            14 => Self::LazyRequest,
            15 => Self::RequestGuildCounts,
            16 => Self::RequestChannelMemberCounts,
            17 => Self::ForumUnread,
            _ => return None,
        })
    }
}

/// One frame, as its fields are named on the wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    /// What the frame asks for.
    pub op: u8,
    /// Its payload, which the opcode decides the shape of.
    pub d: Option<serde_json::Value>,
    /// The sequence number, on a dispatch.
    pub s: Option<u64>,
    /// The event's name, on a dispatch.
    pub t: Option<String>,
}

impl Envelope {
    /// Reads a frame, keeping a number this build does not know.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let envelope: RawEnvelope = serde_json::from_slice(bytes)
            .map_err(|err| Error::api(format!("a Gateway frame was not Fluxer's: {err}")))?;
        Ok(Self {
            op: envelope.op,
            d: envelope.d,
            s: envelope.s,
            t: envelope.t,
        })
    }

    /// The opcode, if this build knows it.
    #[must_use]
    pub const fn opcode(&self) -> Option<Opcode> {
        Opcode::from_number(self.op)
    }

    /// The frame as it is sent.
    pub fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        serde_json::to_vec(&RawEnvelopeRef {
            op: self.op,
            d: self.d.as_ref(),
            s: self.s,
            t: self.t.as_deref(),
        })
        .map_err(|err| Error::validation(format!("a Gateway frame cannot be sent: {err}")))
    }

    /// The sequence number the tracker has applied, which is the only one a
    /// resume may name.
    #[must_use]
    pub const fn sequence(&self) -> Option<u64> {
        self.s
    }
}

#[derive(serde::Deserialize)]
struct RawEnvelope {
    op: u8,
    d: Option<serde_json::Value>,
    s: Option<u64>,
    t: Option<String>,
}

#[derive(serde::Serialize)]
struct RawEnvelopeRef<'a> {
    op: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    d: Option<&'a serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    t: Option<&'a str>,
}

/// One connection's decompressor.
///
/// `zstd-stream` keeps a dictionary across the whole connection, so this is
/// made once per socket and fed every frame in order. [`Plain`] is the same
/// contract without compression, which is what a test and an instance that
/// answered `encoding=json` use.
pub trait Decoder: Send {
    /// Feeds the bytes of one frame, returning the decompressed output.
    ///
    /// A frame may arrive in pieces and a piece may carry several frames, as a
    /// socket delivers bytes rather than messages, so this keeps the partial
    /// input and returns nothing until it can produce output.
    fn push(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Error>;

    /// Whether the decoder is waiting for the rest of a frame.
    fn is_partial(&self) -> bool;
}

/// Uncompressed frames, one per message.
#[derive(Debug, Default)]
pub struct Plain {
    pending: Vec<u8>,
    scan: Scan,
}

impl Plain {
    /// A decoder for a connection that is not compressed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Decoder for Plain {
    fn push(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.pending.extend_from_slice(bytes);
        // A frame ends at the end of a complete JSON value, which is what
        // makes fragmented delivery work without compression.
        if let Some(end) = self.scan.complete(&self.pending) {
            let frame = self.pending[..end].to_vec();
            self.pending.drain(..end);
            self.scan.reset();
            return Ok(Some(frame));
        }
        Ok(None)
    }

    fn is_partial(&self) -> bool {
        !self.pending.is_empty()
    }
}

/// Incremental scanner tracking JSON nesting across fragmented reads so each
/// incoming byte is inspected once.
#[derive(Clone, Copy, Debug, Default)]
struct Scan {
    at: usize,
    depth: usize,
    quoted: bool,
    escaped: bool,
    started: bool,
}

impl Scan {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// How many leading bytes of `bytes` hold one complete JSON value, if one
    /// finishes in the bytes appended since the previous call.
    fn complete(&mut self, bytes: &[u8]) -> Option<usize> {
        while self.at < bytes.len() {
            let index = self.at;
            let byte = bytes[index];
            self.at += 1;
            if self.quoted {
                if self.escaped {
                    self.escaped = false;
                } else if byte == b'\\' {
                    self.escaped = true;
                } else if byte == b'"' {
                    self.quoted = false;
                }
                continue;
            }
            match byte {
                b' ' | b'\n' | b'\r' | b'\t' => {}
                b'"' => {
                    self.quoted = true;
                    self.started = true;
                }
                b'{' | b'[' => {
                    self.depth += 1;
                    self.started = true;
                }
                b'}' | b']' => {
                    let Some(depth) = self.depth.checked_sub(1) else {
                        self.at = index;
                        return None;
                    };
                    self.depth = depth;
                    if self.depth == 0 && self.started {
                        return Some(index + 1);
                    }
                }
                _ => self.started = true,
            }
        }
        None
    }
}

/// A connection's compressor, kept for its whole life for the same reason.
/// The bytes of a frame, as the envelope writes them.
pub trait Encode {
    /// The frame as bytes.
    fn bytes(&self) -> Result<Vec<u8>, Error>;
}

impl Encode for Envelope {
    fn bytes(&self) -> Result<Vec<u8>, Error> {
        self.to_bytes()
    }
}

/// A connection's compressor: each frame is the next piece of its stream.
pub trait Encoder: Send {
    /// Compresses one frame as the next piece of the connection's stream.
    fn push(&mut self, frame: &[u8]) -> Result<Vec<u8>, Error>;
}

/// Frames sent as they are, for a connection that is not compressed.
#[derive(Debug, Default)]
pub struct Passthrough;

impl Encoder for Passthrough {
    fn push(&mut self, frame: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(frame.to_vec())
    }
}

/// A connection's decoder for `zstd-stream`.
///
/// One zstd stream runs for the whole connection, so this holds one
/// decompressor and writes every frame into it in order: the dictionary the
/// stream builds is then shared by every frame after the first. A frame may
/// arrive in pieces, and pieces may carry several frames, so the decompressed
/// bytes are kept until a complete JSON value ends in them.
pub struct Zstd {
    /// Writes compressed bytes in, takes decompressed bytes out: the stream is
    /// the decoder, and it is the same one for the connection's life.
    decoder: zstd::stream::write::Decoder<'static, Vec<u8>>,
    pending: Vec<u8>,
    scan: Scan,
    queued: std::collections::VecDeque<Vec<u8>>,
    max_output: usize,
}

impl std::fmt::Debug for Zstd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Zstd")
            .field("pending", &self.pending.len())
            .field("queued", &self.queued.len())
            .field("max_output", &self.max_output)
            .finish()
    }
}

impl Zstd {
    /// A decoder for one connection, refusing more than `max_output` bytes of
    /// one frame.
    pub fn new(max_output: usize) -> Result<Self, Error> {
        let decoder = zstd::stream::write::Decoder::new(Vec::new())
            .map_err(|err| Error::transport(format!("a zstd decoder could not be made: {err}")))?;
        Ok(Self {
            decoder,
            pending: Vec::new(),
            scan: Scan::default(),
            queued: std::collections::VecDeque::new(),
            max_output,
        })
    }

    fn feed(&mut self, bytes: &[u8]) -> Result<(), Error> {
        use std::io::Write as _;
        if bytes.is_empty() {
            return Ok(());
        }
        self.decoder.write_all(bytes).map_err(|err| {
            Error::api(format!("a Gateway frame could not be decompressed: {err}"))
        })?;
        self.decoder
            .flush()
            .map_err(|err| Error::api(format!("a Gateway frame could not be flushed: {err}")))?;
        let fresh = std::mem::take(self.decoder.get_mut());
        self.pending.extend_from_slice(&fresh);
        if self.pending.len() > self.max_output {
            return Err(Error::ability_frame(self.max_output));
        }
        while let Some(end) = self.scan.complete(&self.pending) {
            self.queued.push_back(self.pending[..end].to_vec());
            self.pending.drain(..end);
            self.scan.reset();
        }
        Ok(())
    }

    /// Feeds the bytes of one frame, returning every complete JSON value in it.
    ///
    /// A `zstd-stream` frame may end in the middle of a JSON value, so this
    /// keeps the rest until more arrives. The output is bounded, so an instance
    /// that decompresses to a bomb fails the connection rather than the process.
    pub fn decode(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        self.feed(bytes)?;
        Ok(self.queued.drain(..).collect())
    }

    /// Whether bytes of a frame are still waiting.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        !self.pending.is_empty() || !self.queued.is_empty()
    }
}

impl Decoder for Zstd {
    fn push(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.feed(bytes)?;
        Ok(self.queued.pop_front())
    }

    fn is_partial(&self) -> bool {
        Zstd::is_partial(self)
    }
}

/// A connection's compressor for `zstd-stream`.
///
/// One stream per connection, as the decoder is: each frame is the next piece
/// of it, so the dictionary the stream builds is shared by every frame after
/// the first.
pub struct ZstdEncoder {
    encoder: zstd::stream::Encoder<'static, Vec<u8>>,
}

impl std::fmt::Debug for ZstdEncoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ZstdEncoder")
    }
}

impl ZstdEncoder {
    /// A compressor for one connection.
    pub fn new() -> Result<Self, Error> {
        let encoder = zstd::stream::Encoder::new(Vec::new(), 0)
            .map_err(|err| Error::transport(format!("a zstd encoder could not be made: {err}")))?;
        Ok(Self { encoder })
    }
}

impl Encoder for ZstdEncoder {
    fn push(&mut self, frame: &[u8]) -> Result<Vec<u8>, Error> {
        use std::io::Write as _;
        self.encoder
            .write_all(frame)
            .map_err(|err| Error::api(format!("a Gateway frame could not be compressed: {err}")))?;
        // Flushing ends the frame in the stream without ending the stream, so
        // what has been produced so far is complete and can be sent.
        self.encoder
            .flush()
            .map_err(|err| Error::api(format!("a Gateway frame could not be flushed: {err}")))?;
        Ok(std::mem::take(self.encoder.get_mut()))
    }
}

#[cfg(test)]
mod tests;
