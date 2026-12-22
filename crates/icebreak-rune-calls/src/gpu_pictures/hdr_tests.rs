//! Pictures as the window shows them, HDR, 10-bit and 8-bit: recordings of
//! known codes, decoded on each GPU and drawn by Rune, read back and
//! compared with the tone map worked out here. An HDR picture is tone mapped
//! as Icebreak's share tone maps an HDR screen, so both look alike.
//!
//! Like the colour tests, they pass quietly where no GPU decodes them.

use icebreak_media_hw::{
    Direction, GpuFrame, HwDecoder, VideoCodec,
    color::Color,
    fixtures::{ten_bit_recording, units},
    frame::{DRM_FORMAT_XRGB2101010, DmabufFrame, Hold, Orientation},
    linux::{render_nodes, test_screen, vaapi::VaapiDecoder, vulkan},
};
use icebreak_rune_kit::ui::call_video::GpuStream;

use super::colour_tests::{at, device, draw, vendor};
use super::show;

/// The peak the fixtures and the share's picture say, or are taken to have.
const PEAK: f64 = 1000.0;

/// The PQ recordings' columns as 10-bit Y, Cb and Cr: black, greys of 10,
/// 100, 203, 500 and 1000 cd/m², BT.2020's red at 203 and green at 100.
const PQ_PATCHES: [[u16; 3]; 8] = [
    [64, 512, 512],
    [327, 512, 512],
    [509, 512, 512],
    [573, 512, 512],
    [657, 512, 512],
    [723, 512, 512],
    [198, 439, 772],
    [366, 348, 303],
];
/// The HLG recording's: greys of 0, 25, 50, 75 and 100 % signal, BT.2020's
/// red at 75 %, green at 50 % and blue at 75 %.
const HLG_PATCHES: [[u16; 3]; 8] = [
    [64, 512, 512],
    [283, 512, 512],
    [502, 512, 512],
    [721, 512, 512],
    [940, 512, 512],
    [237, 418, 848],
    [361, 351, 306],
    [103, 848, 485],
];

/// The 8-bit recording's, at 10 bits: greys of 16, 35, 60, 126, 180 and 235,
/// then sRGB's red and green in BT.601's matrix.
const SDR_PATCHES: [[u16; 3]; 8] = [
    [64, 512, 512],
    [140, 512, 512],
    [240, 512, 512],
    [504, 512, 512],
    [720, 512, 512],
    [940, 512, 512],
    [324, 360, 960],
    [580, 216, 136],
];

#[derive(Clone, Copy, PartialEq)]
enum Curve {
    Pq,
    Hlg,
    /// SDR, of the matrix with these luma weights.
    Sdr(f64, f64),
}

/// BT.601's and BT.709's luma weights.
const BT601: Curve = Curve::Sdr(0.299, 0.114);
const BT709: Curve = Curve::Sdr(0.2126, 0.0722);

/// The signal, 0 to 1, of a video-range Y, Cb and Cr of the matrix whose
/// luma weights are `kr` and `kb`.
fn rgb([y, cb, cr]: [u16; 3], (kr, kb): (f64, f64)) -> [f64; 3] {
    let y = (f64::from(y) - 64.0) / 876.0;
    let [cb, cr] = [cb, cr].map(|c| (f64::from(c) - 512.0) / 896.0);
    let r = y + 2.0 * (1.0 - kr) * cr;
    let b = y + 2.0 * (1.0 - kb) * cb;
    let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
    [r, g, b].map(|value| value.clamp(0.0, 1.0))
}

/// Linear light of a PQ signal, SDR white (203 cd/m²) being 1.
fn pq(signal: [f64; 3]) -> [f64; 3] {
    signal.map(|code| {
        let p = code.powf(1.0 / 78.84375);
        let over = (p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p);
        over.powf(1.0 / 0.1593017578125) * 10_000.0 / 203.0
    })
}

