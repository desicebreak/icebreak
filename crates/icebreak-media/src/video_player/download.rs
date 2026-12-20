use super::*;

/// A file Icebreak is still downloading, perhaps out of order: reading reads
/// only the bytes Icebreak said arrived, and waits for the rest.
pub(super) struct Download {
    pub(super) file: File,
    /// Where the next read starts, as the file's own position is.
    pub(super) at: u64,
    pub(super) progress: Arc<Progress>,
    /// Set when a read should give up: Icebreak stops or moves elsewhere.
    pub(super) interrupt: Arc<AtomicBool>,
}

/// Which bytes of a file are there: sorted, separate, half-open ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ranges(pub(super) Vec<(u64, u64)>);

impl Ranges {
    /// Adds the bytes from `from` up to `to`, joining the ranges they touch.
    pub(crate) fn add(&mut self, from: u64, to: u64) {
        if from >= to {
            return;
        }
        // The first range that ends at or after `from`, and the first that
        // starts after `to`: those between join the new one.
        let first = self.0.partition_point(|&(_, end)| end < from);
        let last = self.0.partition_point(|&(start, _)| start <= to);
        let joined = self.0[first..last]
            .iter()
            .fold((from, to), |(from, to), &(start, end)| {
                (from.min(start), to.max(end))
            });
        self.0.splice(first..last, [joined]);
    }

    /// How many bytes from `at` are there in a row.
    pub(crate) fn run(&self, at: u64) -> u64 {
        let index = self.0.partition_point(|&(_, end)| end <= at);
        match self.0.get(index) {
            Some(&(start, end)) if start <= at => end - at,
            _ => 0,
        }
    }

    /// The first byte from `at` that isn't there, and the next one that is
    /// after it, if any.
    pub(crate) fn gap(&self, at: u64) -> (u64, Option<u64>) {
        let from = at + self.run(at);
        let next = self.0.partition_point(|&(start, _)| start <= from);
        (from, self.0.get(next).map(|&(start, _)| start))
    }
}

/// How a download is going, which Icebreak tells the worker.
#[derive(Default)]
pub struct Progress {
    pub(super) state: Mutex<Arrival>,
    pub(super) arrived: Condvar,
}

#[derive(Default)]
pub(super) struct Arrival {
    pub(super) ranges: Ranges,
    /// The file's size, once known.
    pub(super) size: Option<u64>,
    pub(super) failed: bool,
    /// The byte a read waits for, and the one last reported, so each wait
    /// is reported once.
    pub(super) needed: Option<u64>,
    pub(super) reported: Option<u64>,
}

impl Progress {
    pub(super) fn new(size: Option<u64>) -> Self {
        Self {
            state: Mutex::new(Arrival {
                size,
                ..Arrival::default()
            }),
            arrived: Condvar::new(),
        }
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, Arrival> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn arrived(&self, from: u64, to: u64, size: Option<u64>) {
        let mut state = self.lock();
        state.ranges.add(from, to);
        state.size = state.size.or(size);
        self.arrived.notify_all();
    }

    pub(super) fn downloaded(&self, size: u64) {
        self.arrived(0, size, Some(size));
    }

    pub(super) fn failed(&self) {
        self.lock().failed = true;
        self.arrived.notify_all();
    }

    /// The byte a read waits for, once for each wait. Not one that has
    /// arrived since: the read just hasn't woken yet to take it.
    pub(super) fn needed(&self) -> Option<u64> {
        let mut state = self.lock();
        let needed = state
            .needed
            .filter(|&at| state.reported != Some(at) && state.ranges.run(at) == 0)?;
        state.reported = Some(needed);
        Some(needed)
    }
}

impl Read for Download {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let mut state = self.progress.lock();
        loop {
            let run = state.ranges.run(self.at);
            if run > 0 {
                // A wait that's over is reported again when it comes back.
                state.needed = None;
                state.reported = None;
                drop(state);
                let wanted = buffer.len().min(usize::try_from(run).unwrap_or(usize::MAX));
                let read = self.file.read(&mut buffer[..wanted])?;
                self.at += read as u64;
                return Ok(read);
            }
            if state.size.is_some_and(|size| self.at >= size) {
                return Ok(0);
            }
            if state.failed {
                return Err(std::io::Error::other("the download failed"));
            }
            if self.interrupt.load(Ordering::Relaxed) {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            state.needed = Some(self.at);
            state = self
                .progress
                .arrived
                .wait_timeout(state, Duration::from_millis(20))
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
        }
    }
}

impl Seek for Download {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let to = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self
                .size()
                .ok_or(std::io::ErrorKind::Unsupported)?
                .checked_add_signed(by),
        }
        .ok_or(std::io::ErrorKind::InvalidInput)?;
        self.at = self.file.seek(SeekFrom::Start(to))?;
        Ok(self.at)
    }
}

impl Source for Download {
    fn size(&mut self) -> Option<u64> {
        self.progress.lock().size
    }
}
