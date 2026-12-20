//! A capture's RGB picture turned into the NV12 an encoder takes, and
//! scaled to the stream's size, by VA-API's video processing on the GPU
//! (VideoProc): no pixel goes through the CPU.

use std::{rc::Rc, sync::Arc, sync::Weak};

use anyhow::{Context as _, Result};
use cros_codecs::libva::{
    BufferType, COLOUR_STANDARD_BT709, COLOUR_STANDARD_SRGB, Colour, Context, Display, Picture,
    ProcPipelineParameterBuffer, Rectangle, Surface, VAEntrypoint, VAProfile,
};

use super::prime::{self, Prime};
use crate::frame::DmabufBuffer;

/// How many captured buffers stay imported: a capture cycles a few.
const IMPORTED: usize = 8;

/// VA-API's video processing on one display, and the captured buffers it
/// has imported, each once.
pub struct Converter {
    display: Rc<Display>,
    context: Rc<Context>,
    imported: Vec<(Weak<DmabufBuffer>, Surface<Prime>)>,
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
    /// BT.709 NV12 of video's range, and waits until it's there.
    pub fn convert(
        &mut self,
        buffer: &Arc<DmabufBuffer>,
        target: &Surface<()>,
        size: (u32, u32),
    ) -> Result<()> {
        let source = self.source(buffer)?;
        let params = ProcPipelineParameterBuffer::new(
            self.imported[source].1.id(),
            None,
            Colour {
                standard: COLOUR_STANDARD_SRGB,
                full_range: true,
            },
            Some(Rectangle {
                x: 0,
                y: 0,
                width: u16::try_from(size.0)?,
                height: u16::try_from(size.1)?,
            }),
            Colour {
                standard: COLOUR_STANDARD_BT709,
                full_range: false,
            },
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
