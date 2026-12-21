//! One connection's life: Hello, heartbeats, the sequence the tracker has
//! applied, and what each way a line can end means.
//!
//! The rules that matter are about the sequence. A dispatch is not acknowledged
//! when it arrives, but when the tracker has applied it, so a resume replays
//! exactly what the account has not seen. The replay comes from a bounded
//! buffer of the frames since the last acknowledged one: an instance that is
//! gone for longer than that buffer asks for a fresh identify instead.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::codec::{Envelope, Opcode};
use super::commands::{Command, Identify, Resume};
use crate::error::Error;

/// Where a connection is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// The socket is open and Hello has not arrived.
    Connecting,
    /// Hello arrived and the connection is alive.
    Alive,
    /// The session is ready.
    Ready,
    /// The line dropped or the instance asked to reconnect: resuming.
    Reconnecting,
    /// The session is gone and the connection must identify again.
    Identifying,
    /// The instance refused the session; the account must sign in again.
    Ended,
    /// The person closed it, or the account was removed.
    Closed,
}

impl State {
    /// Whether the connection is up and may send commands.
    #[must_use]
    pub const fn is_alive(self) -> bool {
        matches!(self, Self::Alive | Self::Ready)
    }

    /// Whether the session can be resumed rather than identified again.
    #[must_use]
    pub const fn is_resumable(self) -> bool {
        matches!(self, Self::Ready | Self::Reconnecting)
    }
}

/// Why a connection ended, which decides what happens next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The socket closed or the network went away.
    Lost,
    /// The instance sent opcode 7.
    ReconnectAsked,
    /// The instance sent opcode 9 with `d`.
    InvalidSession {
        /// Whether the instance said the session may be resumed.
        resumable: bool,
    },
    /// The instance refused the token: only signing in again helps.
    AuthFailed(String),
    /// The protocol was broken, with what was wrong.
    Protocol(String),
    /// The person closed it, or the account was removed.
    Closed,
}

/// One connection's state, and what it knows across reconnects.
#[derive(Debug)]
pub struct Session {
    state: State,
    /// The session id, as `READY` gave it.
    session_id: Option<String>,
    /// The last sequence the tracker applied, which is what a resume names.
    acknowledged: Option<u64>,
    /// The last sequence seen, applied or not.
    received: Option<u64>,
    /// Frames after the acknowledged sequence, for a resume's replay.
    replay: VecDeque<(u64, Envelope)>,
    /// The interval Hello asked for.
    heartbeat_interval: Duration,
    /// When the next heartbeat is due.
    next_heartbeat: Option<Instant>,
    /// Whether the last heartbeat is still unanswered.
    awaiting_ack: bool,
    /// How many reconnects have been tried in a row.
    attempts: u32,
    /// Events kept for a replay.
    max_replay: usize,
    /// A command that has been built and not yet sent, kept so a failed send
    /// does not lose it.
    queued: VecDeque<Command>,
    /// The most commands that may wait.
    max_queued: usize,
}

impl Session {
    /// A session that has not connected yet.
    #[must_use]
    pub fn new(max_replay: usize, max_queued: usize) -> Self {
        Self {
            state: State::Connecting,
            session_id: None,
            acknowledged: None,
            received: None,
            replay: VecDeque::new(),
            heartbeat_interval: Duration::from_secs(41_250 / 1000),
            next_heartbeat: None,
            awaiting_ack: false,
            attempts: 0,
            max_replay,
            max_queued,
            queued: VecDeque::new(),
        }
    }

    /// Where the connection is.
    #[must_use]
    pub const fn state(&self) -> State {
        self.state
    }

    /// The session id, once `READY` gave one.
    #[must_use]
    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    /// The sequence the tracker has applied.
    #[must_use]
    pub const fn acknowledged(&self) -> Option<u64> {
        self.acknowledged
    }

    /// The interval Hello asked for.
    #[must_use]
    pub const fn heartbeat_interval(&self) -> Duration {
        self.heartbeat_interval
    }

