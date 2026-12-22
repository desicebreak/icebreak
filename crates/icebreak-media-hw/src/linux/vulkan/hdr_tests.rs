//! The convert pass on each GPU over a 10-bit picture of known PQ values:
//! the NV12 it writes, read back and compared with the tone map worked out
//! here. It needs no video encoder, so it runs on every GPU.

use std::sync::Arc;

use vulkanalia::{prelude::v1_3::*, vk};

use super::{
    context::{Context, Want},
    convert::{Converter, Output, Sampled},
    encoder::{begin, submit},
    formats::capture_formats,
    import::Importer,
    memory::buffer,
    record::{barriers, source},
    *,
};
use crate::{
    color::Color,
    frame::DRM_FORMAT_XRGB2101010,
    linux::{
        nodes::render_nodes,
        test_screen::{HEIGHT, WIDTH},
    },
};

/// The peak the tests' HDR screen says it has, in cd/m².
pub(crate) const PEAK: u16 = 1000;

/// SMPTE ST 2084's 10-bit code for `nits`.
fn pq(nits: f64) -> u32 {
    let (m1, m2) = (0.1593017578125, 78.84375);
    let (c1, c2, c3) = (0.8359375, 18.8515625, 18.6875);
    let power = (nits / 10_000.0f64).powf(m1);
    let code = ((c1 + c2 * power) / (1.0 + c3 * power)).powf(m2);
    (code * 1023.0).round() as u32
}