/// Linear light of an HLG signal on a 1000 cd/m² screen (ITU-R BT.2100),
/// its 75 % white being 1.
fn hlg(signal: [f64; 3]) -> [f64; 3] {
    let (a, b, c) = (0.17883277f64, 0.28466892, 0.55991073);
    let scene = signal.map(|x| {
        if x <= 0.5 {
            x * x / 3.0
        } else {
            (((x - c) / a).exp() + b) / 12.0
        }
    });
    let luma = 0.2627 * scene[0] + 0.6780 * scene[1] + 0.0593 * scene[2];
    let white = (((0.75 - c) / a).exp() + b) / 12.0;
    scene.map(|light| light * luma.powf(0.2) / white.powf(1.2))
}

/// The 8-bit sRGB the window should draw of light in BT.2020's primaries:
/// in BT.709's, with what is brighter than 0.9 of SDR white rolled off so
/// that the peak lands on white.
fn tone_mapped([r, g, b]: [f64; 3]) -> [f64; 3] {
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
        let top = ((PEAK / 203.0 - knee) / (1.0 - knee)).max(1.0);
        let mapped = knee + (1.0 - knee) * above * (1.0 + above / (top * top)) / (1.0 + above);
        mapped.min(1.0) / brightest
    };
    narrow.map(|light| srgb(light * scale))
}

fn srgb(light: f64) -> f64 {
    let light = light.clamp(0.0, 1.0);
    255.0
        * if light <= 0.003_130_8 {
            light * 12.92
        } else {
            1.055 * light.powf(1.0 / 2.4) - 0.055
        }
}

/// What a patch of a `curve` recording should be drawn as.
fn expected(patch: [u16; 3], curve: Curve) -> [f64; 3] {
    match curve {
        Curve::Pq => tone_mapped(pq(rgb(patch, (0.2627, 0.0593)))),
        Curve::Hlg => tone_mapped(hlg(rgb(patch, (0.2627, 0.0593)))),
        // The numbers are the screen's own, drawn as they are.
        Curve::Sdr(kr, kb) => rgb(patch, (kr, kb)).map(|code| 255.0 * code),
    }
}

/// Checks the middle of each column of `pixels`, 320 by `height` RGBA.
fn check(pixels: &[u8], height: u32, wanted: [[f64; 3]; 8], label: &str) {
    for (column, wanted) in (0u32..).zip(wanted) {
        let shown = at(pixels, 20 + 40 * column, height / 2);
        eprintln!("{label}, column {column}: {shown:?}");
        for (shown, wanted) in shown.into_iter().zip(wanted) {
            assert!(
                (f64::from(shown) - wanted).abs() <= 2.0,
                "{label}, column {column}: {shown}, not {wanted:.1}"
            );
        }
    }
}

/// Decodes the recording `name` on each GPU that decodes it,
/// shows each picture, and checks the last one as drawn.
fn shows(codec: VideoCodec, name: &str, patches: [[u16; 3]; 8], curve: Curve) {
    let file = ten_bit_recording(name);
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        let Some(driver) = node.va_driver() else {
            continue;
        };
        if named.as_deref().is_some_and(|named| named != driver) {
            continue;
        }
        let probed = icebreak_media_hw::probe(&node, &[]);
        let decodes = if curve == BT601 {
            probed.has(codec, Direction::Decode)
        } else {
            probed.ten_bit.contains(&codec)
        };
        if !decodes {
            eprintln!("{}: doesn't decode {name}", node.label());
            continue;
        }
        let Some((device, queue)) = vendor(driver).and_then(device) else {
            eprintln!("{}: no Vulkan device", node.label());
            continue;
        };
        let mut decoder = VaapiDecoder::new(&node, codec, &[]).unwrap();
        let mut stream = GpuStream::default();
        for unit in units(codec, &file) {
            let decoded = decoder.decode(unit, Orientation::default()).unwrap();
            if let Some(decoded) = decoded {
                let GpuFrame::Dmabuf(frame) = decoded.frame else {
                    panic!("VA-API gave a picture that is not a DMA-BUF");
                };
                assert!(show(frame, &mut stream), "{name} on {}", node.label());
            }
        }
        let pixels = draw(&device, &queue, &stream, 180);
        let wanted = patches.map(|patch| expected(patch, curve));
        check(&pixels, 180, wanted, &format!("{} {name}", node.label()));
    }
}

