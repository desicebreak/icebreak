//! The publisher's sending m-lines: offering them, and writing frames.

use std::sync::Arc;
use std::time::{Duration, Instant};

use str0m::channel::{ChannelConfig, Reliability};
use str0m::format::{Codec, PayloadParams};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid, Rid, Simulcast};
use tracing::{debug, trace};

use super::backlog::{self, Verdict};
use super::{Driver, PeerEvent};
use crate::Error;
use crate::sdp;
use crate::video::VideoCodec;

/// H264's Main profile, which Icebreak's encoders make, in a
/// `profile-level-id`'s first byte.
const H264_MAIN: u32 = 0x4D;

impl Driver {
    /// Offers a new sending audio m-line, whose msid track id is LiveKit's
    /// `cid` for the track.
    pub(super) fn offer_audio(
        &mut self,
        track_id: String,
        stereo: bool,
    ) -> Result<(String, Mid), Error> {
        let (offer, mid) = self.offer_media(MediaKind::Audio, track_id, None)?;
        if stereo {
            self.stereo.insert(mid);
        }
        Ok((sdp::mark_stereo(&offer, &self.stereo), mid))
    }

    /// Offers a new sending video m-line, with a simulcast layer for each
    /// of `rids`, or a single stream without any.
    pub(super) fn offer_video(
        &mut self,
        track_id: String,
        rids: &[Rid],
    ) -> Result<(String, Mid), Error> {
        let simulcast = (!rids.is_empty()).then(|| {
            let mut simulcast = Simulcast::new();
            for rid in rids {
                simulcast.add_send_layer(str0m::media::SimulcastLayer::new(rid));
            }
            simulcast
        });
        let (offer, mid) = self.offer_media(MediaKind::Video, track_id, simulcast)?;
        Ok((sdp::mark_stereo(&offer, &self.stereo), mid))
    }

    /// Offers to stop sending an m-line; `None` if nothing changes.
    pub(super) fn offer_stop(&mut self, mid: Mid) -> Option<String> {
        let mut api = self.rtc.sdp_api();
        api.set_direction(mid, Direction::Inactive);
        api.apply().map(|(offer, pending)| {
            self.pending = Some(pending);
            sdp::mark_stereo(&offer.to_sdp_string(), &self.stereo)
        })
    }

    /// Offers new ICE credentials, keeping the local candidates.
    pub(super) fn offer_ice_restart(&mut self) -> Option<String> {
        let mut api = self.rtc.sdp_api();
        api.ice_restart(true);
        api.apply().map(|(offer, pending)| {
            self.pending = Some(pending);
            sdp::mark_stereo(&offer.to_sdp_string(), &self.stereo)
        })
    }

    /// Adds a sending m-line and makes the offer, its stereo m-lines not
    /// marked yet. The first offer also opens LiveKit's data channels.
    fn offer_media(
        &mut self,
        kind: MediaKind,
        track_id: String,
        simulcast: Option<Simulcast>,
    ) -> Result<(String, Mid), Error> {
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
        let mid = api.add_media(kind, Direction::SendOnly, None, Some(track_id), simulcast);
        let (offer, pending) = api
            .apply()
            .ok_or_else(|| Error::Protocol("nothing to offer".to_owned()))?;
        self.pending = Some(pending);
        Ok((offer.to_sdp_string(), mid))
    }

    pub(super) fn write_audio(&mut self, mid: Mid, rtp_time: u64, level: i8, data: Arc<[u8]>) {
        let Some(writer) = self.rtc.writer(mid) else {
            trace!(%mid, "no writer yet; frame dropped");
            return;
        };
        let Some(pt) = writer
            .payload_params()
            .find(|params| params.spec().codec == Codec::Opus)
            .map(PayloadParams::pt)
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

    /// Empties the resend cache of the layer `rid` of `mid`: a new cache,
    /// as str0m's default, replaces the one that held what it sent.
    pub(super) fn drop_resends(&mut self, mid: Mid, rid: Option<Rid>) {
        if let Some(stream) = self.rtc.direct_api().stream_tx_by_mid(mid, rid) {
            stream.set_rtx_cache(1024, Duration::from_secs(3), Some(0.15));
        }
    }

    /// Whether the frame about to be written to the layer `rid` of `mid` is
    /// dropped, because str0m's pacer holds too much of it: see
    /// [`super::backlog`].
    fn backlogged(&mut self, mid: Mid, rid: Option<Rid>) -> bool {
        let now = Instant::now();
        let queued = backlog::queued(&mut self.rtc, mid, rid, now);
        match self.backlog.next((mid, rid), queued, now) {
            Verdict::Write => false,
            Verdict::Drop => true,
            Verdict::DropAndAskKeyframe => {
                let _ = self
                    .events
                    .send((self.role, PeerEvent::KeyframeRequested { mid, rid }));
                true
            }
        }
    }

    /// Writes one encoded video frame of the layer `rid`, at `rtp_time` on
    /// the 90 kHz clock, which every layer of a picture shares.
    pub(super) fn write_video(
        &mut self,
        (mid, rid): (Mid, Option<Rid>),
        codec: VideoCodec,
        rtp_time: u32,
        data: Arc<[u8]>,
    ) {
        if self.backlogged(mid, rid) {
            return;
        }
        let Some(writer) = self.rtc.writer(mid) else {
            trace!(%mid, "no writer yet; frame dropped");
            return;
        };
        let Some(pt) = video_pt(writer.payload_params(), codec) else {
            trace!(%mid, ?codec, "codec not negotiated; frame dropped");
            return;
        };
        let writer = match rid {
            Some(rid) => writer.rid(rid),
            None => writer,
        };
        let time = MediaTime::new(u64::from(rtp_time), Frequency::NINETY_KHZ);
        if let Err(error) = writer.write(pt, Instant::now(), time, data) {
            debug!(%mid, ?rid, %error, "video frame refused");
        }
    }
}

/// The payload type to send `codec` with: for H264, one that packetizes in
/// FU-A (mode 1), Main profile where it's negotiated.
fn video_pt<'a>(
    params: impl Iterator<Item = &'a PayloadParams>,
    codec: VideoCodec,
) -> Option<str0m::media::Pt> {
    let wanted = match codec {
        VideoCodec::H264 => Codec::H264,
        VideoCodec::H265 => Codec::H265,
        VideoCodec::Av1 => Codec::Av1,
        VideoCodec::Vp8 => Codec::Vp8,
    };
    let mut best: Option<(bool, str0m::media::Pt)> = None;
    for params in params.filter(|params| params.spec().codec == wanted) {
        let format = params.spec().format;
        if wanted == Codec::H264 && format.packetization_mode != Some(1) {
            continue;
        }
        let main = format
            .profile_level_id
            .is_some_and(|id| id >> 16 == H264_MAIN);
        if best.is_none_or(|(was_main, _)| main && !was_main) {
            best = Some((main, params.pt()));
        }
    }
    best.map(|(_, pt)| pt)
}
