//! Which GPU and API encode a shared screen. A share tries Vulkan Video on
//! the GPU the window draws on, then VA-API on it, then either on another
//! GPU, which imports the capture's DMA-BUFs in a format both GPUs take.
//! There is no encoder on the CPU: with none of these, nothing encodes.

use std::sync::Arc;

use anyhow::{Result, bail};

use crate::{
    Direction, GpuFrame, HwEncoder, VideoCodec,
    frame::{DRM_FORMAT_MOD_LINEAR, DmabufBuffer, Shared},
    linux::{
        nodes::{RenderNode, render_nodes},
        vaapi::{self, VaapiEncoder},
        vulkan::{self, VulkanEncoder},
    },
};

/// The API an engine encodes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Vulkan,
    Vaapi,
}

/// One way to encode a share: an API on a GPU, the codecs it encodes, best
/// first, and the capture formats it takes, `(fourcc, modifiers)`.
#[derive(Clone, Debug)]
pub struct Engine {
    pub api: Api,
    pub node: RenderNode,
    pub codecs: Vec<VideoCodec>,
    pub formats: Vec<(u32, Vec<u64>)>,
}

impl Engine {
    /// Such as `Vulkan Video on renderD129 (nvidia)`, as the log says it.
    pub fn label(&self) -> String {
        let api = match self.api {
            Api::Vulkan => "Vulkan Video",
            Api::Vaapi => "VA-API",
        };
        format!("{api} on {}", self.node.label())
    }

    /// Whether it imports a buffer of `fourcc` at `modifier`.
    pub fn imports(&self, fourcc: u32, modifier: u64) -> bool {
        self.formats
            .iter()
            .any(|(found, modifiers)| *found == fourcc && modifiers.contains(&modifier))
    }

    /// An encoder of `codec`, `size` pictures at `fps` and `kbps`.
    pub fn open(
        &self,
        codec: VideoCodec,
        size: (u32, u32),
        fps: u32,
        kbps: u32,
    ) -> Result<ShareEncoder> {
        if !self.codecs.contains(&codec) {
            bail!("{} doesn't encode {codec:?}", self.label());
        }
        Ok(match self.api {
            Api::Vulkan => ShareEncoder::Vulkan(Box::new(VulkanEncoder::new(
                &self.node, codec, size, fps, kbps,
            )?)),
            Api::Vaapi => {
                ShareEncoder::Vaapi(VaapiEncoder::new(&self.node, codec, size, fps, kbps)?)
            }
        })
    }
}

/// The engines that encode a share, in the order to try them: Vulkan
/// Video, then VA-API, on `window`'s GPU, then on each other GPU. On
/// another GPU an engine keeps only the formats `window_formats` lists
/// too, which the window's GPU, where the compositor draws, makes and the
/// window imports; none when it didn't say. An integrated GPU, which can't
/// read a discrete one's memory, doesn't encode for a discrete window GPU,
/// nor where Vulkan can't say which it is. Each that's left out is logged.
pub fn engines(window: Option<&RenderNode>, window_formats: &[(u32, u64)]) -> Vec<Engine> {
    let mut nodes = render_nodes();
    if let Some(window) = window {
        nodes.retain(|node| node.path != window.path);
        nodes.insert(0, window.clone());
    }
    let window_integrated =
        window.is_some_and(|window| vulkan::integrated(window).unwrap_or(false));
    let mut found = Vec::new();
    for (index, node) in nodes.into_iter().enumerate() {
        let other = index > 0 && window.is_some();
        if other
            && !window_integrated
            && !vulkan::integrated(&node).is_ok_and(|integrated| !integrated)
        {
            tracing::info!(
                gpu = node.label(),
                "can't read the memory of the window's GPU"
            );
            continue;
        }
        for api in [Api::Vulkan, Api::Vaapi] {
            let engine = match probe(api, &node) {
                Ok(engine) => engine,
                Err(error) => {
                    let api = format!("{api:?}");
                    tracing::info!(
                        gpu = node.label(),
                        api,
                        error = format!("{error:#}"),
                        "doesn't encode a share"
                    );
                    continue;
                }
            };
            let engine = if other {
                shared_with(engine, window_formats)
            } else {
                engine
            };
            if engine.formats.is_empty() {
                tracing::info!(
                    engine = engine.label(),
                    "imports no buffer the window's GPU makes"
                );
                continue;
            }
            found.push(engine);
        }
    }
    found
}

