//! Shares the test screen as a PipeWire video source, as a compositor
//! shares a screen, until its input closes: a share given its node in
//! `ICEBREAK_SHARE_PIPEWIRE_NODE` takes it without the portal's dialog, as
//! docs/measurements/README.md measures a share.
//!
//! `test_screen_source /dev/dri/renderD129 [1920x1080]` makes the picture
//! on that GPU, in a modifier its Vulkan encoder imports (rows where it has
//! none), and prints the node.

use std::io::Read as _;

use anyhow::{Context as _, Result};
use icebreak_media_hw::{
    frame::{DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XRGB8888},
    linux::{RenderNode, test_screen::Producer, vulkan},
};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let node = RenderNode::at(args.next().context("which render node?")?);
    let size = match args.next() {
        Some(size) => {
            let (width, height) = size.split_once('x').context("a size such as 1920x1080")?;
            (width.parse()?, height.parse()?)
        }
        None => (1920, 1080),
    };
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
    // Until whoever started it closes its input.
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    Ok(())
}
