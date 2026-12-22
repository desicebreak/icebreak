//! A capture's picture, a screen's RGB or a camera's YUY2, NV12 or I420,
//! turned into the NV12 an encoder takes, and
//! scaled to the stream's size, by VA-API's video processing on the GPU
//! (VideoProc): no pixel goes through the CPU.

use std::{rc::Rc, sync::Arc, sync::Weak};

use anyhow::{Context as _, Result};
use libva::{
    self, BufferType, COLOUR_STANDARD_BT601, COLOUR_STANDARD_SRGB, Colour, Context, Display, Image,
    Picture, ProcPipelineParameterBuffer, Rectangle, Surface, UsageHint, VAEntrypoint, VAProfile,
    VASurfaceID,
};

use super::prime::{self, Prime};
use crate::color::Transfer;
use crate::frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV, DmabufBuffer, Shared};

/// What a screen is in: sRGB of the full range.
const SRGB: Colour = Colour {
    standard: COLOUR_STANDARD_SRGB,
    full_range: true,
};

/// What the encoder takes: BT.601 of video's range, which a viewer takes a
/// stream that doesn't say to be, as Discord's client does and libyuv
/// converts captures to for x264.
const VIDEO: Colour = Colour {
    standard: COLOUR_STANDARD_BT601,
    full_range: false,
};

/// How many captured buffers stay imported: a capture cycles a few.
const IMPORTED: usize = 8;

/// VA-API's video processing on one display, and the captured buffers it
/// has imported, each once.
pub struct Converter {
    display: Rc<Display>,
    context: Rc<Context>,
    imported: Vec<(Weak<DmabufBuffer>, Surface<Prime>)>,
    /// Where a picture in shared memory is copied to, made for the first.
    uploaded: Option<((u32, u32, u32), Surface<()>)>,
    /// What a camera's self-view is scaled into and read back through,
    /// kept while its size stays.
    preview: Option<((u32, u32), Surface<()>)>,
    rgba: Vec<u8>,
    pictures: u64,
}

impl Converter {
    pub fn new(display: &Rc<Display>) -> Result<Self> {
        let entrypoints = display
            .query_config_entrypoints(VAProfile::VAProfileNone)
            .unwrap_or_default();
        if !entrypoints.contains(&VAEntrypoint::VAEntrypointVideoProc) {
            anyhow::bail!("this GPU's VA-API driver has no video processing");
        }
        let config = display
            .create_config(
                vec![],
                VAProfile::VAProfileNone,
                VAEntrypoint::VAEntrypointVideoProc,
            )
            .context("VA-API didn't configure video processing")?;
        let context = display
            .create_context::<()>(&config, 0, 0, None, true)
            .context("VA-API didn't start video processing")?;
        Ok(Self {
            display: display.clone(),
            context,
            imported: Vec::new(),
            uploaded: None,
            preview: None,
            rgba: Vec::new(),
            pictures: 0,
        })
    }

    /// `buffer` as a surface, imported the first time it's seen.
    fn source(&mut self, buffer: &Arc<DmabufBuffer>) -> Result<usize> {
        // VA-API's video processing tone maps only HDR10 video (P010), not
        // an RGB screen: better to fail than to send a washed-out picture.
        if matches!(buffer.color.transfer, Transfer::Pq | Transfer::Hlg) {
            anyhow::bail!(
                "This screen is in HDR, which VA-API can't tone map: an HDR screen is \
                 shared only through Vulkan Video"
            );
        }
        self.imported.retain(|(kept, _)| kept.strong_count() > 0);
        if let Some(index) = self
            .imported
            .iter()
            .position(|(kept, _)| std::ptr::eq(kept.as_ptr(), Arc::as_ptr(buffer)))
        {
            return Ok(index);
        }
        if self.imported.len() >= IMPORTED {
            self.imported.remove(0);
        }
        let surface = prime::import(&self.display, buffer)?;
        self.imported.push((Arc::downgrade(buffer), surface));
        Ok(self.imported.len() - 1)
    }

    /// Draws all of `buffer` into the top left `size` of `target`, as
    /// BT.601 NV12 of video's range, and waits until it's there.
    pub fn convert(
        &mut self,
        buffer: &Arc<DmabufBuffer>,
        target: &Surface<()>,
        size: (u32, u32),
    ) -> Result<()> {
        let source = self.source(buffer)?;
        let source = self.imported[source].1.id();
        self.process((source, SRGB), target, size, VIDEO)
    }

