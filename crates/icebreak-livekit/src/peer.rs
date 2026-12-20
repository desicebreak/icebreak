//! One str0m peer connection on its own sockets, driven by a task.
//!
//! str0m is sans-I/O: this task owns the sockets ([`Net`]) and the `Rtc`,
//! feeds it datagrams, commands and timeouts one at a time, and drains its
//! output after each, as str0m requires. The room talks to it over channels
//! only.

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use livekit_protocol as proto;
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::channel::{ChannelConfig, Reliability};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use tokio::sync::{mpsc, oneshot, watch};
use tracing::{debug, trace, warn};

use crate::Error;
use crate::net::{Connectivity, Net, NetEvent};
use crate::sdp;
use crate::video::VideoCodec;

/// Which of the two LiveKit connections a peer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Carries what this side publishes; this side offers.
    Publisher,
    /// Carries what this side receives; the server offers.
    Subscriber,
}

impl Role {
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Publisher => 0,
            Self::Subscriber => 1,
        }
    }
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
        /// Opus in stereo on this m-line, in this and every later offer.
        stereo: bool,
        reply: oneshot::Sender<Result<(String, Mid), Error>>,
    },
    /// Offer to stop sending an m-line.
    OfferStop {
        mid: Mid,
        reply: oneshot::Sender<Result<Option<String>, Error>>,
    },
    /// Offer new ICE credentials, keeping the local candidates: the
    /// publisher's half of resuming a session.
    IceRestart {
        reply: oneshot::Sender<Result<String, Error>>,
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
    /// Ask the sender of a received video m-line for a keyframe.
    RequestKeyframe {
        mid: Mid,
    },
    /// Stop the connection.
    Close,
}

/// What a peer tells the room.
#[derive(Debug)]
pub(crate) enum PeerEvent {
    /// A local candidate gathered, to trickle to the server.
    LocalCandidate(Candidate),
    Connected,
    /// ICE lost the server; resuming the session restarts it.
    Disconnected,
    /// The connection broke for good: str0m gave up on it.
    Failed,
    /// The remote side offered an m-line, or reused one for another track.
    /// `track_id` is its msid track id, which LiveKit sets to the track's sid.
    MediaAdded {
        mid: Mid,
        stream_id: String,
        track_id: String,
    },
    /// The remote side stopped sending on an m-line.
    MediaRemoved {
        mid: Mid,
    },
    /// A frame on an m-line was lost: what follows may need a keyframe.
    MediaLost {
        mid: Mid,
    },
    /// One depacketized, still encoded frame, with its first packet's RTP
    /// sequence number and timestamp.
    Media {
        mid: Mid,
        sequence: u16,
        timestamp: u32,
        data: Arc<[u8]>,
        /// A video frame's codec and kind.
        video: Option<VideoMeta>,
    },
}

/// What the room needs to know of a received video frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VideoMeta {
    pub(crate) codec: VideoCodec,
    pub(crate) keyframe: bool,
    /// False after packets went missing before it.
    pub(crate) contiguous: bool,
}

/// A running peer connection.
pub(crate) struct Peer {
    commands: mpsc::Sender<Command>,
    /// Whether ICE is connected right now.
    ice: watch::Receiver<bool>,
}

impl Peer {
    /// Opens the sockets towards `server` and starts the task. Candidates
    /// come as [`PeerEvent::LocalCandidate`] as they are gathered.
    pub(crate) async fn start(
        role: Role,
        server: SocketAddr,
        connectivity: Connectivity,
        ice_servers: &[proto::IceServer],
        events: mpsc::UnboundedSender<(Role, PeerEvent)>,
    ) -> Result<Self, Error> {
        let net = Net::open(server, connectivity, ice_servers).await?;
        let rtc = RtcConfig::new()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_opus(true, false)
            // Audio packets go out as they come, in any order: the track's
            // jitter buffer orders them, and waits less than str0m would.
            .set_reordering_size_audio(0)
            // Video the program decodes: H264, which every LiveKit client
            // decodes and every GPU encodes, H265 and AV1. Not VP8 or VP9.
            .enable_h264(true)
            .enable_h265(true)
            .enable_av1(true)
            .build(Instant::now());
        let (commands, receiver) = mpsc::channel(64);
        let (ice_sender, ice) = watch::channel(false);
        let driver = Driver {
            role,
            rtc,
            events,
            ice: ice_sender,
            pending: None,
            channels_opened: false,
            stereo: HashSet::new(),
            offered: HashMap::new(),
            ufrag: String::new(),
        };
        tokio::spawn(drive(driver, net, receiver));
        Ok(Self { commands, ice })
    }