/// What `api` on `node` encodes, from a capture's buffers.
fn probe(api: Api, node: &RenderNode) -> Result<Engine> {
    let (codecs, formats) = match api {
        Api::Vulkan => {
            let found = vulkan::probe(node)?;
            (found.codecs, found.formats)
        }
        Api::Vaapi => {
            let found = vaapi::probe(node, &[])?;
            let codecs: Vec<_> = [VideoCodec::H264]
                .into_iter()
                .filter(|&codec| found.has(codec, Direction::Encode))
                .collect();
            (codecs, vaapi::capture_formats(&*vaapi::open(node)?))
        }
    };
    if codecs.is_empty() {
        bail!("no codec a share sends");
    }
    Ok(Engine {
        api,
        node: node.clone(),
        codecs,
        formats,
    })
}

/// `engine` with only the formats the window's GPU lists too: rows only
/// when the window didn't say, which every GPU makes.
fn shared_with(mut engine: Engine, window_formats: &[(u32, u64)]) -> Engine {
    for (fourcc, modifiers) in &mut engine.formats {
        modifiers.retain(|&modifier| {
            if window_formats.is_empty() {
                modifier == DRM_FORMAT_MOD_LINEAR
            } else {
                window_formats.contains(&(*fourcc, modifier))
            }
        });
    }
    engine
        .formats
        .retain(|(_, modifiers)| !modifiers.is_empty());
    engine
}

/// An encoder of `codec` from the first of `engines` that imports buffers
/// of `format`, `(fourcc, modifier)`, or any engine for a picture in shared
/// memory, and opens; each that fails is logged. None when none opens.
pub fn open(
    engines: &[Engine],
    format: Option<(u32, u64)>,
    codec: VideoCodec,
    size: (u32, u32),
    fps: u32,
    kbps: u32,
) -> Option<ShareEncoder> {
    let fits = |engine: &&Engine| {
        engine.codecs.contains(&codec)
            && format.is_none_or(|(fourcc, modifier)| engine.imports(fourcc, modifier))
    };
    for engine in engines.iter().filter(fits) {
        match engine.open(codec, size, fps, kbps) {
            Ok(encoder) => {
                let (width, height) = size;
                tracing::info!(
                    engine = engine.label(),
                    ?codec,
                    width,
                    height,
                    "encoding the share"
                );
                return Some(encoder);
            }
            Err(error) => {
                tracing::warn!(
                    engine = engine.label(),
                    error = format!("{error:#}"),
                    "no encoder opened"
                );
            }
        }
    }
    None
}

/// The formats a capture offers the compositor for `engines`: the first's,
/// which every buffer is made in.
pub fn offer(engines: &[Engine]) -> Vec<(u32, Vec<u64>)> {
    engines
        .first()
        .map(|engine| engine.formats.clone())
        .unwrap_or_default()
}

/// A share's encoder, whichever engine made it.
pub enum ShareEncoder {
    // Boxed: it holds its Vulkan session's state, near a kilobyte.
    Vulkan(Box<VulkanEncoder>),
    Vaapi(VaapiEncoder),
}

impl ShareEncoder {
    fn encoder(&mut self) -> &mut dyn HwEncoder {
        match self {
            Self::Vulkan(encoder) => &mut **encoder,
            Self::Vaapi(encoder) => encoder,
        }
    }

    /// A `size` copy of a captured buffer as RGBA, scaled on the GPU, for
    /// Discord's preview.
    pub fn snapshot(&mut self, buffer: &Arc<DmabufBuffer>, size: (u32, u32)) -> Result<Vec<u8>> {
        match self {
            Self::Vulkan(encoder) => encoder.snapshot(buffer, size),
            Self::Vaapi(encoder) => encoder.snapshot(buffer, size),
        }
    }

    /// Encodes a picture in shared memory, copied to the GPU once.
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        match self {
            Self::Vulkan(encoder) => encoder.encode_shared(picture, keyframe, out),
            Self::Vaapi(encoder) => encoder.encode_shared(picture, keyframe, out),
        }
    }

    /// Lets go of what it keeps of the captured buffer `id`, which the
    /// capture has dropped.
    pub fn forget(&mut self, id: u64) {
        if let Self::Vulkan(encoder) = self {
            encoder.forget(id);
        }
    }
}

impl HwEncoder for ShareEncoder {
    fn codec(&self) -> VideoCodec {
        match self {
            Self::Vulkan(encoder) => encoder.codec(),
            Self::Vaapi(encoder) => encoder.codec(),
        }
    }

    fn engine(&self) -> &str {
        match self {
            Self::Vulkan(encoder) => encoder.engine(),
            Self::Vaapi(encoder) => encoder.engine(),
        }
    }

    fn encode(&mut self, frame: &GpuFrame, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        self.encoder().encode(frame, keyframe, out)
    }

    fn set_bitrate(&mut self, kbps: u32) {
        self.encoder().set_bitrate(kbps);
    }
}
