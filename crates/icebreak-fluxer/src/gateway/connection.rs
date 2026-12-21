//! Running a session: what to send, what to do with what arrives, and what to
//! do when the line ends.
//!
//! The loop is a step at a time rather than a task of its own, so a caller
//! decides when it runs: the account's actor drives it on its own task, and a
//! test drives it with a canned socket and a clock it controls. Nothing here
//! sleeps, and nothing here spawns.

use std::time::{Duration, Instant};

use super::codec::{Decoder, Encoder, Envelope, Opcode};
use super::commands::{Command, Identify};
use super::events::Event;
use super::session::{Ending, Session, State, Transition};
use super::{Bounds, Socket};
use crate::error::{Error, Secret};

/// What one step of a session produced.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The session is connected and waiting to come up.
    Waiting,
    /// An event the tracker should apply, with its sequence.
    Event {
        /// The sequence, which is what acknowledges it.
        sequence: Option<u64>,
        /// The event.
        event: Event,
    },
    /// The session is ready.
    Ready,
    /// A command that has to be sent before the next step.
    Send(Command),
    /// The line ended, and what happens next.
    Ended(Transition),
}

/// One connection, as a session over a socket.
pub struct Connection {
    session: Session,
    decoder: Box<dyn Decoder>,
    encoder: Box<dyn Encoder>,
    token: Secret,
    identify: Identify,
    bounds: Bounds,
    /// The session id the instance gave, kept to see a change.
    started: bool,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection")
            .field("state", &self.session.state())
            .field("sequence", &self.session.acknowledged())
            .finish()
    }
}

impl Connection {
    /// A connection that has opened its socket but not yet said anything.
    ///
    /// `decoder` and `encoder` are the connection's for its whole life: a
    /// `zstd-stream` connection keeps one of each, and a plain one uses
    /// [`super::codec::Plain`] and [`super::codec::Passthrough`].
    #[must_use]
    pub fn new(
        token: Secret,
        identify: Identify,
        decoder: Box<dyn Decoder>,
        encoder: Box<dyn Encoder>,
        bounds: Bounds,
    ) -> Self {
        Self {
            session: Session::new(bounds.max_resume_frames, bounds.max_queued_commands),
            decoder,
            encoder,
            token,
            identify,
            bounds,
            started: false,
        }
    }

    /// Where the session is.
    #[must_use]
    pub const fn state(&self) -> State {
        self.session.state()
    }

    /// The sequence the tracker has applied.
    #[must_use]
    pub const fn sequence(&self) -> Option<u64> {
        self.session.acknowledged()
    }

    /// The session.
    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    /// Takes fresh codecs for a new socket.
    ///
    /// A `zstd-stream` runs for one connection and starts again, magic and
    /// dictionary, on the next: feeding a new stream into the old decoder is
    /// what reads as corruption. The session itself stays, because that is what
    /// a resume names.
    pub fn reopen(&mut self, decoder: Box<dyn Decoder>, encoder: Box<dyn Encoder>) {
        self.decoder = decoder;
        self.encoder = encoder;
    }

    /// Says the socket went away without the protocol saying why.
    ///
    /// A read that failed, or a frame that never arrived, is a lost line: the
    /// session has to know, because the next socket's Hello is only taken by a
    /// connection that is opening one. Without this the session stayed `Alive`
    /// and every reconnect was refused as "Hello came when no connection was
    /// opening".
    pub fn lost(&mut self) -> Transition {
        self.session.ended(Ending::Lost)
    }

    /// The instance closed the socket with `code`, which says what comes next.
    ///
    /// A refused token stops the account; a session the instance timed out or
    /// whose sequence it refused starts again; anything else resumes, which
    /// Fluxer allows for a minute after the line ends.
    pub fn closed(&mut self, code: Option<u16>) -> Transition {
        let ending = match code {
            Some(4004) => Ending::AuthFailed("the instance refused the token".to_owned()),
            Some(4010 | 4012) => Ending::Protocol(format!(
                "the instance closed with {}",
                code.unwrap_or_default()
            )),
            Some(4007 | 4009) => Ending::InvalidSession { resumable: false },
            _ => Ending::Lost,
        };
        self.session.ended(ending)
    }

