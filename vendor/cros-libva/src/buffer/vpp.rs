// Icebreak: wrappers for VA-API's video processing pipeline (`va_vpp.h`),
// which converts and scales a surface into the one a picture renders to.

//! Wrappers around `VAProcPipelineParameterBuffer`.

use crate::bindings;

/// A rectangle of a surface, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rectangle {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

impl From<Rectangle> for bindings::VARectangle {
    fn from(rectangle: Rectangle) -> Self {
        Self {
            x: rectangle.x,
            y: rectangle.y,
            width: rectangle.width,
            height: rectangle.height,
        }
    }
}

/// A `VAProcColorStandardType`: how a surface's samples map to colour.
pub type ColourStandard = bindings::VAProcColorStandardType;
/// sRGB, as RGB screen captures are.
pub const COLOUR_STANDARD_SRGB: ColourStandard =
    bindings::_VAProcColorStandardType_VAProcColorStandardSRGB;
/// BT.709, as HD video is.
pub const COLOUR_STANDARD_BT709: ColourStandard =
    bindings::_VAProcColorStandardType_VAProcColorStandardBT709;
/// BT.601, as video that doesn't say otherwise is taken to be.
pub const COLOUR_STANDARD_BT601: ColourStandard =
    bindings::_VAProcColorStandardType_VAProcColorStandardBT601;

/// How the samples of a surface code colour: its matrix and range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour {
    pub standard: ColourStandard,
    /// Whether samples use the full range of their bits, as RGB does, or
    /// the reduced range video's YUV does.
    pub full_range: bool,
}

/// Wrapper over `VAProcPipelineParameterBuffer`: the surface to read, the
/// parts of it and of the output to map onto each other, and their
/// colours. The rectangles live in this wrapper, and then in the
/// [`Buffer`](crate::Buffer) made of it, as libva reads them when the
/// picture ends.
pub struct ProcPipelineParameterBuffer {
    inner: Box<bindings::VAProcPipelineParameterBuffer>,
    pub(crate) regions: Box<[bindings::VARectangle; 2]>,
}

impl ProcPipelineParameterBuffer {
    /// Reads `region` of `surface` (all of it when None) in `input`'s
    /// colours, into `output_region` of the picture's surface (all of it
    /// when None) in `output`'s, scaling as the sizes differ.
    pub fn new(
        surface: bindings::VASurfaceID,
        region: Option<Rectangle>,
        input: Colour,
        output_region: Option<Rectangle>,
        output: Colour,
    ) -> Self {
        let mut regions = Box::new([
            region.unwrap_or_default().into(),
            output_region.unwrap_or_default().into(),
        ]);
        let range = |full: bool| {
            if full {
                bindings::VA_SOURCE_RANGE_FULL as u8
            } else {
                bindings::VA_SOURCE_RANGE_REDUCED as u8
            }
        };
        let inner = Box::new(bindings::VAProcPipelineParameterBuffer {
            surface,
            surface_region: if region.is_some() {
                &regions[0]
            } else {
                std::ptr::null()
            },
            surface_color_standard: input.standard,
            output_region: if output_region.is_some() {
                &mut regions[1]
            } else {
                std::ptr::null()
            },
            output_color_standard: output.standard,
            input_color_properties: bindings::VAProcColorProperties {
                color_range: range(input.full_range),
                ..Default::default()
            },
            output_color_properties: bindings::VAProcColorProperties {
                color_range: range(output.full_range),
                ..Default::default()
            },
            ..Default::default()
        });
        Self { inner, regions }
    }

    pub(crate) fn inner_mut(&mut self) -> &mut bindings::VAProcPipelineParameterBuffer {
        &mut self.inner
    }
}