    /// Copies a picture in shared memory, `stride` bytes a row, to the GPU,
    /// then converts it as [`Self::convert`] does: RGB from a compositor
    /// without DMA-BUFs, or a camera's YUY2, NV12 or I420. The one copy
    /// either leaves.
    pub fn upload(
        &mut self,
        picture: &Shared<'_>,
        target: &Surface<()>,
        size: (u32, u32),
    ) -> Result<()> {
        self.put(picture)?;
        self.convert_uploaded(target, size)
    }

    /// Converts the picture [`Self::put`] copied last into the top left
    /// `size` of `target`, as [`Self::convert`] does, without copying it
    /// again: each simulcast layer from one upload.
    pub fn convert_uploaded(&mut self, target: &Surface<()>, size: (u32, u32)) -> Result<()> {
        let ((fourcc, ..), surface) = self.uploaded.as_ref().context("nothing uploaded")?;
        let source = (surface.id(), colour_of(*fourcc));
        self.process(source, target, size, VIDEO)
    }

    /// Copies a picture in shared memory, `stride` bytes a row, to the GPU,
    /// where [`Self::convert_uploaded`] and [`Self::preview_uploaded`] read it:
    /// RGB from a compositor without DMA-BUFs, or a camera's YUY2, NV12 or
    /// I420.
    pub fn put(&mut self, picture: &Shared<'_>) -> Result<()> {
        let (width, height, stride) = (picture.width, picture.height, picture.stride);
        let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
        // The format, each plane's bytes a row, rows and stride in the
        // picture, and its colours.
        let (fourcc, rt_format, planes) = match picture.fourcc {
            DRM_FORMAT_YUYV => (
                libva::VA_FOURCC_YUY2,
                libva::VA_RT_FORMAT_YUV422,
                vec![(width * 2, height, stride)],
            ),
            DRM_FORMAT_NV12 => (
                libva::VA_FOURCC_NV12,
                libva::VA_RT_FORMAT_YUV420,
                vec![
                    (width, height, stride),
                    (half_width * 2, half_height, stride),
                ],
            ),
            // Chroma rows half as long as luma's, as V4L2 and PipeWire lay
            // them.
            DRM_FORMAT_YUV420 => (
                libva::VA_FOURCC_I420,
                libva::VA_RT_FORMAT_YUV420,
                vec![
                    (width, height, stride),
                    (half_width, half_height, stride / 2),
                    (half_width, half_height, stride / 2),
                ],
            ),
            drm => (
                prime::va_fourcc(drm).context("not a format VA-API reads")?,
                libva::VA_RT_FORMAT_RGB32,
                vec![(width * 4, height, stride)],
            ),
        };
        // Where each plane starts in the picture's bytes, one after another.
        let starts: Vec<usize> = planes
            .iter()
            .scan(0, |at, &(_, rows, stride)| {
                let start = *at;
                *at += stride as usize * rows as usize;
                Some(start)
            })
            .collect();
        let short = planes
            .iter()
            .zip(&starts)
            .any(|(&(row, rows, stride), start)| {
                let needed = start + (stride * rows.saturating_sub(1) + row) as usize;
                stride < row || picture.bytes.len() < needed
            });
        if short {
            anyhow::bail!("the shared picture is smaller than its size");
        }
        let made = (fourcc, picture.width, picture.height);
        if self.uploaded.as_ref().is_none_or(|(kind, _)| *kind != made) {
            self.uploaded = None;
            let surface = self
                .display
                .create_surfaces(
                    rt_format,
                    Some(fourcc),
                    picture.width,
                    picture.height,
                    Some(UsageHint::USAGE_HINT_VPP_READ),
                    vec![()],
                )
                .context("VA-API made no surface to upload to")?
                .pop()
                .context("VA-API made no surface to upload to")?;
            self.uploaded = Some((made, surface));
        }
        let (_, surface) = self.uploaded.as_ref().context("made above")?;
        let format = self
            .display
            .query_image_formats()?
            .into_iter()
            .find(|format| format.fourcc == fourcc)
            .context("VA-API has no image of this format")?;
        let size_of = (picture.width, picture.height);
        {
            let mut image = Image::create_from(surface, format, size_of, size_of)?;
            let (pitches, offsets) = (image.image().pitches, image.image().offsets);
            let into = image.as_mut();
            for (plane, (&(row, rows, stride), &start)) in planes.iter().zip(&starts).enumerate() {
                let row = row as usize;
                for (y, from) in picture.bytes[start..]
                    .chunks(stride as usize)
                    .take(rows as usize)
                    .enumerate()
                {
                    let at = (offsets[plane] + y as u32 * pitches[plane]) as usize;
                    into[at..at + row].copy_from_slice(&from[..row]);
                }
            }
        }
        Ok(())
    }

