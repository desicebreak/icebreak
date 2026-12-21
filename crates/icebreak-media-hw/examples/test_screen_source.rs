//! Shares the test screen as a PipeWire video source, as a compositor
//! shares a screen, until its input closes: a share given its node in
//! `ICEBREAK_SHARE_PIPEWIRE_NODE` takes it without the portal's dialog, as
//! docs/measurements/README.md measures a share.
//!
//! `test_screen_source /dev/dri/renderD129 [1920x1080]` makes the picture
//! on that GPU, in a modifier its Vulkan encoder imports (rows where it has
//! none), and prints the node. `test_screen_source camera yuy2|nv12|i420
//! [1280x720]` films it as a camera instead, which the app lists among its
//! cameras, and prints the camera's id.

use std::io::Read as _;

use anyhow::{Context as _, Result, bail};
use icebreak_media_hw::{
    frame::{
        DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_NV12, DRM_FORMAT_XRGB8888, DRM_FORMAT_YUV420,
        DRM_FORMAT_YUYV,
    },
    linux::{
        RenderNode,
        test_screen::{Producer, TestCamera},
        vulkan,
    },
};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let first = args.next().context("which render node, or camera?")?;
    if first == "camera" {
        let fourcc = match args.next().as_deref() {
            Some("yuy2") | None => DRM_FORMAT_YUYV,
            Some("nv12") => DRM_FORMAT_NV12,
            Some("i420") => DRM_FORMAT_YUV420,
            Some(other) => bail!("{other}: yuy2, nv12 or i420"),
        };
        let camera = TestCamera::start(fourcc, size(args.next(), (1280, 720))?)?;
        println!("{}", camera.id);
        return wait();
    }
    let node = RenderNode::at(first);
    let size = size(args.next(), (1920, 1080))?;
    let modifiers: Vec<u64> = vulkan::probe(&node)
        .map(|encodes| {
            encodes
                .formats
                .into_iter()
                .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
                .flat_map(|(_, modifiers)| modifiers)
                .collect()
        })
        .unwrap_or_default();
    let modifiers = if modifiers.is_empty() {
        vec![DRM_FORMAT_MOD_LINEAR]
    } else {
        modifiers
    };
    let picture = vulkan::TestPicture::sized(&node, &modifiers, size)?;
    let producer = Producer::start(picture.buffer.clone())?;
    println!("{}", producer.node);
    wait()
}

/// `size` as `1920x1080`, or `default`.
fn size(size: Option<String>, default: (u32, u32)) -> Result<(u32, u32)> {
    let Some(size) = size else {
        return Ok(default);
    };
    let (width, height) = size.split_once('x').context("a size such as 1920x1080")?;
    Ok((width.parse()?, height.parse()?))
}

/// Until whoever started it closes its input.
fn wait() -> Result<()> {
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    Ok(())
}
