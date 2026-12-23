//! VA-API on Linux: what a GPU's driver decodes and encodes, decoding
//! through FFmpeg into DMA-BUFs the window imports, and encoding a
//! capture's DMA-BUFs after converting them on the GPU.
//!
//! libva picks the driver from `LIBVA_DRIVER_NAME`, or from the kernel
//! driver when it's unset; the window starts the stream worker with the
//! variable naming [`RenderNode::va_driver`] for the node it decodes on.

use std::rc::Rc;

use anyhow::{Context, Result};
use libva::{
    self, Display, UsageHint, VA_FOURCC_NV12, VA_FOURCC_P010, VA_RT_FORMAT_YUV420,
    VA_RT_FORMAT_YUV420_10, VAConfigAttrib, VAConfigAttribType, VAEntrypoint, VAProfile,
};

use super::nodes::RenderNode;
use crate::{Capabilities, VideoCodec, frame::DmabufBuffer};

mod codec;
mod convert;
mod decoder;
mod encoder;
mod export;
mod file;
mod layers;
mod obus;
mod pool;
mod prime;
#[cfg(any(test, feature = "fixtures"))]
mod read_back;

pub use decoder::{Unshowable, Unsupported, VaapiDecoder};
pub use encoder::VaapiEncoder;
pub use file::{FileOutput, VaapiFileDecoder, Warmed};
pub use layers::VaapiLayers;
/// A GPU's VA-API display, as [`open`] gives it.
pub use libva::Display as VaDisplay;
pub use prime::{CAPTURED_FORMATS, capture_formats};

/// The 8-bit 4:2:0 profiles each codec decodes and encodes in: what
/// Discord's streams use, and what the decoder imports buffers for.
const PROFILES: &[(VideoCodec, &[VAProfile::Type])] = &[
    (
        VideoCodec::H264,
        &[
            VAProfile::VAProfileH264ConstrainedBaseline,
            VAProfile::VAProfileH264Main,
            VAProfile::VAProfileH264High,
        ],
    ),
    (VideoCodec::H265, &[VAProfile::VAProfileHEVCMain]),
    (VideoCodec::Av1, &[VAProfile::VAProfileAV1Profile0]),
    (VideoCodec::Vp9, &[VAProfile::VAProfileVP9Profile0]),
    (VideoCodec::Vp8, &[VAProfile::VAProfileVP8Version0_3]),
];

/// The profiles 10-bit 4:2:0 streams decode in. None for H264: no driver
/// here decodes High 10.
const TEN_BIT_PROFILES: &[(VideoCodec, VAProfile::Type)] = &[
    (VideoCodec::Av1, VAProfile::VAProfileAV1Profile0),
    (VideoCodec::H265, VAProfile::VAProfileHEVCMain10),
    (VideoCodec::Vp9, VAProfile::VAProfileVP9Profile2),
];

/// Whether the driver decodes `profile` into 10-bit 4:2:0 surfaces.
fn decodes_ten_bit(display: &Display, profile: VAProfile::Type) -> bool {
    let mut attributes = [VAConfigAttrib {
        type_: VAConfigAttribType::VAConfigAttribRTFormat,
        value: 0,
    }];
    // An unsupported attribute's value has none of the formats' bits.
    display
        .get_config_attributes(profile, VAEntrypoint::VAEntrypointVLD, &mut attributes)
        .is_ok()
        && attributes[0].value != libva::VA_ATTRIB_NOT_SUPPORTED
        && attributes[0].value & VA_RT_FORMAT_YUV420_10 != 0
}

/// Opens the VA-API display of `node`, with whatever driver libva picks.
pub fn open(node: &RenderNode) -> Result<Rc<Display>> {
    if super::cuda::loads_nvidia(node.va_driver()) {
        super::cuda::start_first();
    }
    Display::open_drm_display(&node.path)
        .with_context(|| format!("VA-API didn't open {}", node.label()))
}

/// What `node`'s VA-API driver decodes and encodes in hardware. When
/// `importable` lists the window's `(fourcc, modifier)` pairs, a driver
/// whose exported NV12 the window can't import decodes nothing.
pub fn probe(node: &RenderNode, importable: &[(u32, u64)]) -> Result<Capabilities> {
    probe_on(&open(node)?, node, importable)
}

