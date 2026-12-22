//! A picture in shared memory, copied to the GPU once into the images the
//! convert pass samples, like an imported one: RGB from a compositor that
//! gives no DMA-BUFs, or a camera's YUY2, NV12 or I420.

use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use vulkanalia::{prelude::v1_3::*, vk};

use super::{
    context::Context,
    convert::{Kind, Sampled},
    import::{colour, format},
    memory::{Buffer, buffer},
    record::{barriers, image_barrier},
};
use crate::frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV, Shared};

/// One plane of a shared picture, as an image to copy it into: its format,
/// size in texels, row length in texels and offset in the picture's bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Plane {
    format: vk::Format,
    extent: (u32, u32),
    row: u32,
    offset: u64,
}

/// How a picture's bytes lie: what the shader reads, its planes, and how
/// many bytes it takes.
fn layout(picture: &Shared<'_>) -> Result<(Kind, Vec<Plane>, u64)> {
    let (width, height, stride) = (picture.width, picture.height, picture.stride);
    let rows = u64::from(stride) * u64::from(height);
    let plane = |format, extent, row, offset| Plane {
        format,
        extent,
        row,
        offset,
    };
    let laid = match picture.fourcc {
        DRM_FORMAT_YUYV if stride >= width * 2 && width.is_multiple_of(2) => (
            Kind::Yuyv,
            vec![plane(
                vk::Format::R8G8_UNORM,
                (width, height),
                stride / 2,
                0,
            )],
            rows,
        ),
        DRM_FORMAT_NV12 if stride >= width && stride.is_multiple_of(2) => {
            let halves = (width.div_ceil(2), height.div_ceil(2));
            (
                Kind::Nv12,
                vec![
                    plane(vk::Format::R8_UNORM, (width, height), stride, 0),
                    plane(vk::Format::R8G8_UNORM, halves, stride / 2, rows),
                ],
                rows + u64::from(stride) * u64::from(halves.1),
            )
        }
        // Chroma rows half as long as luma's, as V4L2 and PipeWire lay
        // them.
        DRM_FORMAT_YUV420 if stride >= width && stride.is_multiple_of(2) => {
            let halves = (width.div_ceil(2), height.div_ceil(2));
            let chroma = u64::from(stride / 2) * u64::from(halves.1);
            (
                Kind::I420,
                vec![
                    plane(vk::Format::R8_UNORM, (width, height), stride, 0),
                    plane(vk::Format::R8_UNORM, halves, stride / 2, rows),
                    plane(vk::Format::R8_UNORM, halves, stride / 2, rows + chroma),
                ],
                rows + 2 * chroma,
            )
        }
        fourcc => {
            let format = format(fourcc)
                .with_context(|| format!("Vulkan doesn't take pictures of fourcc {fourcc:#x}"))?;
            if !stride.is_multiple_of(4) || stride / 4 < width {
                bail!("a shared picture's rows of {stride} bytes don't hold its pixels");
            }
            (
                Kind::Rgb,
                vec![plane(format, (width, height), stride / 4, 0)],
                rows,
            )
        }
    };
    Ok(laid)
}

/// An image a plane is uploaded into.
#[derive(Default)]
struct Image {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
}

/// The images a shared picture is uploaded into, and the buffer it's
/// copied through, made again when the picture's shape changes.
pub(super) struct Upload {
    context: Arc<Context>,
    /// The picture's fourcc, size and row length in bytes.
    shape: (u32, u32, u32, u32),
    kind: Kind,
    planes: Vec<Plane>,
    staging: Buffer,
    images: Vec<Image>,
}

impl Upload {
    /// An upload of `picture`'s shape, or `kept` when it has it already.
    pub fn fit(context: &Arc<Context>, kept: Option<Self>, picture: &Shared<'_>) -> Result<Self> {
        let shape = (
            picture.fourcc,
            picture.width,
            picture.height,
            picture.stride,
        );
        if let Some(kept) = kept.filter(|kept| kept.shape == shape) {
            return Ok(kept);
        }
        let (kind, planes, bytes) = layout(picture)?;
        let mut made = Self {
            context: context.clone(),
            shape,
            kind,
            planes: planes.clone(),
            staging: Buffer::default(),
            images: Vec::new(),
        };
        // SAFETY: each object is made as the spec gives it and kept in
        // `made`, which destroys it, whether this finishes or not.
        unsafe {
            made.staging = buffer(
                context,
                bytes,
                vk::BufferUsageFlags::TRANSFER_SRC,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                None,
            )?;
            for plane in &planes {
                made.images.push(Image::default());
                let image = made.images.last_mut().expect("pushed");
                make_image(context, plane, image)?;
            }
        }
        Ok(made)
    }

