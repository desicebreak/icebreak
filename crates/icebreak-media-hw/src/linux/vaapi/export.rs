//! A VA surface as the DMA-BUF the window imports. Drivers export NV12 and
//! P010 with each plane in a layer of its own (luma, then chroma), the one
//! way every driver here exports, or in one layer of two planes.

use anyhow::{Context, Result, bail};
use libva::Surface;

use crate::frame::{
    Color, DRM_FORMAT_MOD_INVALID, DRM_FORMAT_NV12, DRM_FORMAT_P010, DmabufBuffer, DmabufPlane,
};

/// DRM's one-channel and two-channel formats: the planes of NV12, and of
/// P010 at 16 bits a sample, when a driver exports them as layers of their
/// own. Intel's driver names the chroma plane GR and NVIDIA's RG; both lay
/// it out as the whole format's, U then V, and the window reads the picture
/// as that format.
const DRM_FORMAT_R8: u32 = u32::from_le_bytes(*b"R8  ");
const DRM_FORMAT_GR88: u32 = u32::from_le_bytes(*b"GR88");
const DRM_FORMAT_RG88: u32 = u32::from_le_bytes(*b"RG88");
const DRM_FORMAT_R16: u32 = u32::from_le_bytes(*b"R16 ");
const DRM_FORMAT_GR1616: u32 = u32::from_le_bytes(*b"GR32");
const DRM_FORMAT_RG1616: u32 = u32::from_le_bytes(*b"RG32");

/// The format two one-plane layers make, luma then chroma.
fn joined(luma: u32, chroma: u32) -> Option<u32> {
    match (luma, chroma) {
        (DRM_FORMAT_R8, DRM_FORMAT_GR88 | DRM_FORMAT_RG88) => Some(DRM_FORMAT_NV12),
        (DRM_FORMAT_R16, DRM_FORMAT_GR1616 | DRM_FORMAT_RG1616) => Some(DRM_FORMAT_P010),
        _ => None,
    }
}

/// Exports `surface`, whose memory the driver must have by now, as the
/// buffer `id` shown at `shown`, in `color`.
pub(super) fn export(
    surface: &Surface<()>,
    shown: (u32, u32),
    id: u64,
    color: Color,
) -> Result<DmabufBuffer> {
    let prime = surface
        .export_prime_separate()
        .context("VA-API didn't export its surface as a DMA-BUF")?;
    // The format, and each plane: its layer's plane index and the layer.
    let exported = match prime.layers.as_slice() {
        [both]
            if [DRM_FORMAT_NV12, DRM_FORMAT_P010].contains(&both.drm_format)
                && both.num_planes == 2 =>
        {
            Some((both.drm_format, [(0, both), (1, both)]))
        }
        [luma, chroma] if luma.num_planes == 1 && chroma.num_planes == 1 => {
            joined(luma.drm_format, chroma.drm_format)
                .map(|fourcc| (fourcc, [(0, luma), (0, chroma)]))
        }
        _ => None,
    };
    let Some((fourcc, planes)) = exported else {
        bail!(
            "VA-API exported its picture as {:?}",
            prime
                .layers
                .iter()
                .map(|layer| (layer.drm_format, layer.num_planes))
                .collect::<Vec<_>>()
        );
    };
    let object = |index: u8| {
        prime
            .objects
            .get(usize::from(index))
            .context("VA-API exported a plane outside its files")
    };
    let planes = planes
        .iter()
        .map(|&(plane, layer)| {
            let object = object(layer.object_index[plane])?;
            if object.drm_format_modifier == DRM_FORMAT_MOD_INVALID {
                bail!("VA-API exported its surface without a modifier");
            }
            Ok(DmabufPlane {
                fd: object.fd.try_clone()?,
                offset: layer.offset[plane],
                stride: layer.pitch[plane],
                // NVIDIA's driver tiles the chroma of a picture up to about
                // 160 rows tall in shorter blocks than its luma; the window
                // imports each plane on its own there.
                modifier: object.drm_format_modifier,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(DmabufBuffer {
        id,
        fourcc,
        width: shown.0,
        height: shown.1,
        color,
        planes,
    })
}
