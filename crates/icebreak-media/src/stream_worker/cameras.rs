//! The camera worker's side of [`Job::Cameras`]: a call's cameras decoded on
//! the GPU the window draws on, a decoder for each on one VA-API display,
//! and each picture sent to the window as the stream of its sender's user
//! id. See docs/client/video.md.

use std::{
    collections::{HashMap, hash_map::Entry},
    io::Read,
};

use icebreak_discord_voice_net::{call_video::VideoFrame, rtp::Orientation};
use icebreak_media_hw::linux::{FrameSender, RenderNode};

use super::{
    camera_wire::{self, Told},
    gpu_watch::{Decoding, Gpu},
    *,
};

/// Says what `target`'s GPU decodes, then decodes the frames `input`
/// brings until it says stop or ends.
pub(super) fn decode(
    input: &mut dyn Read,
    target: &GpuTarget,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let sender = FrameSender::from_env().context("the window handed the worker no GPU socket")?;
    let node = RenderNode::at(&target.node);
    let mut cameras = Cameras::new(Gpu::new(node, &target.importable), sender);
    report(Report::Decodes(cameras.decodes()));
    let mut frame = VideoFrame {
        user: 0,
        codec: Codec::H264,
        data: Vec::new(),
        keyframe: false,
        orientation: Orientation::default(),
    };
    loop {
        match camera_wire::read_into(input, &mut frame)? {
            Told::Stop => return Ok(()),
            Told::Forget(user) => cameras.forget(user)?,
            Told::Frame => cameras.decode(&frame, report),
        }
    }
}

struct Cameras {
    /// None where the GPU decodes nothing the window shows.
    gpu: Option<Gpu>,
    sender: FrameSender,
    /// Each camera's decoder, by its sender's user id.
    decoding: HashMap<u64, Decoding>,
}

impl Cameras {
    fn new(gpu: Option<Gpu>, sender: FrameSender) -> Self {
        Self {
            gpu,
            sender,
            decoding: HashMap::new(),
        }
    }

    /// What the GPU decodes, most wanted first.
    fn decodes(&self) -> Vec<Codec> {
        self.gpu.as_ref().map(Gpu::decodes).unwrap_or_default()
    }

    /// Decodes `frame`, sending its picture while the window takes its
    /// camera's. A camera's decoder starts from a keyframe, and again from
    /// the next after an error.
    fn decode(&mut self, frame: &VideoFrame, report: &mut dyn FnMut(Report)) {
        let Some(gpu) = self.gpu.as_mut().filter(|gpu| gpu.takes(frame.codec)) else {
            return;
        };
        let camera = match self.decoding.entry(frame.user) {
            Entry::Occupied(camera) => camera.into_mut(),
            Entry::Vacant(_) if !frame.keyframe => return,
            Entry::Vacant(vacant) => vacant.insert(Decoding::new(frame.user)),
        };
        let show = !self.sender.unseen_in(frame.user);
        let decoded = camera.decode(
            gpu,
            &mut self.sender,
            frame.codec,
            &frame.data,
            frame.orientation,
            show,
        );
        if let Err(error) = decoded {
            let error = format!("{error:#}");
            tracing::debug!(error, user = frame.user, "a camera's frame didn't decode");
            self.decoding.remove(&frame.user);
            // A window that can't import this GPU's pictures shows none of
            // them: nothing decodes from now on.
            if gpu.decodes().is_empty() {
                report(Report::Decodes(Vec::new()));
            }
        }
    }

    /// Lets `user`'s decoder go, and the window its buffers.
    fn forget(&mut self, user: u64) -> Result<()> {
        match self.decoding.remove(&user) {
            Some(mut camera) => camera.forget_all(&mut self.sender),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;
