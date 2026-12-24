//! A capture's picture, a screen's RGB or a camera's YUY2, NV12 or I420,
//! turned into the NV12 an encoder takes, and
//! scaled to the stream's size, by VA-API's video processing on the GPU
//! (VideoProc): no pixel goes through the CPU.

use std::{rc::Rc, sync::Arc, sync::Weak};

use anyhow::{Context as _, Result};
use libva::{
    self, BufferType, COLOUR_STANDARD_BT601, COLOUR_STANDARD_SRGB, Colour, Context, Display,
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
    image_formats: Option<Vec<libva::VAImageFormat>>,
    upload_image: Option<KeptImage>,
    readback_image: Option<KeptImage>,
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
            image_formats: None,
            upload_image: None,
            readback_image: None,
            rgba: Vec::new(),
            pictures: 0,
        })
    }

    fn image_format(&mut self, fourcc: u32, missing: &str) -> Result<libva::VAImageFormat> {
        if self.image_formats.is_none() {
            self.image_formats = Some(self.display.query_image_formats()?);
        }
        self.image_formats
            .as_ref()
            .and_then(|formats| {
                formats
                    .iter()
                    .find(|format| format.fourcc == fourcc)
                    .copied()
            })
            .with_context(|| missing.to_owned())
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
        let (fourcc, rt_format, planes_buf, plane_count) = match picture.fourcc {
            DRM_FORMAT_YUYV => (
                libva::VA_FOURCC_YUY2,
                libva::VA_RT_FORMAT_YUV422,
                [(width * 2, height, stride), (0, 0, 0), (0, 0, 0)],
                1,
            ),
            DRM_FORMAT_NV12 => (
                libva::VA_FOURCC_NV12,
                libva::VA_RT_FORMAT_YUV420,
                [
                    (width, height, stride),
                    (half_width * 2, half_height, stride),
                    (0, 0, 0),
                ],
                2,
            ),
            // Chroma rows half as long as luma's, as V4L2 and PipeWire lay
            // them.
            DRM_FORMAT_YUV420 => (
                libva::VA_FOURCC_I420,
                libva::VA_RT_FORMAT_YUV420,
                [
                    (width, height, stride),
                    (half_width, half_height, stride / 2),
                    (half_width, half_height, stride / 2),
                ],
                3,
            ),
            drm => (
                prime::va_fourcc(drm).context("not a format VA-API reads")?,
                libva::VA_RT_FORMAT_RGB32,
                [(width * 4, height, stride), (0, 0, 0), (0, 0, 0)],
                1,
            ),
        };
        let planes = &planes_buf[..plane_count];
        // Where each plane starts in the picture's bytes, one after another.
        let mut starts_buf = [0usize; 3];
        let mut at = 0usize;
        for (slot, &(_, rows, stride)) in starts_buf.iter_mut().zip(planes) {
            *slot = at;
            at += stride as usize * rows as usize;
        }
        let starts = &starts_buf[..plane_count];
        let short = planes
            .iter()
            .zip(starts)
            .any(|(&(row, rows, stride), &start)| {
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
        let size_of = (picture.width, picture.height);
        let mut image = match self.upload_image.take() {
            Some(kept) if kept.matches(fourcc, size_of) => kept,
            _ => {
                let format = self.image_format(fourcc, "VA-API has no image of this format")?;
                KeptImage::new(&self.display, format, size_of)?
            }
        };
        let (_, surface) = self.uploaded.as_ref().context("made above")?;
        let written = image.write_to(surface, |va_image, into| {
            let (pitches, offsets) = (va_image.pitches, va_image.offsets);
            for (plane, (&(row, rows, stride), &start)) in planes.iter().zip(starts).enumerate() {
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
        });
        if written.is_ok() {
            self.upload_image = Some(image);
        }
        written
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
        let mut image = match self.readback_image.take() {
            Some(kept) if kept.matches(libva::VA_FOURCC_BGRX, size) => kept,
            _ => {
                let format =
                    self.image_format(libva::VA_FOURCC_BGRX, "VA-API reads back no BGRx")?;
                KeptImage::new(&self.display, format, size)?
            }
        };
        let read = image.read_from(target, |va_image, bytes| {
            let (pitch, offset) = (va_image.pitches[0] as usize, va_image.offsets[0] as usize);
            let row_bytes = size.0 as usize * 4;
            let total = row_bytes * size.1 as usize;
            if rgba.len() != total {
                rgba.resize(total, 0);
            }
            for (y, dst_row) in rgba.chunks_exact_mut(row_bytes).enumerate() {
                let at = offset + y * pitch;
                let src_row = &bytes[at..at + row_bytes];
                for (dst, &[b, g, r, _]) in dst_row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(src_row.as_chunks::<4>().0)
                {
                    *dst = [r, g, b, 255];
                }
            }
        });
        if read.is_ok() {
            self.readback_image = Some(image);
        }
        read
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

/// Reusable `VAImage` allocation kept across frames of the same format and size.
/// Unmapped between frames so drivers never see `vaGetImage`/`vaPutImage` on a
/// mapped buffer.
struct KeptImage {
    display: Rc<Display>,
    image: libva::VAImage,
    fourcc: u32,
    size: (u32, u32),
}

impl KeptImage {
    fn new(
        display: &Rc<Display>,
        mut format: libva::VAImageFormat,
        size: (u32, u32),
    ) -> Result<Self> {
        let fourcc = format.fourcc;
        let mut image = libva::VAImage::default();
        // SAFETY: `display.handle()` is live, `format` and `image` are valid
        // pointers for the duration of the call, and dimensions are checked on
        // success via `va_ok`.
        let status = unsafe {
            libva::vaCreateImage(
                display.handle(),
                &mut format,
                size.0 as i32,
                size.1 as i32,
                &mut image,
            )
        };
        va_ok(status, "VA-API could not create image")?;
        Ok(Self {
            display: display.clone(),
            image,
            fourcc,
            size,
        })
    }

    fn matches(&self, fourcc: u32, size: (u32, u32)) -> bool {
        self.fourcc == fourcc && self.size == size
    }

    fn write_to(
        &mut self,
        surface: &Surface<()>,
        fill: impl FnOnce(&libva::VAImage, &mut [u8]),
    ) -> Result<()> {
        let dpy = self.display.handle();
        let mut addr = std::ptr::null_mut();
        // SAFETY: `dpy` and `self.image.buf` are valid and unmapped.
        let status = unsafe { libva::vaMapBuffer(dpy, self.image.buf, &mut addr) };
        va_ok(status, "VA-API could not map upload image")?;
        // SAFETY: `vaMapBuffer` succeeded for `self.image.data_size` bytes.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(addr.cast::<u8>(), self.image.data_size as usize)
        };
        fill(&self.image, bytes);
        // SAFETY: matches the successful `vaMapBuffer` above.
        let status = unsafe { libva::vaUnmapBuffer(dpy, self.image.buf) };
        va_ok(status, "VA-API could not unmap upload image")?;
        // SAFETY: `dpy`, `surface.id()`, and `self.image.image_id` are valid,
        // and the image buffer has been unmapped.
        let status = unsafe {
            libva::vaPutImage(
                dpy,
                surface.id(),
                self.image.image_id,
                0,
                0,
                self.size.0,
                self.size.1,
                0,
                0,
                self.size.0,
                self.size.1,
            )
        };
        va_ok(status, "VA-API could not upload image")
    }

    fn read_from(
        &mut self,
        surface: &Surface<()>,
        read: impl FnOnce(&libva::VAImage, &[u8]),
    ) -> Result<()> {
        let dpy = self.display.handle();
        // SAFETY: `dpy`, `surface.id()`, and `self.image.image_id` are valid
        // and the image buffer is unmapped.
        let status = unsafe {
            libva::vaGetImage(
                dpy,
                surface.id(),
                0,
                0,
                self.size.0,
                self.size.1,
                self.image.image_id,
            )
        };
        va_ok(status, "VA-API could not read image")?;
        let mut addr = std::ptr::null_mut();
        // SAFETY: `dpy` and `self.image.buf` are valid and unmapped.
        let status = unsafe { libva::vaMapBuffer(dpy, self.image.buf, &mut addr) };
        va_ok(status, "VA-API could not map readback image")?;
        // SAFETY: `vaMapBuffer` succeeded for `self.image.data_size` bytes.
        let bytes =
            unsafe { std::slice::from_raw_parts(addr.cast::<u8>(), self.image.data_size as usize) };
        read(&self.image, bytes);
        // SAFETY: matches the successful `vaMapBuffer` above.
        let status = unsafe { libva::vaUnmapBuffer(dpy, self.image.buf) };
        va_ok(status, "VA-API could not unmap readback image")
    }
}

impl Drop for KeptImage {
    fn drop(&mut self) {
        // SAFETY: `self.image` was created on `self.display` and is unmapped.
        unsafe {
            libva::vaDestroyImage(self.display.handle(), self.image.image_id);
        }
    }
}

fn va_ok(code: libva::VAStatus, what: &str) -> Result<()> {
    if code as u32 == libva::VA_STATUS_SUCCESS {
        Ok(())
    } else {
        // SAFETY: `vaErrorStr` returns a static null-terminated C string.
        let message = unsafe { std::ffi::CStr::from_ptr(libva::vaErrorStr(code)) };
        anyhow::bail!("{what}: {}", message.to_string_lossy());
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
