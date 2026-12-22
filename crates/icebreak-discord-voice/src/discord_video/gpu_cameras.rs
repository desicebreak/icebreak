//! Everyone else's cameras on Linux: decoded on the GPU the window draws on,
//! in a worker of their own ([`CameraWorker`]) that runs while any camera
//! shows. Each frame of a camera in sight goes to it, and its pictures reach
//! the window as DMA-BUFs, which the camera's feed takes. VP8, where the GPU
//! has no decoder for it, decodes on the CPU into the feed's pixels. A camera
//! in a codec nothing here decodes says so on its feed.

use icebreak_media::stream_worker::{CameraWorker, known_gpu_decodes};

use super::{cpu_cameras::Decoders, *};

/// How long the worker stays once no camera shows, so that a tile that
/// leaves sight and comes back doesn't start it again.
const IDLE: Duration = Duration::from_secs(2);
/// How long after a worker fails before another is started.
const RETRY: Duration = Duration::from_secs(5);

/// Decodes each shown camera's frames until the call ends.
pub(super) fn decode(frames: &Receiver<VideoFrame>, feeds: &Mutex<HashMap<u64, Feed>>) {
    let mut cameras = Cameras::default();
    let mut pruned = Instant::now();
    loop {
        match frames.recv_timeout(PRUNE) {
            Ok(frame) => cameras.decode(&frame, feeds),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if pruned.elapsed() >= PRUNE {
            pruned = Instant::now();
            cameras.prune(feeds);
        }
    }
    cameras.stop();
}

#[derive(Default)]
struct Cameras {
    worker: Option<CameraWorker>,
    /// The cameras whose frames go to the worker, with the feed that takes
    /// its pictures of each.
    sent: HashMap<u64, Feed>,
    software: Decoders,
    /// Since when no camera has gone to the worker.
    idle: Option<Instant>,
    /// When a worker last failed.
    failed: Option<Instant>,
}

impl Cameras {
    fn decode(&mut self, frame: &VideoFrame, feeds: &Mutex<HashMap<u64, Feed>>) {
        let feed = lock(feeds)
            .get(&frame.user)
            .filter(|feed| feed.shown_at().is_some())
            .cloned();
        let Some(feed) = feed else {
            // What it misses out of sight would leave its pictures broken:
            // back in sight, it starts from a keyframe.
            self.software.forget(frame.user);
            self.leave_gpu(frame.user);
            return;
        };
        if self.on_gpu(frame.codec) {
            self.software.forget(frame.user);
            self.gpu(frame, feed);
            return;
        }
        self.leave_gpu(frame.user);
        let software = frame.codec == Codec::Vp8;
        feed.set_undecodable(!software);
        if software {
            self.software.decode(frame, feed);
        } else {
            self.software.forget(frame.user);
        }
    }

    /// Whether the GPU decodes `codec`, as the worker says, or as one said
    /// before.
    fn on_gpu(&mut self, codec: Codec) -> bool {
        self.check_worker();
        match self.worker.as_mut() {
            Some(worker) => worker.decodes().contains(&codec),
            None => known_gpu_decodes().is_some_and(|decodes| decodes.contains(&codec)),
        }
    }

    /// Sends `frame` to the worker, starting it from a keyframe. A camera
    /// starts in the worker from a keyframe too, its feed taking the
    /// worker's pictures of it.
    fn gpu(&mut self, frame: &VideoFrame, feed: Feed) {
        let started = self.sent.get(&frame.user) == Some(&feed);
        if !started && !frame.keyframe {
            return;
        }
        let Some(worker) = running(&mut self.worker, self.failed) else {
            // Nothing decodes it until a worker starts.
            if self.failed.is_none_or(|failed| failed.elapsed() >= RETRY) {
                self.failed = Some(Instant::now());
            }
            feed.set_undecodable(true);
            return;
        };
        feed.set_undecodable(false);
        self.idle = None;
        if !started {
            match worker.pictures(frame.user) {
                Ok(pictures) => feed.set_gpu_frames(Some(pictures)),
                Err(error) => {
                    tracing::warn!(error = format!("{error:#}"), "no camera pictures");
                    return;
                }
            }
            self.sent.insert(frame.user, feed);
        }
        if let Err(error) = worker.decode(frame) {
            tracing::warn!(error = format!("{error:#}"), "the camera worker stopped");
            self.failed = Some(Instant::now());
            self.stop();
        }
    }

    /// Takes `user`'s camera from the worker, if it's there.
    fn leave_gpu(&mut self, user: u64) {
        let Some(feed) = self.sent.remove(&user) else {
            return;
        };
        feed.set_gpu_frames(None);
        if let Some(worker) = self.worker.as_mut()
            && worker.forget(user).is_err()
        {
            self.stop();
        }
    }

    /// Lets go of a worker that ended, as when it crashed.
    fn check_worker(&mut self) {
        if self.worker.as_mut().is_some_and(CameraWorker::ended) {
            self.failed = Some(Instant::now());
            self.stop();
        }
    }

    /// Lets the cameras gone from sight go, and stops the worker once none
    /// has shown for [`IDLE`], which frees its memory.
    fn prune(&mut self, feeds: &Mutex<HashMap<u64, Feed>>) {
        self.check_worker();
        let gone: Vec<u64> = {
            let feeds = lock(feeds);
            self.software.prune(&feeds);
            self.sent
                .iter()
                .filter(|&(user, sent)| feeds.get(user) != Some(sent) || sent.shown_at().is_none())
                .map(|(&user, _)| user)
                .collect()
        };
        for user in gone {
            self.leave_gpu(user);
        }
        if self.worker.is_none() || !self.sent.is_empty() {
            self.idle = None;
        } else if self.idle.get_or_insert_with(Instant::now).elapsed() >= IDLE {
            self.stop();
        }
    }

    fn stop(&mut self) {
        self.worker = None;
        self.idle = None;
        for (_, feed) in self.sent.drain() {
            feed.set_gpu_frames(None);
        }
    }
}

/// The running worker, started if there's none and the last one to fail did
/// so a while ago.
fn running(
    worker: &mut Option<CameraWorker>,
    failed: Option<Instant>,
) -> Option<&mut CameraWorker> {
    let resting = failed.is_some_and(|failed| failed.elapsed() < RETRY);
    if worker.is_none() && !resting {
        match CameraWorker::start() {
            Ok(started) => *worker = started,
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "could not decode cameras");
            }
        }
    }
    worker.as_mut()
}
