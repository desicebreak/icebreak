//! One str0m peer connection on its own UDP socket, driven by a task.
//!
//! str0m is sans-I/O: this task owns the socket and the `Rtc`, feeds it
//! datagrams, commands and timeouts one at a time, and drains its output
//! after each, as str0m requires. The room talks to it over channels only.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::channel::{ChannelConfig, Reliability};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tracing::{debug, trace, warn};

use crate::Error;
use crate::signal::local_address_towards;

/// Which of the two LiveKit connections a peer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Carries what this side publishes; this side offers.
    Publisher,
    /// Carries what this side receives; the server offers.
    Subscriber,
}

/// What the room asks of a peer.
pub(crate) enum Command {
    /// Answer the server's offer.
    AcceptOffer {
        sdp: String,
        reply: oneshot::Sender<Result<String, Error>>,
    },
    /// Offer a new sending audio m-line, whose msid track id is LiveKit's
    /// `cid` for the track. The first offer also opens LiveKit's data channels.
    OfferAudio {
        track_id: String,
        reply: oneshot::Sender<Result<(String, Mid), Error>>,
    },
    /// Offer to stop sending an m-line.
    OfferStop {
        mid: Mid,
        reply: oneshot::Sender<Result<Option<String>, Error>>,
    },
    /// Apply the server's answer to the last offer.
    AcceptAnswer {
        sdp: String,
        reply: oneshot::Sender<Result<(), Error>>,
    },
    RemoteCandidate(Candidate),
    /// Send one encoded audio frame. `rtp_time` counts 48 kHz samples.
    WriteAudio {
        mid: Mid,
        rtp_time: u64,
        level: i8,
        data: Arc<[u8]>,
    },
    /// Stop the connection.
    Close,
}

/// What a peer tells the room.
#[derive(Debug)]
pub(crate) enum PeerEvent {
    Connected,
    Disconnected,
    /// The remote side offered an m-line, or reused one for another track.
    /// `track_id` is its msid track id, which LiveKit sets to the track's sid.
    MediaAdded {
        mid: Mid,
        kind: MediaKind,
        stream_id: String,
        track_id: String,
    },
    /// The remote side stopped sending on an m-line.
    MediaRemoved {
        mid: Mid,
    },
    /// One depacketized, still encoded frame.
    Media {
        mid: Mid,
        data: Arc<[u8]>,
    },
}

/// A running peer connection.
pub(crate) struct Peer {
    commands: mpsc::Sender<Command>,
    local_candidate: Candidate,
}

impl Peer {
    /// Opens the socket on the interface towards `server` and starts the task.
    pub(crate) async fn start(
        role: Role,
        server: SocketAddr,
        events: mpsc::UnboundedSender<(Role, PeerEvent)>,
    ) -> Result<Self, Error> {
        let socket = UdpSocket::bind(SocketAddr::new(local_address_towards(server)?, 0)).await?;
        let local = socket.local_addr()?;
        let local_candidate = Candidate::host(local, "udp")
            .map_err(|error| Error::Protocol(format!("host candidate: {error}")))?;
        let mut rtc = RtcConfig::new()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_opus(true, false)
            // Hardware-only video: H264 is the codec every LiveKit client
            // decodes and every GPU encodes. Declared, not used yet.
            .enable_h264(true)
            .build(Instant::now());
        rtc.add_local_candidate(local_candidate.clone());
        let (commands, receiver) = mpsc::channel(64);
        tokio::spawn(drive(role, rtc, socket, local, receiver, events));
        Ok(Self {
            commands,
            local_candidate,
        })
    }

    pub(crate) fn local_candidate(&self) -> &Candidate {
        &self.local_candidate
    }

    /// A sender for commands that need no answer, such as frames.
    pub(crate) fn commands(&self) -> mpsc::Sender<Command> {
        self.commands.clone()
    }

    pub(crate) async fn send(&self, command: Command) -> Result<(), Error> {
        self.commands.send(command).await.map_err(|_| Error::Closed)
    }

    /// Sends a command carrying `reply` and waits for its answer.
    pub(crate) async fn ask<T>(
        &self,
        command: impl FnOnce(oneshot::Sender<Result<T, Error>>) -> Command,
    ) -> Result<T, Error> {
        let (reply, answer) = oneshot::channel();
        self.send(command(reply)).await?;
        answer.await.map_err(|_| Error::Closed)?
    }
}

