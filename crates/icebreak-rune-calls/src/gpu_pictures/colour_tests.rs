//! Pictures on the GPU keep their colours. Each recording is decoded on
//! each GPU's VA-API driver, shown through [`show`] as a watched stream's
//! pictures are, and drawn by Rune's YUV→RGB pass, as the window draws
//! them. The colour bars read back must be red, green and blue: NVIDIA's
//! pictures came out green when Rune imported NV12 there as one image.
//!
//! These run on the GPUs the machine has, through the libva driver
//! `LIBVA_DRIVER_NAME` names, and pass quietly where none opens: CI has no
//! GPU. See docs/building.md for testing Intel's beside NVIDIA's.

use icebreak_media_hw::{
    GpuFrame, HwDecoder, VideoCodec,
    fixtures::{recording, short_recording, units},
    frame::Orientation,
    linux::{render_nodes, vaapi::VaapiDecoder},
};
use icebreak_rune_kit::ui::call_video::GpuStream;
use rune::gpu;
use rune::native_surface::{SurfaceDraw, SurfaceRenderer};

use super::show;

const WIDTH: u32 = 320;
const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8UnormSrgb;

/// The PCI vendor of the GPU a VA-API driver drives.
pub(super) fn vendor(driver: &str) -> Option<u32> {
    match driver {
        "nvidia" => Some(0x10de),
        "iHD" | "i965" => Some(0x8086),
        "radeonsi" => Some(0x1002),
        _ => None,
    }
}

/// A Vulkan device on the GPU of `vendor`, with what the window's has for
/// video.
pub(super) fn device(vendor: u32) -> Option<(gpu::Device, gpu::Queue)> {
    let instance = gpu::Instance::new(gpu::InstanceDescriptor::new_without_display_handle());
    let adapter = instance
        .enumerate_adapters(gpu::Backends::VULKAN)
        .into_inner()
        .into_iter()
        .find(|adapter| adapter.get_info().vendor == vendor)?;
    // NV12, and P010 with the 16-bit planes it is copied into.
    let wanted = gpu::backend::free_features(&adapter)
        | gpu::Features::TEXTURE_FORMAT_NV12
        | gpu::Features::TEXTURE_FORMAT_P010
        | gpu::Features::TEXTURE_FORMAT_16BIT_NORM;
    let descriptor = gpu::DeviceDescriptor {
        label: Some("colour test"),
        required_features: adapter.features() & wanted,
        ..Default::default()
    };
    adapter.request_device(&descriptor).into_inner().ok()
}

/// Draws `stream`'s picture, `height` rows tall, into a texture of its
/// size and reads it back, as RGBA rows.
pub(super) fn draw(
    device: &gpu::Device,
    queue: &gpu::Queue,
    stream: &GpuStream,
    height: u32,
) -> Vec<u8> {
    let mut renderer = SurfaceRenderer::new(device, FORMAT);
    let rect = [0.0, 0.0, WIDTH as f32, height as f32];
    let draws = [SurfaceDraw::new(stream.surface.clone(), rect)];
    renderer.prepare(device, queue, &draws, (WIDTH, height));
    assert_eq!(stream.surface.last_error(), None);
    let target = device.create_texture(&gpu::TextureDescriptor {
        label: Some("colour test"),
        size: gpu::Extent3d {
            width: WIDTH,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format: FORMAT,
        usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    // 320 pixels' rows are 1280 bytes, a multiple of the 256 copies need.
    let row = WIDTH * 4;
    let readback = device.create_buffer(&gpu::BufferDescriptor {
        label: Some("colour test"),
        size: u64::from(row * height),
        usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let view = target.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.encode_waits(&mut encoder);
    {
        let mut pass = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: gpu::Operations {
                    load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
                    store: gpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        for index in 0..renderer.len() {
            renderer.draw(&mut pass, index);
        }
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        gpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: gpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        target.size(),
    );
    renderer.submit(queue, encoder);
    let slice = readback.slice(..);
    slice.map_async(gpu::MapMode::Read, |_| {});
    device.poll(gpu::PollType::wait_indefinitely()).unwrap();
    let pixels = slice.get_mapped_range().unwrap().to_vec();
    readback.unmap();
    pixels
}

/// The colour at `x`, `y` of the drawn picture, without its alpha.
pub(super) fn at(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let start = ((y * WIDTH + x) * 4) as usize;
    [pixels[start], pixels[start + 1], pixels[start + 2]]
}

/// Decodes `file`, a recording `height` rows tall in `codec`, on each GPU,
/// shows each picture, and checks the last one's bars on row `row`.
fn keeps_colours(codec: VideoCodec, file: &[u8], height: u32, row: u32) {
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        let Some(driver) = node.va_driver() else {
            continue;
        };
        if named.as_deref().is_some_and(|named| named != driver) {
            continue;
        }
        if !icebreak_media_hw::probe(&node, &[]).has(codec, icebreak_media_hw::Direction::Decode) {
            eprintln!("{}: decodes no {codec:?}", node.label());
            continue;
        }
        let (Some(vendor), Ok(mut decoder)) =
            (vendor(driver), VaapiDecoder::new(&node, codec, &[]))
        else {
            eprintln!("{}: no {codec:?} decoder", node.label());
            continue;
        };
        let Some((device, queue)) = device(vendor) else {
            eprintln!("{}: no Vulkan device", node.label());
            continue;
        };
        let mut stream = GpuStream::default();
        for unit in units(codec, file) {
            let decoded = decoder.decode(unit, Orientation::default()).unwrap();
            if let Some(decoded) = decoded {
                let GpuFrame::Dmabuf(frame) = decoded.frame else {
                    panic!("VA-API gave a picture that is not a DMA-BUF");
                };
                assert!(show(frame, &mut stream), "{codec:?} on {}", node.label());
            }
        }
        let pixels = draw(&device, &queue, &stream, height);
        // Below the grey box, clear of the moving band: red, green, blue.
        let bars = [(25, 0), (80, 1), (185, 2)].map(|(x, channel)| (at(&pixels, x, row), channel));
        eprintln!("{} {codec:?}: bars {bars:?}", decoder.engine());
        for (colour, channel) in bars {
            for (other, &value) in colour.iter().enumerate() {
                let strong = other == channel;
                assert_eq!(
                    value > 160,
                    strong,
                    "{codec:?} on {}: bar {channel} is {colour:?}",
                    node.label()
                );
            }
        }
    }
}

#[test]
fn h264_keeps_its_colours() {
    keeps_colours(VideoCodec::H264, &recording(VideoCodec::H264), 180, 157);
}

#[test]
fn h265_keeps_its_colours() {
    keeps_colours(VideoCodec::H265, &recording(VideoCodec::H265), 180, 157);
}

#[test]
fn av1_keeps_its_colours() {
    keeps_colours(VideoCodec::Av1, &recording(VideoCodec::Av1), 180, 157);
}

#[test]
fn vp9_keeps_its_colours() {
    keeps_colours(VideoCodec::Vp9, &recording(VideoCodec::Vp9), 180, 157);
}

/// NVIDIA tiles a short picture's chroma in shorter blocks than its luma.
#[test]
fn a_short_picture_keeps_its_colours() {
    keeps_colours(VideoCodec::H264, &short_recording(), 128, 105);
}