    /// What the convert pass samples.
    pub fn sampled(&self) -> Sampled {
        let view = |index: usize| self.images.get(index).unwrap_or(&self.images[0]).view;
        Sampled {
            view: view(0),
            halves: view(1),
            thirds: view(2),
            kind: self.kind,
            // A picture in shared memory says nothing: SDR.
            tone: None,
        }
    }

    /// Copies `picture`'s bytes into the staging buffer, and records their
    /// copy into the images, which end in `GENERAL` layout for the pass.
    pub unsafe fn record(&self, command: vk::CommandBuffer, picture: &Shared<'_>) -> Result<()> {
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let bytes = self.staging.size as usize;
            let Some(rows) = picture.bytes.get(..bytes) else {
                bail!(
                    "a shared picture of {} bytes, not {bytes}",
                    picture.bytes.len()
                );
            };
            // SAFETY: the staging memory is mapped, `bytes` long, and no copy
            // reads it: the last frame's work was waited for.
            std::ptr::copy_nonoverlapping(rows.as_ptr(), self.staging.mapped.cast_mut(), bytes);
            let context = &*self.context;
            let ignored = (vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED);
            let to_copy: Vec<_> = self
                .images
                .iter()
                .map(|image| {
                    image_barrier(
                        image.image,
                        (
                            vk::ImageLayout::UNDEFINED,
                            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        ),
                        (
                            vk::PipelineStageFlags2::COMPUTE_SHADER,
                            vk::AccessFlags2::NONE,
                        ),
                        (
                            vk::PipelineStageFlags2::COPY,
                            vk::AccessFlags2::TRANSFER_WRITE,
                        ),
                        ignored,
                        1,
                    )
                })
                .collect();
            barriers(context, command, &to_copy, &[]);
            for (plane, image) in self.planes.iter().zip(&self.images) {
                let region = vk::BufferImageCopy {
                    buffer_offset: plane.offset,
                    buffer_row_length: plane.row,
                    buffer_image_height: 0,
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    },
                    image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
                    image_extent: vk::Extent3D {
                        width: plane.extent.0,
                        height: plane.extent.1,
                        depth: 1,
                    },
                };
                context.device.cmd_copy_buffer_to_image(
                    command,
                    self.staging.buffer,
                    image.image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[region],
                );
            }
            let to_sample: Vec<_> = self
                .images
                .iter()
                .map(|image| {
                    image_barrier(
                        image.image,
                        (
                            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                            vk::ImageLayout::GENERAL,
                        ),
                        (
                            vk::PipelineStageFlags2::COPY,
                            vk::AccessFlags2::TRANSFER_WRITE,
                        ),
                        (
                            vk::PipelineStageFlags2::COMPUTE_SHADER,
                            vk::AccessFlags2::SHADER_SAMPLED_READ,
                        ),
                        ignored,
                        1,
                    )
                })
                .collect();
            barriers(context, command, &to_sample, &[]);
            Ok(())
        }
    }
}

/// Makes the image `plane` is copied into, and its view, into `image`.
unsafe fn make_image(context: &Context, plane: &Plane, image: &mut Image) -> Result<()> {
    // SAFETY: the caller keeps this function's contract: the handles it
    // passes were made on this device and live; the commands are
    // called as the Vulkan spec gives them.
    unsafe {
        let device = &context.device;
        image.image = device.create_image(
            &vk::ImageCreateInfo::builder()
                .image_type(vk::ImageType::_2D)
                .format(plane.format)
                .extent(vk::Extent3D {
                    width: plane.extent.0,
                    height: plane.extent.1,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED),
            None,
        )?;
        let requirements = device.get_image_memory_requirements(image.image);
        let memory_type = context.memory_type(
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;
        image.memory = device.allocate_memory(
            &vk::MemoryAllocateInfo::builder()
                .allocation_size(requirements.size)
                .memory_type_index(memory_type),
            None,
        )?;
        device.bind_image_memory(image.image, image.memory, 0)?;
        image.view = device
            .create_image_view(
                &vk::ImageViewCreateInfo::builder()
                    .image(image.image)
                    .view_type(vk::ImageViewType::_2D)
                    .format(plane.format)
                    .subresource_range(colour()),
                None,
            )
            .context("Vulkan made no view of an uploaded picture")?;
        Ok(())
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // SAFETY: the encoder waits for each frame's work, so nothing uses
        // these; null handles are no-ops.
        unsafe {
            let device = &self.context.device;
            for image in &self.images {
                device.destroy_image_view(image.view, None);
                device.destroy_image(image.image, None);
                device.free_memory(image.memory, None);
            }
            self.staging.destroy(device);
        }
    }
}