struct Driver {
    role: Role,
    rtc: Rtc,
    events: mpsc::UnboundedSender<(Role, PeerEvent)>,
    pending: Option<SdpPendingOffer>,
    channels_opened: bool,
    /// The msid track id last seen on each m-line the remote side offered.
    offered: HashMap<Mid, String>,
}

async fn drive(
    role: Role,
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    mut commands: mpsc::Receiver<Command>,
    events: mpsc::UnboundedSender<(Role, PeerEvent)>,
) {
    let mut driver = Driver {
        role,
        rtc,
        events,
        pending: None,
        channels_opened: false,
        offered: HashMap::new(),
    };
    // The ICE agent keeps no clock until its first timeout: without this,
    // an answering peer never starts its checks.
    if let Err(error) = driver.rtc.handle_input(Input::Timeout(Instant::now())) {
        warn!(?role, %error, "couldn't start the peer connection");
        return;
    }
    let mut buffer = vec![0; 2_000];
    loop {
        let Some(deadline) = driver.drain(&socket).await else {
            break;
        };
        tokio::select! {
            received = socket.recv_from(&mut buffer) => match received {
                Ok((length, source)) => driver.receive(&buffer[..length], source, local),
                Err(error) => debug!(?role, %error, "receive failed"),
            },
            command = commands.recv() => match command {
                Some(Command::Close) | None => break,
                Some(command) => driver.command(command),
            },
            () = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => {
                if let Err(error) = driver.rtc.handle_input(Input::Timeout(Instant::now())) {
                    warn!(?role, %error, "timeout handling failed");
                }
            }
        }
    }
    driver.rtc.disconnect();
    debug!(?role, "peer connection closed");
}