    /// A small copy of `buffer`, scaled to `size` on the GPU and read back
    /// as RGBA: Discord's preview of the stream, once every five minutes.
    pub fn snapshot(&mut self, buffer: &Arc<DmabufBuffer>, size: (u32, u32)) -> Result<Vec<u8>> {
        let source = self.source(buffer)?;
        let source = self.imported[source].1.id();
        let target = self.target(size)?;
        let mut rgba = Vec::new();
        self.read_back((source, SRGB), &target, size, &mut rgba)?;
        Ok(rgba)
    }

    /// Hands `take` the picture [`Self::upload`] copied last, scaled to
    /// `size` on the GPU, as RGBA rows: a camera's self-view.
    pub fn preview_uploaded(
        &mut self,
        size: (u32, u32),
        take: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        let ((fourcc, ..), surface) = self.uploaded.as_ref().context("nothing uploaded")?;
        let colour = colour_of(*fourcc);
        let source = surface.id();
        let target = match self.preview.take() {
            Some((kept, target)) if kept == size => target,
            _ => self.target(size)?,
        };
        let mut rgba = std::mem::take(&mut self.rgba);
        let read = self.read_back((source, colour), &target, size, &mut rgba);
        if read.is_ok() {
            take(&rgba);
        }
        (self.preview, self.rgba) = (Some((size, target)), rgba);
        read
    }

    /// A BGRx surface of `size` to scale into and read back.
    fn target(&self, size: (u32, u32)) -> Result<Surface<()>> {
        self.display
            .create_surfaces(
                libva::VA_RT_FORMAT_RGB32,
                Some(libva::VA_FOURCC_BGRX),
                size.0,
                size.1,
                Some(UsageHint::USAGE_HINT_VPP_WRITE),
                vec![()],
            )
            .context("VA-API made no surface for the preview")?
            .pop()
            .context("VA-API made no surface for the preview")
    }

    /// Scales `source` into `target` as sRGB, and reads it back into
    /// `rgba`.
    fn read_back(
        &mut self,
        source: (VASurfaceID, Colour),
        target: &Surface<()>,
        size: (u32, u32),
        rgba: &mut Vec<u8>,
    ) -> Result<()> {
        self.process(source, target, size, SRGB)?;
        let format = self
            .display
            .query_image_formats()?
            .into_iter()
            .find(|format| format.fourcc == libva::VA_FOURCC_BGRX)
            .context("VA-API reads back no BGRx")?;
        let image = Image::create_from(target, format, size, size)?;
        let (pitch, offset) = (image.image().pitches[0], image.image().offsets[0]);
        let bytes = image.as_ref();
        rgba.clear();
        rgba.reserve(size.0 as usize * size.1 as usize * 4);
        for y in 0..size.1 {
            let at = (offset + y * pitch) as usize;
            for [b, g, r, _] in bytes[at..at + size.0 as usize * 4].as_chunks::<4>().0 {
                rgba.extend_from_slice(&[*r, *g, *b, 255]);
            }
        }
        Ok(())
    }

    fn process(
        &mut self,
        (source, input): (VASurfaceID, Colour),
        target: &Surface<()>,
        size: (u32, u32),
        output: Colour,
    ) -> Result<()> {
        let params = ProcPipelineParameterBuffer::new(
            source,
            None,
            input,
            Some(Rectangle {
                x: 0,
                y: 0,
                width: u16::try_from(size.0)?,
                height: u16::try_from(size.1)?,
            }),
            output,
        );
        self.pictures += 1;
        let mut picture = Picture::new(self.pictures, self.context.clone(), target);
        picture.add_buffer(
            self.context
                .create_buffer(BufferType::ProcPipelineParameter(params))
                .context("VA-API took no video processing parameters")?,
        );
        picture
            .begin()
            .and_then(Picture::render)
            .and_then(Picture::end)
            .context("VA-API didn't convert the capture")?
            .sync()
            .map_err(|(error, _)| error)
            .context("VA-API didn't finish converting the capture")?;
        Ok(())
    }
}

/// The colours of an uploaded picture of VA-API's `fourcc`: a camera's
/// video range, or a screen's RGB.
fn colour_of(fourcc: u32) -> Colour {
    match fourcc {
        libva::VA_FOURCC_YUY2 | libva::VA_FOURCC_NV12 | libva::VA_FOURCC_I420 => VIDEO,
        _ => SRGB,
    }
}
