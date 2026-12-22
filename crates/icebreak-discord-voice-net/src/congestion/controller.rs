use super::*;

impl Controller {
    pub fn new(cap: u64) -> Self {
        Self {
            target: start(cap),
            cap,
            estimate: None,
            held: None,
            capacity: None,
            repaired: None,
            slices: VecDeque::new(),
            first: None,
            reporters: Vec::new(),
        }
    }

    /// Takes a packet of `bytes` sent `now`, video or a resend.
    pub fn sent(&mut self, now: Instant, bytes: usize) {
        self.forget_sent(now);
        self.first.get_or_insert(now);
        match self.slices.back_mut() {
            Some(slice) if now.duration_since(slice.at) < SLICE => {
                slice.bytes += bytes as u64;
                slice.packets += 1;
            }
            _ => self.slices.push_back(Slice {
                at: now,
                bytes: bytes as u64,
                packets: 1,
            }),
        }
    }

    pub(super) fn forget_sent(&mut self, now: Instant) {
        while self
            .slices
            .front()
            .is_some_and(|slice| now.duration_since(slice.at) >= SENDING)
        {
            self.slices.pop_front();
        }
    }

    /// The bit/s sent over the last [`SENDING`], once the stream has sent
    /// for that long.
    pub fn sending(&self, now: Instant) -> Option<u64> {
        let first = self.first?;
        if now.duration_since(first) < SENDING {
            return None;
        }
        let bytes: u64 = self
            .slices
            .iter()
            .filter(|slice| now.duration_since(slice.at) < SENDING)
            .map(|slice| slice.bytes)
            .sum();
        Some(bytes * 8 * 1000 / SENDING.as_millis() as u64)
    }

    /// The bytes of the packets sent lately, on average.
    pub(super) fn packet_size(&self) -> Option<u64> {
        let (bytes, packets) = self.slices.iter().fold((0, 0), |(bytes, packets), slice| {
            (bytes + slice.bytes, packets + slice.packets)
        });
        (packets > 0).then(|| bytes / packets)
    }

    /// The bit/s the reporters' counts say, the fastest of them: what the
    /// uplink carried then, whichever end of the stream measured it. Each is
    /// measured between that end's reports at least [`RECEIVING`] apart.
    pub fn received(&self) -> Option<u64> {
        self.reporters
            .iter()
            .filter_map(|reporter| reporter.received)
            .max()
    }

    /// The bit/s to send at.
    pub fn target(&self) -> u64 {
        self.target
    }

    /// Starts at `target` bit/s, or at the usual start for 0.
    #[cfg(test)]
    pub(crate) fn start_at(&mut self, target: u64) {
        if target > 0 {
            self.target = target.min(self.cap);
        }
    }

    /// Notes that the path dropped packets: a viewer asked for one again at
    /// `now`.
    pub fn repaired(&mut self, now: Instant) {
        self.repaired = Some(now);
    }

    /// How many hundredths of the target a run of packets may go out at:
    /// [`PACE`], or [`SLOW_PACE`] for [`SETTLED`] after a packet was asked
    /// for again.
    pub fn burst(&self, now: Instant) -> u64 {
        if self
            .repaired
            .is_some_and(|at| now.duration_since(at) < SETTLED)
        {
            SLOW_PACE
        } else {
            PACE
        }
    }

    /// How long a copy of a packet put on the wire is assumed to be on its
    /// way: half the fastest round trip a report measured, so a viewer's
    /// repeat of the request that got it is not answered again. Unknown until
    /// a report has measured one, and then nothing is held back.
    pub fn in_flight(&self) -> Option<Duration> {
        self.baseline().map(|trip| (trip / 2).min(IN_FLIGHT))
    }

    /// The lowest round trip measured lately, among the ends that reported:
    /// the fastest path a report can say is keeping up.
    pub fn baseline(&self) -> Option<Duration> {
        self.reporters
            .iter()
            .flat_map(|reporter| reporter.trips.iter().map(|&(_, trip)| trip))
            .min()
    }

    pub(super) fn limit(&self, now: Instant) -> u64 {
        self.estimate
            .filter(|(_, at)| now.duration_since(*at) < ESTIMATE_LIFE)
            .map_or(self.cap, |(estimate, _)| estimate.min(self.cap))
            .max(FLOOR)
    }

    /// Lowers the target to the limit when it's past it.
    pub(super) fn clamp(&mut self, now: Instant) -> Option<Reason> {
        let limit = self.limit(now);
        (self.target > limit).then(|| {
            self.target = limit;
            Reason::Cap
        })
    }

    /// Takes a new cap, for a new frame size.
    pub fn set_cap(&mut self, cap: u64, now: Instant) -> Option<Reason> {
        self.cap = cap;
        self.clamp(now)
    }

    /// Takes the server's bandwidth estimate (REMB).
    pub fn set_estimate(&mut self, estimate: u64, now: Instant) -> Option<Reason> {
        self.estimate = Some((estimate, now));
        self.clamp(now)
    }