    /// When the next heartbeat is due.
    #[must_use]
    pub const fn next_heartbeat(&self) -> Option<Instant> {
        self.next_heartbeat
    }

    /// Whether a heartbeat is still unanswered.
    #[must_use]
    pub const fn is_awaiting_ack(&self) -> bool {
        self.awaiting_ack
    }

    /// Takes Hello, which starts the heartbeat clock.
    ///
    /// The first heartbeat is jittered into the interval, as the protocol asks,
    /// so many accounts on one instance do not beat together.
    pub fn hello(&mut self, interval_ms: u64, jitter: f64, now: Instant) -> Result<(), Error> {
        if !matches!(
            self.state,
            State::Connecting | State::Reconnecting | State::Identifying
        ) {
            return Err(Error::api("Hello came when no connection was opening"));
        }
        self.heartbeat_interval = Duration::from_millis(interval_ms.max(1));
        let first = self
            .heartbeat_interval
            .mul_f64(0.5 + jitter.clamp(0.0, 1.0) * 0.5);
        self.next_heartbeat = Some(now + first);
        self.awaiting_ack = false;
        self.state = State::Alive;
        Ok(())
    }

    /// Takes a heartbeat answer.
    pub fn heartbeat_ack(&mut self) {
        self.awaiting_ack = false;
    }

    /// Whether a heartbeat is due at `now`, and what to send if so.
    pub fn heartbeat_due(&mut self, now: Instant) -> Option<Command> {
        if !self.state.is_alive() {
            return None;
        }
        let due = self.next_heartbeat?;
        if now < due {
            return None;
        }
        // A missed answer is not waited on again: the connection is treated as
        // dead, which the caller sees through `has_missed_heartbeat`.
        self.next_heartbeat = Some(now + self.heartbeat_interval);
        self.awaiting_ack = true;
        Some(Command::Heartbeat {
            sequence: self.acknowledged,
        })
    }

    /// A dispatch the tracker has not applied yet.
    ///
    /// The sequence is kept for the replay and returned so the caller can apply
    /// the event; nothing is acknowledged until [`Session::applied`].
    pub fn dispatch(&mut self, sequence: u64, envelope: Envelope) -> Option<u64> {
        // A frame the account has already seen, or one out of order behind an
        // acknowledged sequence, is not applied twice.
        if self
            .acknowledged
            .is_some_and(|acknowledged| sequence <= acknowledged)
        {
            return None;
        }
        if let Some(received) = self.received
            && sequence <= received
        {
            return None;
        }
        self.received = Some(sequence);
        if self.replay.len() >= self.max_replay {
            self.replay.pop_front();
        }
        self.replay.push_back((sequence, envelope));
        Some(sequence)
    }

    /// Records that the tracker has applied `sequence`, which the next
    /// heartbeat and any resume will then name.
    pub fn applied(&mut self, sequence: u64) {
        self.acknowledged = Some(
            self.acknowledged
                .map_or(sequence, |current| current.max(sequence)),
        );
        while let Some((kept, _)) = self.replay.front() {
            if *kept <= sequence {
                self.replay.pop_front();
            } else {
                break;
            }
        }
    }

    /// The session is ready, from `READY` or `RESUMED`.
    pub fn ready(&mut self, session_id: Option<String>) -> Result<(), Error> {
        if !self.state.is_alive() && self.state != State::Identifying {
            return Err(Error::api("Ready came before Hello"));
        }
        if let Some(session_id) = session_id {
            self.session_id = Some(session_id);
        }
        self.attempts = 0;
        self.state = State::Ready;
        Ok(())
    }

    /// What to send on a connection that has just opened.
    ///
    /// A session that may be resumed resumes; one that may not identifies. The
    /// token is the caller's, since the session never holds a credential.
    pub fn opening_command(&self, token: &str, identify: &Identify) -> Command {
        match (&self.session_id, self.acknowledged) {
            (Some(session_id), _) if self.state != State::Identifying => Command::Resume(Resume {
                token: token.to_owned(),
                session_id: session_id.clone(),
                sequence: self.acknowledged,
            }),
            _ => Command::Identify(Identify {
                token: token.to_owned(),
                ..identify.clone()
            }),
        }
    }

