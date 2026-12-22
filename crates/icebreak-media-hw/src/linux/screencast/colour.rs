//! The colours of what's captured: what a 10-bit format asks the producer
//! to say of them, and what a capture's format is taken for.

use anyhow::{Result, anyhow};
use pipewire::spa::{
    param::format::FormatProperties,
    pod::{ChoiceValue, Property, PropertyFlags, Value},
    sys,
    utils::{Choice, ChoiceEnum, ChoiceFlags, Id},
};

use super::{
    output::{Output, Source, shared_hdr},
    pod::Format,
};
use crate::{
    color::{Color, Gamut, Matrix, Transfer},
    frame::{
        DRM_FORMAT_ABGR2101010, DRM_FORMAT_ARGB2101010, DRM_FORMAT_XBGR2101010,
        DRM_FORMAT_XRGB2101010,
    },
};

/// What a producer said of a format's colours, in SPA's numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Said {
    pub transfer: Option<u32>,
    pub primaries: Option<u32>,
}

/// Whether `fourcc` is RGB of 10 bits a channel, which an HDR screen is
/// drawn in.
pub(super) fn ten_bit(fourcc: u32) -> bool {
    [
        DRM_FORMAT_XRGB2101010,
        DRM_FORMAT_ARGB2101010,
        DRM_FORMAT_XBGR2101010,
        DRM_FORMAT_ABGR2101010,
    ]
    .contains(&fourcc)
}

/// The properties that ask a producer for its transfer and primaries. Both
/// are mandatory: an EnumFormat with them matches only a producer that says
/// them, so no value of ours ever reads as its own.
pub(super) fn asked() -> [Property; 2] {
    let property = |key: FormatProperties, values: &[u32]| Property {
        key: key.as_raw(),
        flags: PropertyFlags::MANDATORY,
        value: Value::Choice(ChoiceValue::Id(Choice(
            ChoiceFlags::empty(),
            ChoiceEnum::Enum {
                default: Id(values[0]),
                alternatives: values.iter().copied().map(Id).collect(),
            },
        ))),
    };
    [
        property(
            FormatProperties::VideoTransferFunction,
            &[
                sys::SPA_VIDEO_TRANSFER_SMPTE2084,
                sys::SPA_VIDEO_TRANSFER_SRGB,
                sys::SPA_VIDEO_TRANSFER_BT709,
                sys::SPA_VIDEO_TRANSFER_GAMMA22,
            ],
        ),
        property(
            FormatProperties::VideoColorPrimaries,
            &[
                sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020,
                sys::SPA_VIDEO_COLOR_PRIMARIES_BT709,
            ],
        ),
    ]
}

/// The colours of a capture in `format`, of what `source` picked, the one
/// place they are decided: what the producer says, and where it says
/// nothing, one guess. A screen's 10-bit DMA-BUF whose output is in HDR is
/// taken for PQ, as compositors draw it without saying so. Anything else,
/// and any output not known to be in HDR, is SDR; `outputs` is asked only
/// for that guess.
pub(super) fn describe(
    format: &Format,
    source: Option<&Source>,
    outputs: impl FnOnce() -> Result<Vec<Output>>,
) -> Color {
    let color = Color::of(format.fourcc);
    if color.matrix != Matrix::Rgb {
        return color;
    }
    let gamut = |wide| if wide { Gamut::Bt2020 } else { Gamut::Bt709 };
    if let Some(transfer) = format.said.transfer {
        let wide = format.said.primaries != Some(sys::SPA_VIDEO_COLOR_PRIMARIES_BT709);
        return match transfer {
            sys::SPA_VIDEO_TRANSFER_SMPTE2084 => {
                tracing::info!("the capture says it is HDR (PQ): tone mapping it");
                Color {
                    gamut: gamut(wide),
                    ..Color::pq(None)
                }
            }
            sys::SPA_VIDEO_TRANSFER_ARIB_STD_B67 => {
                tracing::warn!("the capture says it is HLG, which isn't tone mapped");
                Color {
                    transfer: Transfer::Hlg,
                    gamut: gamut(wide),
                    ..color
                }
            }
            _ => color,
        };
    }
    // The guess, to be taken out once compositors say what they give.
    let Some(source) = source else {
        return color;
    };
    if !ten_bit(format.fourcc) || format.modifier.is_none() {
        return color;
    }
    let size = (format.width, format.height);
    let hdr = outputs()
        .and_then(|outputs| shared_hdr(&outputs, source, size).map_err(|why| anyhow!(why)));
    match hdr {
        Ok(hdr) => {
            tracing::info!(
                peak_nits = hdr.peak_nits,
                "the capture says nothing of its colours and its screen is in HDR: \
                 taking it for PQ and tone mapping it"
            );
            Color {
                gamut: gamut(hdr.wide),
                ..Color::pq(hdr.peak_nits)
            }
        }
        Err(why) => {
            tracing::info!(
                why = format!("{why:#}"),
                "taking the 10-bit capture for SDR"
            );
            color
        }
    }
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;
