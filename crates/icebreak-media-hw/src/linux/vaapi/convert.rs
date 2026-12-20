//! A capture's RGB picture turned into the NV12 an encoder takes, and
//! scaled to the stream's size, by VA-API's video processing on the GPU
//! (VideoProc): no pixel goes through the CPU.

use std::{rc::Rc, sync::Arc, sync::Weak};

use anyhow::{Context as _, Result};
use cros_codecs::libva::{
    self, BufferType, COLOUR_STANDARD_BT601, COLOUR_STANDARD_SRGB, Colour, Context, Display, Image,
    Picture, ProcPipelineParameterBuffer, Rectangle, Surface, UsageHint, VAEntrypoint, VAProfile,
    VASurfaceID,
};

use super::prime::{self, Prime};
use crate::frame::DmabufBuffer;

/// A picture in shared memory: rows of `stride` bytes in `bytes`.
pub struct Shared<'a> {
    pub fourcc: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bytes: &'a [u8],
}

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
            pictures: 0,
        })
    }

    /// `buffer` as a surface, imported the first time it's seen.
    fn source(&mut self, buffer: &Arc<DmabufBuffer>) -> Result<usize> {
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
        self.process(source, target, size, VIDEO)
    }

    /// Copies a picture in shared memory, `stride` bytes a row, to the GPU,
    /// then converts it as [`Self::convert`] does. The one copy a compositor
    /// without DMA-BUFs leaves.
    pub fn upload(
        &mut self,
        picture: &Shared<'_>,
        target: &Surface<()>,
        size: (u32, u32),
    ) -> Result<()> {
        let fourcc = prime::va_fourcc(picture.fourcc).context("not a format VA-API reads")?;
        let row = picture.width as usize * 4;
        let needed = (picture.stride as usize * picture.height.saturating_sub(1) as usize) + row;
        if (picture.stride as usize) < row || picture.bytes.len() < needed {
            anyhow::bail!("the shared picture is smaller than its size");
        }
        let made = (fourcc, picture.width, picture.height);
        if self.uploaded.as_ref().is_none_or(|(kind, _)| *kind != made) {
            self.uploaded = None;
            let surface = self
                .display
                .create_surfaces(
                    libva::VA_RT_FORMAT_RGB32,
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
            let (pitch, offset) = (image.image().pitches[0], image.image().offsets[0]);
            let into = image.as_mut();
            for (y, from) in picture
                .bytes
                .chunks(picture.stride as usize)
                .take(picture.height as usize)
                .enumerate()
            {
                let at = (offset + y as u32 * pitch) as usize;
                into[at..at + row].copy_from_slice(&from[..row]);
            }
        }
        let source = surface.id();
        self.process(source, target, size, VIDEO)
    }

    /// A small copy of `buffer`, scaled to `size` on the GPU and read back
    /// as RGBA: Discord's preview of the stream, once every five minutes.
    pub fn snapshot(&mut self, buffer: &Arc<DmabufBuffer>, size: (u32, u32)) -> Result<Vec<u8>> {
        let source = self.source(buffer)?;
        let source = self.imported[source].1.id();
        let target = self
            .display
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
            .context("VA-API made no surface for the preview")?;
        self.process(source, &target, size, SRGB)?;
        let format = self
            .display
            .query_image_formats()?
            .into_iter()
            .find(|format| format.fourcc == libva::VA_FOURCC_BGRX)
            .context("VA-API reads back no BGRx")?;
        let image = Image::create_from(&target, format, size, size)?;
        let (pitch, offset) = (image.image().pitches[0], image.image().offsets[0]);
        let bytes = image.as_ref();
        let mut rgba = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
        for y in 0..size.1 {
            let at = (offset + y * pitch) as usize;
            for [b, g, r, _] in bytes[at..at + size.0 as usize * 4].as_chunks::<4>().0 {
                rgba.extend_from_slice(&[*r, *g, *b, 255]);
            }
        }
        Ok(rgba)
    }

    fn process(
        &mut self,
        source: VASurfaceID,
        target: &Surface<()>,
        size: (u32, u32),
        output: Colour,
    ) -> Result<()> {
        let params = ProcPipelineParameterBuffer::new(
            source,
            None,
            SRGB,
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