    /// The frames a resume replays, in order, after the acknowledged sequence.
    #[must_use]
    pub fn replay(&self) -> Vec<(u64, Envelope)> {
        self.replay
            .iter()
            .filter(|(sequence, _)| Some(*sequence) > self.acknowledged)
            .cloned()
            .collect()
    }

    /// The line ended, and what happens next follows from why.
    ///
    /// A lost or asked-for reconnect resumes; an invalid session the instance
    /// said may be resumed resumes too; one it said may not, or a refused
    /// token, has to identify or stop. Both of the latter lift the replay and
    /// the sequence, since nothing past this point can be resumed.
    pub fn ended(&mut self, ending: Ending) -> Transition {
        match ending {
            Ending::Lost => {
                self.state = State::Reconnecting;
                self.awaiting_ack = false;
                Transition::Reconnect {
                    attempt: self.attempts,
                    duration: super::backoff(self.attempts, 0.5, &super::Bounds::default()),
                }
            }
            Ending::ReconnectAsked => {
                self.state = State::Reconnecting;
                self.awaiting_ack = false;
                Transition::Reconnect {
                    attempt: self.attempts,
                    duration: super::backoff(self.attempts, 0.5, &super::Bounds::default()),
                }
            }
            Ending::InvalidSession { resumable } => {
                if resumable {
                    self.state = State::Reconnecting;
                    self.awaiting_ack = false;
                    Transition::Resume
                } else {
                    self.forget_session();
                    self.state = State::Identifying;
                    Transition::Identify
                }
            }
            Ending::AuthFailed(reason) => {
                self.forget_session();
                self.state = State::Ended;
                Transition::Stop(reason)
            }
            Ending::Protocol(reason) => {
                self.forget_session();
                self.state = State::Ended;
                Transition::Stop(reason)
            }
            Ending::Closed => {
                self.forget_session();
                self.state = State::Closed;
                Transition::Stop("the connection was closed".to_owned())
            }
        }
    }

    /// Counts a reconnect attempt, so the next backoff is longer.
    pub fn attempted(&mut self) {
        self.attempts = self.attempts.saturating_add(1);
    }

    /// Queues a command, refusing to grow without a bound.
    pub fn queue(&mut self, command: Command) -> Result<(), Error> {
        if self.queued.len() >= self.max_queued {
            return Err(Error::capability(
                "too many commands are waiting for the Gateway",
            ));
        }
        self.queued.push_back(command);
        Ok(())
    }

    /// The next command to send.
    pub fn next_queued(&mut self) -> Option<Command> {
        self.queued.pop_front()
    }

    /// How many commands are waiting.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.queued.len()
    }

    /// Forgets the session, which no resume may name afterwards.
    fn forget_session(&mut self) {
        self.session_id = None;
        self.replay.clear();
        self.received = None;
        // A new session counts from one again, so the old sequence would
        // refuse every event it sends.
        self.acknowledged = None;
    }
}

/// What a caller does after an [`Session::ended`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transition {
    /// Wait, then resume on a fresh socket.
    Reconnect {
        /// Which attempt this is.
        attempt: u32,
        /// How long to wait first.
        duration: Duration,
    },
    /// Resume, and replay what is buffered.
    Resume,
    /// Identify from nothing.
    Identify,
    /// Stop, showing why.
    Stop(String),
}

impl Transition {
    /// Whether another connection will be opened.
    #[must_use]
    pub const fn will_reconnect(&self) -> bool {
        !matches!(self, Self::Stop(_))
    }
}

/// Reads a frame into what it changes in a session, without applying events.
pub fn opcode_of(envelope: &Envelope) -> Option<Opcode> {
    envelope.opcode()
}

#[cfg(test)]
mod tests;