#[test]
fn tone_maps_a_pq_stream() {
    shows(
        VideoCodec::H265,
        "stream-h265-pq.h265",
        PQ_PATCHES,
        Curve::Pq,
    );
}

#[test]
fn tone_maps_an_hlg_stream() {
    shows(
        VideoCodec::H265,
        "stream-h265-hlg.h265",
        HLG_PATCHES,
        Curve::Hlg,
    );
}

#[test]
fn tone_maps_an_av1_stream() {
    shows(VideoCodec::Av1, "stream-av1-pq.obu", PQ_PATCHES, Curve::Pq);
}

#[test]
fn draws_ten_bit_sdr_as_it_is() {
    shows(VideoCodec::Vp9, "stream-vp9-10bit.ivf", PQ_PATCHES, BT709);
}

/// A shared screen's greys and colours reach the viewer as they were: no
/// lighter blacks from video's curve, no shifted hues from BT.709's matrix.
#[test]
fn draws_an_8_bit_stream_as_it_is() {
    shows(
        VideoCodec::H264,
        "stream-h264-greys.h264",
        SDR_PATCHES,
        BT601,
    );
}

/// The numbers the tone map is meant to give: black stays black, SDR
/// content stays, SDR white stays near white and the peak is white.
#[test]
fn the_tone_map_keeps_sdr_content() {
    let greys: Vec<_> = PQ_PATCHES[..6]
        .iter()
        .map(|&patch| expected(patch, Curve::Pq)[0].round())
        .collect();
    assert_eq!(greys, [0.0, 63.0, 186.0, 249.0, 254.0, 255.0]);
}

/// The share's preview of an HDR screen: the captured 10-bit RGB itself,
/// which the window tone maps as it does a stream.
#[test]
fn tone_maps_a_shared_hdr_screen() {
    // The PQ recordings' columns as the screen's RGB codes.
    let codes = PQ_PATCHES
        .map(|patch| rgb(patch, (0.2627, 0.0593)).map(|value| (value * 1023.0).round() as u32));
    let texel = move |x: u32, _: u32| {
        let [r, g, b] = codes[(x * 8 / test_screen::WIDTH) as usize];
        ((3 << 30) | (r << 20) | (g << 10) | b).to_le_bytes()
    };
    let (width, height) = (test_screen::WIDTH, test_screen::HEIGHT);
    assert_eq!(width, 320);
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        let Some(driver) = node.va_driver() else {
            continue;
        };
        if named.as_deref().is_some_and(|named| named != driver) {
            continue;
        }
        let Some((device, queue)) = vendor(driver).and_then(device) else {
            continue;
        };
        // A modifier the screen can be captured in: one the share's encoder
        // and the window both take.
        let Ok(encodes) = vulkan::probe(&node) else {
            eprintln!("{}: no Vulkan share", node.label());
            continue;
        };
        let window = rune::native_surface::linux::import_formats_for_device(&device);
        let modifiers: Vec<u64> = encodes
            .formats
            .into_iter()
            .filter(|&(fourcc, _)| fourcc == DRM_FORMAT_XRGB2101010)
            .flat_map(|(_, modifiers)| modifiers)
            .filter(|&modifier| window.contains(&(DRM_FORMAT_XRGB2101010, modifier)))
            .collect();
        if modifiers.is_empty() {
            eprintln!("{}: no 10-bit screen format", node.label());
            continue;
        }
        let kind = (DRM_FORMAT_XRGB2101010, Color::pq(Some(1000)));
        let picture =
            match vulkan::TestPicture::filled(&node, &modifiers, (width, height), kind, &texel) {
                Ok(picture) => picture,
                Err(error) => {
                    eprintln!("{}: no 10-bit picture: {error:#}", node.label());
                    continue;
                }
            };
        let frame = DmabufFrame {
            buffer: picture.buffer.clone(),
            orientation: Orientation::default(),
            hold: Hold::none(),
        };
        let mut stream = GpuStream::default();
        assert!(show(frame, &mut stream), "the share on {}", node.label());
        let pixels = draw(&device, &queue, &stream, height);
        let wanted = PQ_PATCHES.map(|patch| expected(patch, Curve::Pq));
        check(&pixels, height, wanted, &format!("{} share", node.label()));
    }
}
