//! A VA-API decoder for one codec, on cros-codecs' stateless decoders.

use std::{
    panic::{self, AssertUnwindSafe},
    rc::Rc,
};

use anyhow::{Context, Result, bail};
use cros_codecs::{
    BlockingMode,
    decoder::{
        DecodedHandle, DecoderEvent,
        stateless::{
            DecodeError, DynStatelessVideoDecoder, StatelessDecoder, StatelessVideoDecoder,
            av1::Av1, h264::H264, h265::H265, vp9::Vp9,
        },
    },
    libva::Display,
};

use super::{
    obus,
    pool::{Pool, PoolFrame},
};
use crate::{
    Decoded, GpuFrame, HwDecoder, VideoCodec,
    frame::{DmabufFrame, Hold, Orientation},
    linux::{channel::MOST_HELD, nodes::RenderNode},
};

/// Decodes one codec on one GPU's VA-API driver, into the pool's
/// DMA-BUFs. Lives on the thread that made it: libva's display is not
/// shared between threads.
pub struct VaapiDecoder {
    codec: VideoCodec,
    engine: String,
    decoder: DynStatelessVideoDecoder<PoolFrame>,
    pool: Pool,
    /// The access units decoded, as their timestamps.
    units: u64,
    /// Buffers let go since the last [`Self::take_forgotten`].
    forgotten: Vec<u64>,
    /// An AV1 frame given its OBUs' sizes, kept to be written again.
    sized: Vec<u8>,
}

impl VaapiDecoder {
    pub fn new(node: &RenderNode, codec: VideoCodec) -> Result<Self> {
        let display = super::open(node)?;
        Self::on(display, node, codec)
    }

    fn on(display: Rc<Display>, node: &RenderNode, codec: VideoCodec) -> Result<Self> {
        let blocking = BlockingMode::Blocking;
        let shared = display.clone();
        let decoder = match codec {
            VideoCodec::H264 => StatelessDecoder::<H264, _>::new_vaapi(shared, blocking)
                .map(|d| d.into_trait_object()),
            VideoCodec::H265 => StatelessDecoder::<H265, _>::new_vaapi(shared, blocking)
                .map(|d| d.into_trait_object()),
            VideoCodec::Av1 => StatelessDecoder::<Av1, _>::new_vaapi(shared, blocking)
                .map(|d| d.into_trait_object()),
            VideoCodec::Vp9 => StatelessDecoder::<Vp9, _>::new_vaapi(shared, blocking)
                .map(|d| d.into_trait_object()),
            VideoCodec::Vp8 => bail!("VP8 isn't decoded in hardware"),
        }
        .with_context(|| format!("could not start VA-API's {codec:?} decoder"))?;
        Ok(Self {
            codec,
            engine: format!("VA-API ({})", node.label()),
            decoder,
            pool: Pool::new(display),
            units: 0,
            forgotten: vec![],
            sized: vec![],
        })
    }

    /// The buffers the decoder let go since the last call, for the window
    /// to forget.
    pub fn take_forgotten(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.forgotten)
    }

    /// The ids of the buffers it decodes into now, for the window to
    /// forget once it lets the decoder go.
    pub fn buffers(&self) -> Vec<u64> {
        self.pool.ids().collect()
    }

    /// Handles what the decoder says: a picture ready, kept if it's the
    /// newest, or a new stream format, which the pool is made again for.
    /// Whether there was anything.
    fn events(
        &mut self,
        newest: &mut Option<Box<dyn DecodedHandle<Frame = PoolFrame>>>,
    ) -> Result<bool> {
        let mut any = false;
        while let Some(event) = self.decoder.next_event() {
            any = true;
            match event {
                DecoderEvent::FrameReady(handle) => {
                    handle.sync().context("VA-API didn't finish a picture")?;
                    // The one before goes back to the pool unshown.
                    *newest = Some(handle);
                }
                DecoderEvent::FormatChanged => {
                    let info = self
                        .decoder
                        .stream_info()
                        .cloned()
                        .context("a new format without its stream's information")?;
                    tracing::info!(
                        codec = ?self.codec,
                        width = info.display_resolution.width,
                        height = info.display_resolution.height,
                        buffers = info.min_num_frames + MOST_HELD + 1,
                        "VA-API decodes a new stream format"
                    );
                    let gone = self.pool.resize(&info, MOST_HELD + 1)?;
                    self.forgotten.extend(gone);
                }
            }
        }
        Ok(any)
    }
}

impl HwDecoder for VaapiDecoder {
    fn codec(&self) -> VideoCodec {
        self.codec
    }

    fn engine(&self) -> &str {
        &self.engine
    }

    fn decode(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        if self.codec == VideoCodec::Av1 && !obus::all_sized(unit) {
            let mut sized = std::mem::take(&mut self.sized);
            obus::with_sizes(unit, &mut sized)?;
            let decoded = self.decode_whole(&sized, orientation);
            self.sized = sized;
            return decoded;
        }
        self.decode_whole(unit, orientation)
    }
}

impl VaapiDecoder {
    /// Decodes a frame in the form cros-codecs' parser takes.
    fn decode_whole(&mut self, unit: &[u8], orientation: Orientation) -> Result<Option<Decoded>> {
        self.units += 1;
        let mut newest = None;
        let mut at = 0;
        // Each call takes one NAL unit or OBU; the decoder asks for its
        // events to be handled before it takes the next when it needs to.
        let mut idle = 0;
        while at < unit.len() {
            let pool = &self.pool;
            let decoder = &mut self.decoder;
            let timestamp = self.units;
            // cros-codecs' parsers assert on some damaged streams; a frame
            // that panics one is an error, after which the caller starts a
            // new decoder.
            let decoded = panic::catch_unwind(AssertUnwindSafe(|| {
                decoder.decode(timestamp, &unit[at..], &mut || pool.alloc())
            }))
            .map_err(|_| {
                anyhow::anyhow!("VA-API's {:?} parser failed on a damaged frame", self.codec)
            })?;
            match decoded {
                Ok(0) => break,
                Ok(used) => {
                    at += used;
                    idle = 0;
                }
                Err(DecodeError::CheckEvents | DecodeError::NotEnoughOutputBuffers(_)) => {
                    if !self.events(&mut newest)? {
                        idle += 1;
                        if idle > 1 {
                            bail!("every decoding buffer is in use");
                        }
                    }
                }
                Err(error) => {
                    return Err(anyhow::Error::from(error)
                        .context(format!("VA-API couldn't decode a {:?} frame", self.codec)));
                }
            }
        }
        self.events(&mut newest)?;
        let Some(handle) = newest else {
            return Ok(None);
        };
        let resolution = handle.display_resolution();
        let frame = handle.video_frame();
        // The picture's buffer stays out of the pool while this lives.
        drop(handle);
        let buffer = frame.0.buffer.clone();
        Ok(Some(Decoded {
            frame: GpuFrame::Dmabuf(DmabufFrame {
                buffer,
                orientation,
                hold: Hold::new(move || drop(frame)),
            }),
            width: resolution.width,
            height: resolution.height,
        }))
    }
}