    /// Follows whether ICE is connected.
    pub(crate) fn ice(&self) -> watch::Receiver<bool> {
        self.ice.clone()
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
    ice: watch::Sender<bool>,
    pending: Option<SdpPendingOffer>,
    channels_opened: bool,
    /// The m-lines whose Opus the offers mark stereo.
    stereo: HashSet<Mid>,
    /// The msid track id last seen on each m-line the remote side offered.
    offered: HashMap<Mid, String>,
    /// The local ICE username fragment, which an ICE restart changes.
    ufrag: String,
}

/// What woke the driver.
enum Woke {
    Net(NetEvent),
    Command(Option<Command>),
    Timeout,
}

async fn drive(mut driver: Driver, mut net: Net, mut commands: mpsc::Receiver<Command>) {
    let role = driver.role;
    // The ICE agent keeps no clock until its first timeout: without this,
    // an answering peer never starts its checks.
    if let Err(error) = driver.rtc.handle_input(Input::Timeout(Instant::now())) {
        warn!(?role, %error, "couldn't start the peer connection");
        return;
    }
    net.start(Instant::now());
    while let Some(deadline) = driver.drain(&mut net) {
        let deadline = net.timeout().map_or(deadline, |turn| turn.min(deadline));
        let woke = tokio::select! {
            event = net.next() => Woke::Net(event),
            command = commands.recv() => Woke::Command(command),
            () = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)) => Woke::Timeout,
        };
        match woke {
            Woke::Net(NetEvent::Receive {
                proto,
                source,
                destination,
                data,
            }) => driver.receive(proto, &data, source, destination),
            Woke::Net(NetEvent::Candidate(candidate)) => driver.gathered(candidate),
            Woke::Command(Some(Command::Close) | None) => break,
            Woke::Command(Some(command)) => driver.command(command),
            Woke::Timeout => {
                let now = Instant::now();
                net.handle_timeout(now);
                if let Err(error) = driver.rtc.handle_input(Input::Timeout(now)) {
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
    fn drain(&mut self, net: &mut Net) -> Option<Instant> {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return Some(deadline),
                Ok(Output::Transmit(transmit)) => net.send(transmit),
                Ok(Output::Event(event)) => self.event(event),
                // A frame that doesn't depacketize is dropped, and str0m
                // goes on: a sender's fault, or a frame encryption that
                // put a start code in its trailer, mustn't end the call.
                Err(str0m::RtcError::Packet(mid, _, error)) => {
                    debug!(role = ?self.role, %mid, %error, "dropped a frame");
                    let _ = self.events.send((self.role, PeerEvent::MediaLost { mid }));
                }
                Err(error) => {
                    warn!(role = ?self.role, %error, "peer connection failed");
                    self.ice.send_replace(false);
                    let _ = self.events.send((self.role, PeerEvent::Failed));
                    return None;
                }
            }
        }
    }

    /// Notes whether a negotiation restarted ICE, either side's restart:
    /// the local credentials changed. ICE then counts as down until it
    /// connects again, before anyone waiting on the negotiation hears.
    fn note_ice_restart(&mut self) {
        let ufrag = self.rtc.direct_api().local_ice_credentials().ufrag;
        if ufrag == self.ufrag {
            return;
        }
        if !self.ufrag.is_empty() {
            self.ice.send_replace(false);
        }
        self.ufrag = ufrag;
    }

    /// Adds a gathered candidate and has the room trickle it.
    fn gathered(&mut self, candidate: Candidate) {
        debug!(role = ?self.role, candidate = candidate.to_sdp_string(), "local candidate");
        if let Some(added) = self.rtc.add_local_candidate(candidate) {
            let _ = self
                .events
                .send((self.role, PeerEvent::LocalCandidate(added.clone())));
        }
    }

    fn receive(
        &mut self,
        proto: Protocol,
        datagram: &[u8],
        source: SocketAddr,
        destination: SocketAddr,
    ) {
        let Ok(contents) = datagram.try_into() else {
            trace!(role = ?self.role, "ignored a datagram str0m doesn't demultiplex");
            return;
        };
        let input = Input::Receive(
            Instant::now(),
            Receive {
                proto,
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
            Event::IceConnectionStateChange(state) => {
                debug!(?role, ?state, "ICE state");
                let connected = matches!(
                    state,
                    IceConnectionState::Connected | IceConnectionState::Completed
                );
                self.ice.send_replace(connected);
                if state != IceConnectionState::Disconnected {
                    return;
                }
                PeerEvent::Disconnected
            }
            // Offers are scanned whole in `accept_offer` instead: LiveKit
            // reuses m-lines, which str0m reports as no new media.
            Event::MediaData(data) => {
                use str0m::format::CodecExtra;
                let keyframe = match data.codec_extra {
                    CodecExtra::H264(extra) => extra.is_keyframe,
                    CodecExtra::H265(extra) => extra.is_keyframe,
                    CodecExtra::Av1(extra) => extra.is_keyframe,
                    _ => false,
                };
                let video =
                    VideoCodec::from_str0m(data.params.spec().codec).map(|codec| VideoMeta {
                        codec,
                        keyframe,
                        contiguous: data.contiguous,
                    });
                PeerEvent::Media {
                    mid: data.mid,
                    sequence: data.seq_range.start().as_u16(),
                    // RTP timestamps wrap at 32 bits.
                    timestamp: data.time.numer() as u32,
                    data: data.data,
                    video,
                }
            }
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
                let answer = self.accept_offer(&sdp);
                self.note_ice_restart();
                let _ = reply.send(answer);
            }
            Command::OfferAudio {
                track_id,
                stereo,
                reply,
            } => {
                let _ = reply.send(self.offer_audio(track_id, stereo));
            }
            Command::OfferStop { mid, reply } => {
                let mut api = self.rtc.sdp_api();
                api.set_direction(mid, Direction::Inactive);
                let offer = api.apply().map(|(offer, pending)| {
                    self.pending = Some(pending);
                    sdp::mark_stereo(&offer.to_sdp_string(), &self.stereo)
                });
                let _ = reply.send(Ok(offer));
            }
            Command::IceRestart { reply } => {
                let mut api = self.rtc.sdp_api();
                api.ice_restart(true);
                let offer = api.apply().map(|(offer, pending)| {
                    self.pending = Some(pending);
                    sdp::mark_stereo(&offer.to_sdp_string(), &self.stereo)
                });
                let _ = reply
                    .send(offer.ok_or_else(|| Error::Protocol("nothing to restart".to_owned())));
            }
            Command::AcceptAnswer { sdp, reply } => {
                let accepted = self.accept_answer(&sdp);
                self.note_ice_restart();
                let _ = reply.send(accepted);
            }
            Command::RemoteCandidate(candidate) => self.rtc.add_remote_candidate(candidate),
            Command::Close => {}
            Command::WriteAudio {
                mid,
                rtp_time,
                level,
                data,
            } => self.write_audio(mid, rtp_time, level, data),
            Command::RequestKeyframe { mid } => self.request_keyframe(mid),
        }
    }

    /// PLI where the m-line takes it, else FIR.
    fn request_keyframe(&mut self, mid: Mid) {
        use str0m::media::KeyframeRequestKind;
        let Some(mut writer) = self.rtc.writer(mid) else {
            return;
        };
        let kind = if writer.is_request_keyframe_possible(KeyframeRequestKind::Pli) {
            KeyframeRequestKind::Pli
        } else {
            KeyframeRequestKind::Fir
        };
        if let Err(error) = writer.request_keyframe(None, kind) {
            debug!(%mid, %error, "couldn't ask for a keyframe");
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
    fn report_offered(&mut self, offer: &str) {
        for (mid, msid) in sdp::offered_tracks(offer) {
            let Some(media) = self.rtc.media(mid) else {
                continue;
            };
            let (stream_id, track_id) = msid.unwrap_or_default();
            let receiving = media.direction().is_receiving() && !media.disabled();
            let event = if !receiving || track_id.is_empty() {
                if self.offered.remove(&mid).is_none() {
                    continue;
                }
                PeerEvent::MediaRemoved { mid }
            } else if self.offered.get(&mid).map(String::as_str) == Some(track_id) {
                continue;
            } else {
                self.offered.insert(mid, track_id.to_owned());
                PeerEvent::MediaAdded {
                    mid,
                    stream_id: stream_id.to_owned(),
                    track_id: track_id.to_owned(),
                }
            };
            let _ = self.events.send((self.role, event));
        }
    }

    fn offer_audio(&mut self, track_id: String, stereo: bool) -> Result<(String, Mid), Error> {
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
        if stereo {
            self.stereo.insert(mid);
        }
        Ok((sdp::mark_stereo(&offer.to_sdp_string(), &self.stereo), mid))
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