    /// Whether the last heartbeat went unanswered until the next was due,
    /// which means the line is dead whatever the socket says.
    #[must_use]
    pub fn heartbeat_missed(&self, now: Instant) -> bool {
        self.session.is_awaiting_ack()
            && self.session.next_heartbeat().is_some_and(|due| now >= due)
    }

    /// When the next heartbeat is due, once Hello has set the clock.
    #[must_use]
    pub const fn next_heartbeat(&self) -> Option<Instant> {
        self.session.next_heartbeat()
    }

    /// The first thing to send on a fresh connection: identify or resume.
    pub fn opening(&self) -> Command {
        self.session
            .opening_command(self.token.expose(), &self.identify)
    }

    /// Takes one message from the socket and says what it means.
    ///
    /// The frame is decompressed by the connection's own decoder, which is what
    /// makes a fragmented or coalesced delivery read the same as a whole one.
    pub fn receive(&mut self, socket: &mut dyn Socket, now: Instant) -> Result<Step, Error> {
        let Some(bytes) = socket.recv()? else {
            return Ok(Step::Ended(self.session.ended(Ending::Lost)));
        };
        let Some(frame) = self.decoder.push(&bytes)? else {
            return Ok(Step::Waiting);
        };
        let envelope = Envelope::parse(&frame)?;
        self.frame(socket, envelope, now)
    }

    /// Pushes one already-read message through the decoder, or `None` while a
    /// fragmented one is still incomplete.
    pub fn decode(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        self.decoder.push(bytes)
    }

    /// What a frame does.
    pub fn frame(
        &mut self,
        socket: &mut dyn Socket,
        envelope: Envelope,
        now: Instant,
    ) -> Result<Step, Error> {
        let Some(opcode) = envelope.opcode() else {
            // An opcode this build does not know is kept rather than fatal: an
            // instance may add one first.
            return Ok(Step::Waiting);
        };
        match opcode {
            Opcode::Hello => {
                let interval = envelope
                    .d
                    .as_ref()
                    .and_then(|d| d.get("heartbeat_interval"))
                    .and_then(serde_json::Value::as_u64)
                    .ok_or_else(|| Error::api("Hello named no heartbeat interval"))?;
                self.session.hello(interval, jitter(interval), now)?;
                let opening = self.opening();
                send(socket, &mut self.encoder, &opening)?;
                Ok(Step::Send(opening))
            }
            // The instance asks for a heartbeat now, and closes the line if
            // none comes.
            Opcode::Heartbeat => {
                send(
                    socket,
                    &mut self.encoder,
                    &Command::Heartbeat {
                        sequence: self.session.acknowledged(),
                    },
                )?;
                Ok(Step::Waiting)
            }
            Opcode::HeartbeatAck => {
                self.session.heartbeat_ack();
                Ok(Step::Waiting)
            }
            Opcode::Reconnect => Ok(Step::Ended(self.session.ended(Ending::ReconnectAsked))),
            Opcode::InvalidSession => {
                // Fluxer, as Discord does, says in `d` whether the session
                // survives; anything else is read as not.
                let resumable = envelope
                    .d
                    .as_ref()
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                Ok(Step::Ended(
                    self.session.ended(Ending::InvalidSession { resumable }),
                ))
            }
            Opcode::GatewayError => {
                let code = envelope
                    .d
                    .as_ref()
                    .and_then(|d| d.get("code"))
                    .and_then(|code| code.as_str().or_else(|| code.as_u64().map(|_| "?")))
                    .unwrap_or("an unnamed error")
                    .to_owned();
                if code.contains("AUTHENTICATION") || code.contains("4014") {
                    Ok(Step::Ended(self.session.ended(Ending::AuthFailed(code))))
                } else {
                    Ok(Step::Ended(self.session.ended(Ending::Protocol(code))))
                }
            }
            Opcode::Dispatch => {
                let Some(name) = envelope.t.as_deref() else {
                    return Ok(Step::Ended(
                        self.session
                            .ended(Ending::Protocol("a dispatch named no event".to_owned())),
                    ));
                };
                let payload = envelope.d.clone().unwrap_or(serde_json::Value::Null);
                let event = Event::parse(name, payload)?;
                let sequence = envelope.sequence();
                if matches!(event, Event::Ready(_) | Event::Resumed(_)) {
                    let session_id = match &event {
                        Event::Ready(ready) => ready.session_id.clone(),
                        Event::Resumed(resumed) => resumed.session_id.clone(),
                        _ => None,
                    };
                    self.session.ready(session_id)?;
                    self.started = true;
                    if let Some(sequence) = sequence {
                        return Ok(Step::Event {
                            sequence: Some(sequence),
                            event,
                        });
                    }
                    return Ok(Step::Ready);
                }
                if let Some(sequence) = sequence {
                    self.session.dispatch(sequence, envelope);
                }
                Ok(Step::Event { sequence, event })
            }
            // A voice signal is the voice layer's, and the rest are the
            // server's to send, not the client's to answer.
            Opcode::VoiceSignal
            | Opcode::Identify
            | Opcode::PresenceUpdate
            | Opcode::VoiceStateUpdate
            | Opcode::VoiceServerPing
            | Opcode::Resume
            | Opcode::RequestGuildMembers
            | Opcode::LazyRequest
            | Opcode::RequestGuildCounts
            | Opcode::RequestChannelMemberCounts
            | Opcode::ForumUnread => Ok(Step::Waiting),
        }
    }