    /// Counts the packets the end that reported received since the report it
    /// counts from, as the highest sequence number grew less the packets lost
    /// meanwhile, at the size of those sent lately, and answers which end's slot
    /// it counted in.
    pub(super) fn count_received(&mut self, now: Instant, reception: &Reception) -> usize {
        let this = Received {
            at: now,
            highest: reception.highest,
            lost: reception.lost,
        };
        let index = self.reporter(reception.reporter, this, now);
        let from = self.reporters[index].counted;
        let elapsed = now.duration_since(from.at);
        if elapsed < RECEIVING {
            return index;
        }
        // A count that hasn't moved past the one it's measured from is a report
        // that came out of order, or one relayed from another end: neither is
        // the next step of this count, and the step read as nothing would say
        // the path carried nothing.
        let step = this.highest.wrapping_sub(from.highest) as i32;
        if step < 0 {
            return index;
        }
        self.reporters[index].counted = this;
        // The count of packets lost is 24 bits, and signed: duplicates can
        // take it down.
        let lost = i64::from(((this.lost.wrapping_sub(from.lost) << 8) as i32) >> 8);
        let arrived = (i64::from(step) - lost).max(0) as u64;
        self.reporters[index].received = self
            .packet_size()
            .map(|size| arrived * size * 8 * 1000 / elapsed.as_millis() as u64)
            .filter(|&received| received <= self.cap * UNLIKELY);
        index
    }

    /// The slot for the end that reported, made for one that hasn't spoken
    /// before and taking the oldest one's when they're all in use: an end that
    /// stopped reporting isn't news about the path now.
    pub(super) fn reporter(&mut self, ssrc: u32, first: Received, now: Instant) -> usize {
        if let Some(index) = self
            .reporters
            .iter()
            .position(|reporter| reporter.ssrc == ssrc)
        {
            return index;
        }
        self.reporters
            .retain(|reporter| now.duration_since(reporter.counted.at) < ESTIMATE_LIFE);
        if self.reporters.len() >= REPORTERS
            && let Some(oldest) = self
                .reporters
                .iter()
                .enumerate()
                .min_by_key(|(_, reporter)| reporter.counted.at)
                .map(|(index, _)| index)
        {
            self.reporters.swap_remove(oldest);
        }
        self.reporters.push(Reporter {
            ssrc,
            counted: first,
            received: None,
            trips: VecDeque::new(),
            queuing: 0,
        });
        self.reporters.len() - 1
    }

    /// Takes a receiver report about the video, received `now`: the round
    /// trip it measured, if it echoed a sender report this end still
    /// knows, and what it says the server received and lost.
    ///
    /// Each end's round trips are its own series, compared with its own lowest:
    /// a viewer whose path is longer than the server's is a slower path, not a
    /// queue building on this uplink, and read against the fastest end it would
    /// look like one and cut the target to the floor.
    pub fn report(
        &mut self,
        now: Instant,
        trip: Option<Duration>,
        reception: &Reception,
    ) -> Option<Reason> {
        self.forget_sent(now);
        let index = self.count_received(now, reception);
        let over = {
            let reporter = &mut self.reporters[index];
            if let Some(trip) = trip {
                reporter.trips.push_back((now, trip));
                while reporter
                    .trips
                    .front()
                    .is_some_and(|&(at, _)| now.duration_since(at) > BASELINE)
                {
                    reporter.trips.pop_front();
                }
            }
            let baseline = reporter.trips.iter().map(|&(_, trip)| trip).min();
            let over = trip.zip(baseline).map(|(trip, baseline)| trip - baseline);
            if over.is_some_and(|over| over > QUEUING) {
                reporter.queuing += 1;
            } else if trip.is_some() {
                reporter.queuing = 0;
            }
            over
        };
        let queuing = self.reporters[index].queuing;
        let fraction_lost = reception.fraction_lost;
        let drop = if fraction_lost > LOSSY {
            Some(Reason::Loss)
        } else if queuing >= QUEUING_REPORTS {
            Some(Reason::Queuing)
        } else {
            None
        };
        if let Some(reason) = drop {
            self.reporters[index].queuing = 0;
            self.held = Some(now + HOLD);
            // Loss with the round trip still short is a burst that ran over a
            // buffer on the way, not an uplink that's full: what arrived says
            // little about what it carries. Cut by half the share lost, as
            // libwebrtc does, once more for each report that still says so, and
            // climb back to where it was.
            let burst = reason == Reason::Loss && over.is_some_and(|over| over <= NEAR);
            // Below what the uplink carried, which is what the server got
            // while the queue built, however much more went out: a picture
            // that turned busy at once sends far past it.
            let carried = self
                .received()
                .or_else(|| self.sending(now))
                .map_or(self.target, |carried| carried.min(self.target));
            let backed_off = carried * BACK_OFF / 100;
            let (capacity, lower) = if burst {
                let kept = self.target * (512 - u64::from(fraction_lost)) / 512;
                (self.target, kept.max(backed_off))
            } else {
                (carried, backed_off)
            };
            self.capacity = Some(capacity);
            let lower = lower.max(FLOOR);
            return (lower < self.target).then(|| {
                self.target = lower;
                reason
            });
        }
        // Rising only on a round trip measured: without one, sending more
        // could fill the queue unseen.
        let held = self.held.is_some_and(|until| now < until);
        if held || fraction_lost > SOME_LOSS || !over.is_some_and(|over| over <= NEAR) {
            return None;
        }
        // Only a rate the encoder came near was tried on the uplink.
        let sending = self.sending(now)?;
        if self
            .capacity
            .is_some_and(|capacity| self.target > capacity * PAST_CAPACITY / 100)
        {
            self.capacity = None;
        }
        let step = match self.capacity {
            Some(capacity) if self.target >= capacity * NEAR_CAPACITY / 100 => capacity / 100,
            _ => self.target * RAMP / 100,
        };
        let higher = (self.target + step)
            .min(self.limit(now))
            .min(sending * HEADROOM / 100);
        (higher > self.target).then(|| {
            self.target = higher;
            Reason::Ramp
        })
    }
}