/// [`probe`], on a `display` [`open`] gave for `node`.
fn probe_on(
    display: &Rc<Display>,
    node: &RenderNode,
    importable: &[(u32, u64)],
) -> Result<Capabilities> {
    let profiles = display
        .query_config_profiles()
        .context("VA-API listed no profiles")?;
    let mut capabilities = Capabilities {
        gpu: node.label(),
        ..Capabilities::default()
    };
    for &(codec, wanted) in PROFILES {
        let support = capabilities.support_mut(codec);
        for &profile in wanted.iter().filter(|profile| profiles.contains(profile)) {
            let entrypoints = display
                .query_config_entrypoints(profile)
                .unwrap_or_default();
            support.decode |= entrypoints.contains(&VAEntrypoint::VAEntrypointVLD);
            support.encode |= entrypoints.iter().any(|entrypoint| {
                matches!(
                    *entrypoint,
                    VAEntrypoint::VAEntrypointEncSlice | VAEntrypoint::VAEntrypointEncSliceLP
                )
            });
        }
    }
    // The stream worker never publishes VP8 or VP9 through VA-API.
    capabilities.vp8.encode = false;
    capabilities.vp9.encode = false;
    capabilities.ten_bit = TEN_BIT_PROFILES
        .iter()
        .filter(|&&(codec, profile)| {
            capabilities.support(codec).decode
                && profiles.contains(&profile)
                && decodes_ten_bit(display, profile)
        })
        .map(|&(codec, _)| codec)
        .collect();
    // nvidia-vaapi-driver parses each VP9 frame's header again with one
    // GStreamer parser for the whole process, for what NVDEC wants beside
    // VA-API's parameters; its pictures drift from the first inter frame.
    if node.va_driver() == Some("nvidia") {
        capabilities.vp9.decode = false;
        capabilities
            .ten_bit
            .retain(|&codec| codec != VideoCodec::Vp9);
    }
    if !capabilities
        .declared()
        .iter()
        .any(|(_, support)| support.decode)
    {
        return Ok(capabilities);
    }
    // A tall picture and a short one, which NVIDIA tiles differently; the
    // decoder checks each stream's own pictures too.
    let not_shown = |ten_bit| {
        [(256, 256), (256, 64)].into_iter().find_map(|size| {
            match pool::exported_now(display, size, ten_bit) {
                Ok(buffer) => refused(&buffer, importable),
                Err(error) => Some(format!("{error:#}")),
            }
        })
    };
    if !capabilities.ten_bit.is_empty()
        && let Some(refused) = not_shown(true)
    {
        tracing::warn!(
            gpu = capabilities.gpu,
            refused,
            "VA-API decodes 10-bit video, but not into buffers the window can show"
        );
        capabilities.ten_bit.clear();
    }
    if let Some(refused) = not_shown(false) {
        tracing::warn!(
            gpu = capabilities.gpu,
            refused,
            "VA-API decodes, but not into buffers the window can show"
        );
        for codec in VideoCodec::ALL {
            capabilities.support_mut(codec).decode = false;
        }
        capabilities.ten_bit.clear();
    }
    Ok(capabilities)
}

/// Why the window can't import `buffer`, when `importable` lists the
/// `(fourcc, modifier)` pairs it does and one of its planes' isn't there.
fn refused(buffer: &DmabufBuffer, importable: &[(u32, u64)]) -> Option<String> {
    let modifiers = buffer.planes.iter().map(|plane| plane.modifier);
    modifiers
        .clone()
        .any(|modifier| !importable.is_empty() && !importable.contains(&(buffer.fourcc, modifier)))
        .then(|| {
            format!(
                "the window can't import this GPU's {} with modifiers {:#x?}",
                String::from_utf8_lossy(&buffer.fourcc.to_le_bytes()),
                modifiers.collect::<Vec<_>>()
            )
        })
}

/// A VA surface of `width` by `height` pixels for the decoder to write:
/// NV12, or P010 with `ten_bit`.
fn surface(
    display: &Rc<Display>,
    width: u32,
    height: u32,
    ten_bit: bool,
) -> Result<libva::Surface<()>> {
    let (format, fourcc) = if ten_bit {
        (VA_RT_FORMAT_YUV420_10, VA_FOURCC_P010)
    } else {
        (VA_RT_FORMAT_YUV420, VA_FOURCC_NV12)
    };
    display
        .create_surfaces(
            format,
            Some(fourcc),
            width,
            height,
            Some(UsageHint::USAGE_HINT_DECODER),
            vec![()],
        )
        .context("VA-API made no decoder surface")?
        .pop()
        .context("VA-API made no decoder surface")
}

#[cfg(test)]
mod tests;