impl Driver {
    /// Drains str0m's output until it asks for a timeout. `None` once the
    /// connection is over.
    async fn drain(&mut self, socket: &UdpSocket) -> Option<Instant> {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return Some(deadline),
                Ok(Output::Transmit(transmit)) => {
                    if let Err(error) = socket
                        .send_to(&transmit.contents, transmit.destination)
                        .await
                    {
                        trace!(role = ?self.role, %error, "send failed");
                    }
                }
                Ok(Output::Event(event)) => self.event(event),
                Err(error) => {
                    warn!(role = ?self.role, %error, "peer connection failed");
                    let _ = self.events.send((self.role, PeerEvent::Disconnected));
                    return None;
                }
            }
        }
    }

    fn receive(&mut self, datagram: &[u8], source: SocketAddr, destination: SocketAddr) {
        let Ok(contents) = datagram.try_into() else {
            trace!(role = ?self.role, "ignored a datagram str0m doesn't demultiplex");
            return;
        };
        let input = Input::Receive(
            Instant::now(),
            Receive {
                proto: Protocol::Udp,
                source,
                destination,
                contents,
            },
        );
        if let Err(error) = self.rtc.handle_input(input) {
            debug!(role = ?self.role, %error, "datagram refused");
        }
    }

    fn event(&self, event: Event) {
        let role = self.role;
        let event = match event {
            Event::Connected => PeerEvent::Connected,
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                PeerEvent::Disconnected
            }
            // Offers are scanned whole in `accept_offer` instead: LiveKit
            // reuses m-lines, which str0m reports as no new media.
            Event::MediaData(data) => PeerEvent::Media {
                mid: data.mid,
                data: data.data,
            },
            Event::ChannelOpen(_, label) => {
                debug!(?role, label, "data channel open");
                return;
            }
            Event::ChannelData(data) => {
                // LiveKit's data packets (user data, transcriptions, RPC);
                // nothing in a call reads them yet.
                trace!(?role, bytes = data.data.len(), "data channel message");
                return;
            }
            Event::IceConnectionStateChange(state) => {
                debug!(?role, ?state, "ICE state");
                return;
            }
            other => {
                trace!(?role, ?other, "unhandled peer event");
                return;
            }
        };
        let _ = self.events.send((role, event));
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::AcceptOffer { sdp, reply } => {
                let _ = reply.send(self.accept_offer(&sdp));
            }
            Command::OfferAudio { track_id, reply } => {
                let _ = reply.send(self.offer_audio(track_id));
            }
            Command::OfferStop { mid, reply } => {
                let mut api = self.rtc.sdp_api();
                api.set_direction(mid, Direction::Inactive);
                let offer = api.apply().map(|(offer, pending)| {
                    self.pending = Some(pending);
                    offer.to_sdp_string()
                });
                let _ = reply.send(Ok(offer));
            }
            Command::AcceptAnswer { sdp, reply } => {
                let _ = reply.send(self.accept_answer(&sdp));
            }
            Command::RemoteCandidate(candidate) => self.rtc.add_remote_candidate(candidate),
            Command::Close => {}
            Command::WriteAudio {
                mid,
                rtp_time,
                level,
                data,
            } => self.write_audio(mid, rtp_time, level, data),
        }
    }

    fn accept_offer(&mut self, sdp: &str) -> Result<String, Error> {
        let offer = SdpOffer::from_sdp_string(sdp).map_err(sdp_error)?;
        let answer = self.rtc.sdp_api().accept_offer(offer)?;
        self.report_offered(sdp);
        Ok(answer.to_sdp_string())
    }

    /// Tells the room which track each offered m-line now carries. LiveKit
    /// moves a new track onto an m-line an old one left, so a changed msid
    /// counts as a new track, and an m-line that stopped sending as a
    /// removed one.
    fn report_offered(&mut self, sdp: &str) {
        for mid in sdp.lines().filter_map(|line| line.strip_prefix("a=mid:")) {
            let mid = Mid::from(mid.trim());
            let Some(media) = self.rtc.media(mid) else {
                continue;
            };
            let receiving = media.direction().is_receiving() && !media.disabled();
            let event = if !receiving || media.track_id().is_empty() {
                if self.offered.remove(&mid).is_none() {
                    continue;
                }
                PeerEvent::MediaRemoved { mid }
            } else if self.offered.get(&mid).map(String::as_str) == Some(media.track_id()) {
                continue;
            } else {
                self.offered.insert(mid, media.track_id().to_owned());
                PeerEvent::MediaAdded {
                    mid,
                    kind: media.kind(),
                    stream_id: media.stream_id().to_owned(),
                    track_id: media.track_id().to_owned(),
                }
            };
            let _ = self.events.send((self.role, event));
        }
    }

    fn offer_audio(&mut self, track_id: String) -> Result<(String, Mid), Error> {
        let mut api = self.rtc.sdp_api();
        if !self.channels_opened {
            // LiveKit's clients open these two on the publisher; the server
            // forwards data packets on them.
            api.add_channel("_reliable".to_owned());
            api.add_channel_with_config(ChannelConfig {
                label: "_lossy".to_owned(),
                ordered: false,
                reliability: Reliability::MaxRetransmits { retransmits: 0 },
                ..ChannelConfig::default()
            });
            self.channels_opened = true;
        }
        let mid = api.add_media(
            MediaKind::Audio,
            Direction::SendOnly,
            None,
            Some(track_id),
            None,
        );
        let (offer, pending) = api
            .apply()
            .ok_or_else(|| Error::Protocol("nothing to offer".to_owned()))?;
        self.pending = Some(pending);
        Ok((offer.to_sdp_string(), mid))
    }

    fn accept_answer(&mut self, sdp: &str) -> Result<(), Error> {
        let pending = self
            .pending
            .take()
            .ok_or_else(|| Error::Protocol("an answer without an offer".to_owned()))?;
        let answer = SdpAnswer::from_sdp_string(sdp).map_err(sdp_error)?;
        self.rtc.sdp_api().accept_answer(pending, answer)?;
        Ok(())
    }

    fn write_audio(&mut self, mid: Mid, rtp_time: u64, level: i8, data: Arc<[u8]>) {
        let Some(writer) = self.rtc.writer(mid) else {
            trace!(%mid, "no writer yet; frame dropped");
            return;
        };
        let Some(pt) = writer
            .payload_params()
            .find(|params| params.spec().codec == Codec::Opus)
            .map(|params| params.pt())
        else {
            trace!(%mid, "Opus not negotiated; frame dropped");
            return;
        };
        let time = MediaTime::new(rtp_time, Frequency::FORTY_EIGHT_KHZ);
        if let Err(error) =
            writer
                .audio_level(level, level > -50)
                .write(pt, Instant::now(), time, data)
        {
            debug!(%mid, %error, "audio frame refused");
        }
    }
}

fn sdp_error(error: impl std::fmt::Display) -> Error {
    Error::Protocol(format!("SDP: {error}"))
}
