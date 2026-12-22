//! A VA surface as the DMA-BUF the window imports. Drivers export NV12 with
//! each plane in a layer of its own (luma, then chroma), the one way every
//! driver here exports, or in one layer of two planes.

use anyhow::{Context, Result, bail};
use libva::Surface;

use crate::frame::{Color, DRM_FORMAT_MOD_INVALID, DRM_FORMAT_NV12, DmabufBuffer, DmabufPlane};

/// DRM's one-channel and two-channel 8-bit formats: NV12's planes when a
/// driver exports them as layers of their own. Intel's driver names the
/// chroma plane GR88 and NVIDIA's RG88; both lay it out as NV12's, U then V,
/// and the window reads the whole picture as NV12.
const DRM_FORMAT_R8: u32 = u32::from_le_bytes(*b"R8  ");
const DRM_FORMAT_GR88: u32 = u32::from_le_bytes(*b"GR88");
const DRM_FORMAT_RG88: u32 = u32::from_le_bytes(*b"RG88");

/// Exports `surface`, whose memory the driver must have by now, as the
/// buffer `id` shown at `shown`.
pub(super) fn export(surface: &Surface<()>, shown: (u32, u32), id: u64) -> Result<DmabufBuffer> {
    let prime = surface
        .export_prime_separate()
        .context("VA-API didn't export its surface as a DMA-BUF")?;
    // Each plane: its layer's plane index and the layer.
    let planes: Vec<_> = match prime.layers.as_slice() {
        [nv12] if nv12.drm_format == DRM_FORMAT_NV12 && nv12.num_planes == 2 => {
            vec![(0, nv12), (1, nv12)]
        }
        [luma, chroma]
            if luma.drm_format == DRM_FORMAT_R8
                && [DRM_FORMAT_GR88, DRM_FORMAT_RG88].contains(&chroma.drm_format)
                && luma.num_planes == 1
                && chroma.num_planes == 1 =>
        {
            vec![(0, luma), (0, chroma)]
        }
        layers => bail!(
            "VA-API exported NV12 as {:?}",
            layers
                .iter()
                .map(|layer| (layer.drm_format, layer.num_planes))
                .collect::<Vec<_>>()
        ),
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
        fourcc: DRM_FORMAT_NV12,
        width: shown.0,
        height: shown.1,
        color: Color::BT601,
        planes,
    })
}
