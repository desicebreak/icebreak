//! VA-API on Linux: what a GPU's driver decodes and encodes, and decoding
//! through cros-codecs into DMA-BUFs the window imports.
//!
//! libva picks the driver from `LIBVA_DRIVER_NAME`, or from the kernel
//! driver when it's unset; the window starts the stream worker with the
//! variable naming [`RenderNode::va_driver`] for the node it decodes on.

use std::rc::Rc;

use anyhow::{Context, Result, bail};
use cros_codecs::libva::{
    self, Display, UsageHint, VA_FOURCC_NV12, VA_RT_FORMAT_YUV420, VAEntrypoint, VAProfile,
};

use super::nodes::RenderNode;
use crate::{Capabilities, VideoCodec};

mod decoder;
mod obus;
mod pool;

pub use decoder::VaapiDecoder;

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
];

/// Opens the VA-API display of `node`, with whatever driver libva picks.
pub fn open(node: &RenderNode) -> Result<Rc<Display>> {
    Display::open_drm_display(&node.path)
        .with_context(|| format!("VA-API didn't open {}", node.label()))
}

/// What `node`'s VA-API driver decodes and encodes in hardware. A codec
/// counts as decoded only if a picture exported from the driver imports
/// back into it, as the decoder's buffers do (some drivers decode only
/// into memory of their own), and, when `importable` lists the window's
/// `(fourcc, modifier)` pairs, only if the window imports that picture.
pub fn probe(node: &RenderNode, importable: &[(u32, u64)]) -> Result<Capabilities> {
    let display = open(node)?;
    let profiles = display
        .query_config_profiles()
        .context("VA-API listed no profiles")?;
    let mut capabilities = Capabilities {
        gpu: node.label(),
        ..Capabilities::default()
    };
    for &(codec, wanted) in PROFILES {
        let Some(support) = capabilities.support_mut(codec) else {
            continue;
        };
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
    if !capabilities
        .declared()
        .iter()
        .any(|(_, support)| support.decode)
    {
        return Ok(capabilities);
    }
    let shown = round_trip(&display).and_then(|format| {
        if importable.is_empty() || importable.contains(&format) {
            Ok(())
        } else {
            bail!(
                "the window can't import its NV12 with modifier {:#x}",
                format.1
            )
        }
    });
    if let Err(error) = shown {
        tracing::warn!(
            gpu = capabilities.gpu,
            error = format!("{error:#}"),
            "VA-API decodes, but not into buffers Icebreak can show"
        );
        for codec in VideoCodec::ALL {
            if let Some(support) = capabilities.support_mut(codec) {
                support.decode = false;
            }
        }
    }
    Ok(capabilities)
}

/// Makes a small NV12 surface, exports it as a DMA-BUF and imports that
/// back, as the decoder's pool does with every buffer. Its fourcc and
/// modifier, which the decoder's buffers share.
fn round_trip(display: &Rc<Display>) -> Result<(u32, u64)> {
    let (frame, buffer) = pool::exported(display, (64, 64), (64, 64), 0)?;
    use cros_codecs::video_frame::VideoFrame;
    if let Err(error) = frame.to_native_handle(display) {
        bail!("{error}");
    }
    Ok((buffer.fourcc, buffer.modifier))
}

/// A VA surface of `width` by `height` NV12 pixels for the decoder to write.
fn nv12_surface(display: &Rc<Display>, width: u32, height: u32) -> Result<libva::Surface<()>> {
    display
        .create_surfaces(
            VA_RT_FORMAT_YUV420,
            Some(VA_FOURCC_NV12),
            width,
            height,
            Some(UsageHint::USAGE_HINT_DECODER),
            vec![()],
        )
        .context("VA-API made no NV12 surface")?
        .pop()
        .context("VA-API made no NV12 surface")
}

#[cfg(test)]
mod tests;