    /// Sends a heartbeat if one is due, which the caller does on its own clock.
    pub fn heartbeat(
        &mut self,
        socket: &mut dyn Socket,
        now: Instant,
    ) -> Result<Option<Command>, Error> {
        let Some(command) = self.session.heartbeat_due(now) else {
            return Ok(None);
        };
        send(socket, &mut self.encoder, &command)?;
        Ok(Some(command))
    }

    /// Records that the tracker applied `sequence`, which the next heartbeat
    /// and any resume then name.
    pub fn applied(&mut self, sequence: u64) {
        self.session.applied(sequence);
    }

    /// Sends a command, queueing it when the socket refuses so a drop does not
    /// lose what the person asked for.
    pub fn send(&mut self, socket: &mut dyn Socket, command: Command) -> Result<(), Error> {
        match send(socket, &mut self.encoder, &command) {
            Ok(()) => Ok(()),
            Err(_) => self.session.queue(command),
        }
    }

    /// Whether a heartbeat went unanswered for a whole interval, which means
    /// the connection is dead even if the socket has not said so.
    #[must_use]
    pub fn has_missed_heartbeat(&self) -> bool {
        self.session.is_awaiting_ack()
    }

    /// How long until the next heartbeat is due.
    #[must_use]
    pub fn heartbeat_in(&self, now: Instant) -> Option<Duration> {
        self.session
            .next_heartbeat()
            .map(|due| due.saturating_duration_since(now))
    }

    /// Whether the session has come up at least once.
    #[must_use]
    pub const fn started(&self) -> bool {
        self.started
    }

    /// The bounds this connection runs within.
    #[must_use]
    pub const fn bounds(&self) -> &Bounds {
        &self.bounds
    }
}

/// Encodes and sends one command.
fn send(
    socket: &mut dyn Socket,
    encoder: &mut Box<dyn Encoder>,
    command: &Command,
) -> Result<(), Error> {
    let frame = command.bytes()?;
    let compressed = encoder.push(&frame)?;
    socket.send(&compressed)
}

/// A jitter in `0..1` that needs no random number generator and does not put
/// every account on one instance in step.
fn jitter(interval_ms: u64) -> f64 {
    // The process id and the clock move independently of the other accounts'
    // starts, which is enough to spread them without a generator.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.subsec_nanos());
    let mixed = u64::from(nanos) ^ interval_ms.rotate_left(17) ^ u64::from(std::process::id());
    (mixed % 1000) as f64 / 1000.0
}

#[cfg(test)]
mod tests;