/// The picture's patches, side by side: a name, and each one's 10-bit red,
/// green and blue.
pub(crate) fn patches() -> [(&'static str, [u32; 3]); 8] {
    let grey = |nits| [pq(nits); 3];
    [
        ("black", [0; 3]),
        ("10 cd/m2", grey(10.0)),
        ("100 cd/m2", grey(100.0)),
        ("SDR white, 203 cd/m2", grey(203.0)),
        ("500 cd/m2", grey(500.0)),
        ("peak, 1000 cd/m2", grey(1000.0)),
        ("BT.2020 red at 203", [pq(203.0), 0, 0]),
        ("BT.2020 green at 100", [0, pq(100.0), 0]),
    ]
}

/// The pixel at `x` of the picture as XRGB2101010's four bytes.
pub(crate) fn texel(x: u32, _: u32) -> [u8; 4] {
    let patches = patches();
    let [r, g, b] = patches[(x * patches.len() as u32 / WIDTH) as usize].1;
    ((3 << 30) | (r << 20) | (g << 10) | b).to_le_bytes()
}

/// The middle of patch `index`, on an even row.
pub(crate) fn middle(index: usize) -> (u32, u32) {
    let across = WIDTH / patches().len() as u32;
    (index as u32 * across + across / 2, HEIGHT / 2)
}

/// The Y, U and V, in BT.601 of video's range, of a patch: tone mapped
/// from PQ for an HDR picture, or its codes as they are.
pub(crate) fn expected(codes: [u32; 3], hdr: bool) -> [f64; 3] {
    let code = codes.map(|code| f64::from(code) / 1023.0);
    let [r, g, b] = if hdr { tone_mapped(code) } else { code };
    [
        16.0 + 65.481 * r + 128.553 * g + 24.966 * b,
        128.0 - 37.797 * r - 74.203 * g + 112.0 * b,
        128.0 + 112.0 * r - 93.786 * g - 18.214 * b,
    ]
}

fn tone_mapped(code: [f64; 3]) -> [f64; 3] {
    let light = code.map(|code| {
        let p = code.powf(1.0 / 78.84375);
        let over = (p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p);
        over.powf(1.0 / 0.1593017578125) * 10_000.0 / 203.0
    });
    let [r, g, b] = light;
    let narrow = [
        1.660491 * r - 0.587641 * g - 0.072850 * b,
        -0.124550 * r + 1.132900 * g - 0.008349 * b,
        -0.018151 * r - 0.100579 * g + 1.118730 * b,
    ]
    .map(|light| light.max(0.0));
    let brightest = narrow.into_iter().fold(0.0, f64::max);
    let knee = 0.9;
    let scale = if brightest <= knee {
        1.0
    } else {
        let above = (brightest - knee) / (1.0 - knee);
        let top = ((f64::from(PEAK) / 203.0 - knee) / (1.0 - knee)).max(1.0);
        let mapped = knee + (1.0 - knee) * above * (1.0 + above / (top * top)) / (1.0 + above);
        mapped.min(1.0) / brightest
    };
    narrow.map(|light| {
        let light = light * scale;
        if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// The NV12 the pass makes of `picture`, at its own size.
fn converted(context: &Arc<Context>, picture: &TestPicture) -> Result<Vec<u8>> {
    let converter = Converter::new(context.clone())?;
    let mut importer = Importer::new(context.clone());
    let imported = importer.get(&picture.buffer)?;
    let sampled = Sampled::rgb(imported.view, imported.tone);
    let size = (WIDTH, HEIGHT);
    let bytes = u64::from(WIDTH * HEIGHT) * 3 / 2;
    let device = &context.device;
    // SAFETY: each object is made as the spec gives it, the work is waited
    // for before the buffer is read, and all are destroyed after.
    unsafe {
        let out = buffer(
            context,
            bytes,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            None,
        )?;
        let pool = device.create_command_pool(
            &vk::CommandPoolCreateInfo::builder().queue_family_index(context.compute_family),
            None,
        )?;
        let command = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::builder()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        let done = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
        begin(context, command)?;
        barriers(
            context,
            command,
            &[source(context, imported.image, true)],
            &[],
        );
        converter.record(command, sampled, out.buffer, Output::Nv12, size, size)?;
        device.end_command_buffer(command)?;
        submit(context, context.compute_queue, command, None, None, done)?;
        device.wait_for_fences(&[done], true, u64::MAX)?;
        let nv12 = std::slice::from_raw_parts(out.mapped, bytes as usize).to_vec();
        device.destroy_fence(done, None);
        device.destroy_command_pool(pool, None);
        out.destroy(device);
        Ok(nv12)
    }
}

/// Black stays black and SDR white stays near white: the numbers the tone
/// map is meant to give, apart from the working above.
#[test]
fn the_tone_map_keeps_sdr_content() {
    let luma: Vec<_> = patches()
        .iter()
        .map(|&(_, codes)| expected(codes, true)[0].round())
        .collect();
    assert_eq!(luma[..6], [16.0, 70.0, 176.0, 230.0, 235.0, 235.0]);
}

#[test]
fn tone_maps_a_pq_picture_on_each_gpu() {
    for node in &render_nodes() {
        let context = match Context::open(node, Want::Pictures) {
            Ok(context) => context,
            Err(error) => {
                eprintln!("{}: no Vulkan device: {error:#}", node.label());
                continue;
            }
        };
        let modifiers = capture_formats(&context.vulkan.instance, context.physical)
            .into_iter()
            .find(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB2101010)
            .map(|(_, modifiers)| modifiers)
            .unwrap_or_else(|| panic!("{} imports no XRGB2101010", node.label()));
        for (color, hdr) in [(Color::pq(Some(PEAK)), true), (Color::SRGB, false)] {
            let kind = (DRM_FORMAT_XRGB2101010, color);
            let picture =
                TestPicture::filled(node, &modifiers, (WIDTH, HEIGHT), kind, &texel).unwrap();
            let nv12 = converted(&context, &picture).unwrap();
            for (index, (name, codes)) in patches().into_iter().enumerate() {
                let (x, y) = middle(index);
                let luma = nv12[(y * WIDTH + x) as usize];
                let chroma = (WIDTH * HEIGHT + y / 2 * WIDTH + (x & !1)) as usize;
                let shown = [luma, nv12[chroma], nv12[chroma + 1]];
                let wanted = expected(codes, hdr);
                let label = if hdr { "PQ" } else { "SDR 10-bit" };
                eprintln!(
                    "{}, {label}, {name}: codes {codes:?} -> YUV {shown:?}",
                    node.label()
                );
                for (shown, wanted) in shown.into_iter().zip(wanted) {
                    assert!(
                        (f64::from(shown) - wanted).abs() <= 1.0,
                        "{}, {label}, {name}: {shown}, not {wanted:.1}",
                        node.label()
                    );
                }
            }
        }
    }
}
