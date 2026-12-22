use super::*;

const CAP: u64 = 9_000_000;
/// The bytes of each packet the tests send.
const PACKET: u64 = 1200;

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

/// A stream on an uplink: what it sends, what the server gets of it,
/// and the reports the server sends back.
struct Uplink {
    controller: Controller,
    at: Instant,
    /// Bytes owed to the next packet, so a rate that isn't a whole
    /// number of packets a step still adds up.
    owed: u64,
    /// The server's count: the highest sequence number and packets
    /// lost so far.
    highest: u32,
    lost: u32,
}

impl Uplink {
    fn new(cap: u64) -> Self {
        Self {
            controller: Controller::new(cap),
            at: Instant::now(),
            owed: 0,
            highest: 0,
            lost: 0,
        }
    }

    fn target(&self) -> u64 {
        self.controller.target()
    }

    /// Sends `bits` a second for `time`, in 10 ms steps, of which the
    /// server gets `carried` a second; the rest is still queued.
    fn send(&mut self, time: Duration, bits: u64, carried: u64) {
        for _ in 0..time.as_millis() / 10 {
            self.at += ms(10);
            self.owed += bits / 800;
            while self.owed >= PACKET {
                self.owed -= PACKET;
                self.controller.sent(self.at, PACKET as usize);
            }
        }
        let arrived = carried * time.as_millis() as u64 / 1000 / 8 / PACKET;
        self.highest = self.highest.wrapping_add(arrived as u32);
    }

    /// The report the server sends, with `trip` and `lost` packets out
    /// of 256 lost since the last.
    fn report(&mut self, trip: Option<Duration>, lost: u8) -> Option<Reason> {
        let reception = Reception {
            fraction_lost: lost,
            highest: self.highest,
            lost: self.lost,
            ..Reception::default()
        };
        self.controller.report(self.at, trip, &reception)
    }

    /// Seconds of sending `bits` a second, all carried, each followed
    /// by a report with `trip` and `lost`.
    fn seconds(
        &mut self,
        count: usize,
        bits: u64,
        trip: Option<Duration>,
        lost: u8,
    ) -> Vec<Option<Reason>> {
        (0..count)
            .map(|_| {
                self.send(Duration::from_secs(1), bits, bits);
                self.report(trip, lost)
            })
            .collect()
    }

    /// Seconds of sending at the target, as a busy picture does.
    fn busy(&mut self, count: usize, trip: Option<Duration>, lost: u8) -> Vec<Option<Reason>> {
        (0..count)
            .map(|_| {
                let target = self.target();
                self.seconds(1, target, trip, lost)[0]
            })
            .collect()
    }
}

/// Whether `rate` is within a hundredth of `wanted`, as packets of
/// [`PACKET`] measure it.
fn near(rate: u64, wanted: u64) -> bool {
    rate.abs_diff(wanted) <= wanted / 100
}

#[test]
fn starts_below_the_cap() {
    assert_eq!(Controller::new(CAP).target(), 2_500_000);
    assert_eq!(Controller::new(3_500_000).target(), 2_500_000);
    assert_eq!(
        Controller::new(1_000_000).target(),
        1_000_000,
        "never past it"
    );
    assert_eq!(Controller::new(100_000).target(), FLOOR);
}

#[test]
fn ramps_up_to_the_cap_while_the_round_trip_stays_short() {
    let mut uplink = Uplink::new(CAP);
    let said = uplink.busy(3, Some(ms(40)), 0);
    assert!(
        said.iter().all(|&said| said == Some(Reason::Ramp)),
        "{said:?}"
    );
    assert_eq!(
        uplink.target(),
        2_500_000 * 108 / 100 * 108 / 100 * 108 / 100
    );
    uplink.busy(30, Some(ms(50)), 0);
    assert_eq!(uplink.target(), CAP, "within NEAR of the lowest");
    assert_eq!(uplink.controller.baseline(), Some(ms(40)));
}

#[test]
fn does_not_ramp_without_a_round_trip() {
    let mut uplink = Uplink::new(CAP);
    let said = uplink.busy(10, None, 0);
    assert!(said.iter().all(Option::is_none));
    assert_eq!(uplink.target(), 2_500_000);
}

#[test]
fn backs_off_when_the_round_trip_stays_up() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(20, Some(ms(50)), 0);
    let before = uplink.target();
    // Between NEAR and QUEUING: holds.
    assert_eq!(uplink.busy(2, Some(ms(90)), 0), [None, None]);
    assert_eq!(uplink.target(), before);
    // One report over: may be a keyframe; two in a row is a queue.
    assert_eq!(
        uplink.busy(2, Some(ms(300)), 0),
        [None, Some(Reason::Queuing)]
    );
    assert!(
        near(uplink.target(), before * 85 / 100),
        "{}",
        uplink.target()
    );
    // Held a while, even with the round trip short again.
    assert_eq!(uplink.busy(2, Some(ms(50)), 0), [None, None]);
    assert_eq!(uplink.busy(1, Some(ms(50)), 0), [Some(Reason::Ramp)]);
}

#[test]
fn a_lone_slow_report_does_not_back_off() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(2, Some(ms(50)), 0);
    let said = [
        uplink.busy(1, Some(ms(300)), 0),
        uplink.busy(1, Some(ms(50)), 0),
        uplink.busy(1, Some(ms(300)), 0),
    ];
    assert!(!said.concat().contains(&Some(Reason::Queuing)), "{said:?}");
}

#[test]
fn backs_off_on_loss_and_holds_on_a_little() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(5, Some(ms(50)), 0);
    let before = uplink.target();
    assert_eq!(uplink.busy(1, Some(ms(50)), 10), [None], "4%: holds");
    assert_eq!(uplink.target(), before);
    assert_eq!(uplink.busy(1, Some(ms(90)), 40), [Some(Reason::Loss)]);
    assert!(
        near(uplink.target(), before * 85 / 100),
        "{}",
        uplink.target()
    );
    assert_eq!(
        uplink.busy(1, None, 40),
        [Some(Reason::Loss)],
        "without a round trip too"
    );
}

#[test]
fn climbs_back_from_a_burst_lost_on_a_short_round_trip() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(10, Some(ms(5)), 0);
    let before = uplink.target();
    // Two thirds lost and no queue: half that is cut, not what didn't arrive.
    uplink.send(Duration::from_secs(1), before, before / 3);
    assert_eq!(uplink.report(Some(ms(5)), 172), Some(Reason::Loss));
    assert!(
        near(uplink.target(), before * 340 / 512),
        "{}",
        uplink.target()
    );
    uplink.busy(15, Some(ms(5)), 0);
    assert!(
        uplink.target() >= before * 9 / 10,
        "{} of {before}",
        uplink.target()
    );
    // A path that keeps dropping is cut again each report.
    let before = uplink.target();
    uplink.busy(4, Some(ms(5)), 60);
    assert!(uplink.target() < before * 65 / 100, "{}", uplink.target());
}

#[test]
fn never_goes_below_the_floor() {
    let mut uplink = Uplink::new(CAP);
    let said = uplink.busy(40, None, 255);
    assert_eq!(uplink.target(), FLOOR);
    assert_eq!(said.last(), Some(&None), "nothing left to drop");
}

#[test]
fn an_estimate_that_stops_coming_stops_being_the_ceiling() {
    let mut uplink = Uplink::new(CAP);
    assert_eq!(
        uplink.controller.set_estimate(2_000_000, uplink.at),
        Some(Reason::Cap)
    );
    assert_eq!(uplink.target(), 2_000_000);
    // Ten seconds without a new report: the estimate described the path as it
    // was, not as it is, so it stops being the ceiling and the cap speaks.
    uplink.busy(10, Some(ms(50)), 0);
    assert!(
        uplink.target() > 2_000_000,
        "the lapsed estimate still clamped the rate"
    );
}

#[test]
fn follows_the_cap_and_discords_estimate() {
    let mut uplink = Uplink::new(CAP);
    assert_eq!(
        uplink.controller.set_estimate(2_000_000, uplink.at),
        Some(Reason::Cap)
    );
    assert_eq!(uplink.target(), 2_000_000);
    // Inside the estimate's life, which is what a server that keeps reporting
    // holds: the rate can't pass it.
    uplink.busy(1, Some(ms(50)), 0);
    assert_eq!(uplink.target(), 2_000_000, "never past the estimate");
    assert_eq!(
        uplink.controller.set_estimate(100_000, uplink.at),
        Some(Reason::Cap)
    );
    assert_eq!(uplink.target(), FLOOR, "nor below the floor");
    assert_eq!(uplink.controller.set_estimate(20_000_000, uplink.at), None);
    uplink.busy(40, Some(ms(50)), 0);
    assert_eq!(
        uplink.target(),
        CAP,
        "an estimate past the cap leaves the cap"
    );
    assert_eq!(
        uplink.controller.set_cap(3_500_000, uplink.at),
        Some(Reason::Cap)
    );
    assert_eq!(uplink.target(), 3_500_000);
}

#[test]
fn does_not_rise_far_past_what_is_sent() {
    let mut uplink = Uplink::new(CAP);
    // A calm picture: the encoder sends a fifth of the target.
    uplink.seconds(30, 500_000, Some(ms(40)), 0);
    let sending = uplink.controller.sending(uplink.at).unwrap();
    assert!(near(sending, 500_000), "{sending}");
    assert_eq!(uplink.target(), 2_500_000, "never lowered by it either");
    // Busy again, it rises as the encoder follows.
    uplink.busy(3, Some(ms(40)), 0);
    assert_eq!(
        uplink.target(),
        2_500_000 * 108 / 100 * 108 / 100 * 108 / 100
    );
}

#[test]
fn does_not_rise_without_knowing_what_was_sent() {
    let mut uplink = Uplink::new(CAP);
    assert_eq!(uplink.report(Some(ms(40)), 0), None);
    assert_eq!(uplink.target(), 2_500_000);
}

#[test]
fn follows_what_is_sent_within_half_a_second() {
    let mut uplink = Uplink::new(CAP);
    uplink.send(Duration::from_secs(3), 1_000_000, 1_000_000);
    uplink.send(ms(500), 6_000_000, 6_000_000);
    let sending = uplink.controller.sending(uplink.at).unwrap();
    assert!(near(sending, 6_000_000), "{sending}");
    // And a stream that stopped sending has sent nothing.
    uplink.send(ms(500), 0, 0);
    assert_eq!(uplink.controller.sending(uplink.at), Some(0));
}

#[test]
fn backs_off_below_what_was_received() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(20, Some(ms(40)), 0);
    assert_eq!(uplink.target(), CAP);
    // The encoder sent 4 Mbit/s of the 9 it may; the uplink didn't carry it.
    uplink.seconds(1, 4_000_000, None, 40);
    assert!(
        near(uplink.target(), 4_000_000 * 85 / 100),
        "{}",
        uplink.target()
    );
}

/// A calm picture, then a busy one at once, on an uplink that carries
/// less than when the target was reached: one back-off takes it below
/// what the uplink carries, however far past it the jump sent.
#[test]
fn backs_off_to_what_the_uplink_carried_after_a_jump() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(20, Some(ms(40)), 0);
    assert_eq!(uplink.target(), CAP);
    uplink.seconds(20, 1_000_000, Some(ms(40)), 0);
    assert_eq!(uplink.target(), CAP, "a calm picture leaves the target");
    // The uplink now carries 5 Mbit/s; the picture turns busy and sends 9.
    let mut said = vec![];
    for trip in [200, 400] {
        uplink.send(ms(500), CAP, 5_000_000);
        said.push(uplink.report(Some(ms(trip)), 0));
    }
    assert_eq!(said, [None, Some(Reason::Queuing)]);
    let target = uplink.target();
    assert!(near(target, 5_000_000 * 85 / 100), "{target}");
    // It remembers what the uplink carried, and comes back to it slowly.
    uplink.busy(3, Some(ms(40)), 0);
    let after = uplink.target();
    uplink.busy(1, Some(ms(40)), 0);
    let step = uplink.target() - after;
    assert!(near(step, 50_000), "{step}");
}

#[test]
fn rises_slowly_near_the_rate_it_backed_off_from() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(5, Some(ms(40)), 0);
    let capacity = uplink.target();
    uplink.busy(1, None, 40);
    assert!(near(uplink.target(), capacity * 85 / 100));
    // Held, then a hundredth of that rate a report.
    uplink.busy(3, Some(ms(40)), 0);
    let after = uplink.target();
    uplink.busy(1, Some(ms(40)), 0);
    let step = uplink.target() - after;
    assert!(near(step, capacity / 100), "{step} of {capacity}");
    // Well past it, the uplink carries more, and it rises faster again.
    let mut reached = None;
    for _ in 0..60 {
        let before = uplink.target();
        uplink.busy(1, Some(ms(40)), 0);
        if uplink.target() - before > capacity * 2 / 100 {
            reached = Some(before);
            break;
        }
    }
    let reached = reached.expect("rose faster again");
    assert!(reached > capacity * 115 / 100, "{reached} of {capacity}");
}

#[test]
fn ignores_a_received_count_that_does_not_add_up() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(2, Some(ms(40)), 0);
    // The sequence numbers jumped, as when the server starts over.
    uplink.highest = uplink.highest.wrapping_add(1 << 30);
    uplink.busy(1, Some(ms(40)), 0);
    assert_eq!(uplink.controller.received(), None);
}

#[test]
fn forgets_round_trips_from_long_ago() {
    let mut uplink = Uplink::new(CAP);
    uplink.busy(1, Some(ms(20)), 0);
    uplink.busy(61, Some(ms(150)), 0);
    assert_eq!(
        uplink.controller.baseline(),
        Some(ms(150)),
        "the path changed"
    );
}

#[test]
fn a_resend_is_assumed_on_its_way_for_half_a_round_trip() {
    let mut uplink = Uplink::new(CAP);
    assert_eq!(uplink.controller.in_flight(), None, "nothing measured yet");
    uplink.busy(1, Some(ms(40)), 0);
    assert_eq!(uplink.controller.in_flight(), Some(ms(20)));
    // A viewer asks again every 100 ms, so no round trip holds an answer
    // back longer than the next ask.
    let mut slow = Uplink::new(CAP);
    slow.busy(1, Some(ms(600)), 0);
    assert_eq!(slow.controller.in_flight(), Some(IN_FLIGHT));
}

#[test]
fn reads_each_ends_count_of_the_video_apart() {
    // The server passes on a viewer's reports about the same video, counted
    // from a point further back than its own. Read as one count, the step
    // goes backwards and the path looks like it carried nothing, which a
    // back-off then takes the target below.
    let mut controller = Controller::new(CAP);
    let mut at = Instant::now();
    let reception = |reporter: u32, highest: u32| Reception {
        reporter,
        highest,
        ..Reception::default()
    };
    for _ in 0..100 {
        at += ms(1);
        controller.sent(at, PACKET as usize);
    }
    // The server's count, a second apart, all of it received.
    assert_eq!(controller.report(at, None, &reception(0, 0)), None);
    at += ms(1000);
    controller.sent(at, PACKET as usize);
    controller.report(at, None, &reception(0, 1000));
    let received = controller
        .received()
        .expect("a rate from the server's count");
    assert!(received > 0, "{received}");
    // A viewer's report, relayed in between about the same video.
    at += ms(500);
    controller.sent(at, PACKET as usize);
    controller.report(at, None, &reception(7, 40));
    assert_eq!(
        controller.received(),
        Some(received),
        "a count from further back took the rate to nothing"
    );
    // And a report about the count it measures from, out of order.
    at += ms(500);
    controller.report(at, None, &reception(0, 900));
    assert_eq!(controller.received(), Some(received));
}

/// A viewer's round trip is its own path, not a queue on this uplink. Read
/// against the fastest end's, a steady 100 ms viewer beside a 30 ms server
/// looks like a queue building on every report and cuts the target to the
/// floor for as long as it watches.
#[test]
fn a_viewers_slower_round_trip_is_not_a_queue() {
    let mut controller = Controller::new(CAP);
    let mut at = Instant::now();
    for second in 0..10 {
        for _ in 0..100 {
            at += ms(10);
            controller.sent(at, PACKET as usize);
        }
        // The server's own report, then one a viewer made that the server
        // passed on, at the paths each of them has: a viewer's report that
        // comes twice with the server's between other reports is the shape
        // that read as two queues in a row.
        let mut reported = |at: &mut Instant, reporter: u32, trip: Duration| {
            *at += ms(250);
            let reception = Reception {
                reporter,
                fraction_lost: 0,
                ..Reception::default()
            };
            controller.report(*at, Some(trip), &reception)
        };
        for (reporter, trip, which) in [
            (1, ms(30), "the server's"),
            (2, ms(100), "the viewer's first"),
            (2, ms(100), "the viewer's second"),
        ] {
            let said = reported(&mut at, reporter, trip);
            assert!(
                !matches!(said, Some(Reason::Queuing | Reason::Loss)),
                "second {second}, {which}: {said:?}"
            );
        }
    }
    assert!(
        controller.target() >= start(CAP),
        "the viewer's longer path cut the target: {}",
        controller.target()
    );
}

#[test]
fn a_share_at_the_cap_still_backs_off_what_the_uplink_cant_carry() {
    let cap = u64::from(crate::stream_connection::MOST_BITRATE);
    let mut uplink = Uplink::new(cap);
    uplink.busy(40, Some(ms(40)), 0);
    assert_eq!(uplink.target(), cap);
    // The uplink carries 12 Mbit/s of it, and its queue grows.
    for _ in 0..3 {
        uplink.send(Duration::from_secs(1), cap, 12_000_000);
        uplink.report(Some(ms(200)), 40);
    }
    assert!(uplink.target() <= 12_000_000, "{}", uplink.target());
}

#[test]
fn bursts_half_as_far_past_the_target_after_a_packet_asked_for_again() {
    let mut controller = Controller::new(CAP);
    let at = Instant::now();
    assert_eq!(controller.burst(at), PACE);
    controller.repaired(at);
    assert_eq!(controller.burst(at), SLOW_PACE);
    assert_eq!(controller.burst(at + SETTLED - ms(1)), SLOW_PACE);
    assert_eq!(
        controller.burst(at + SETTLED),
        PACE,
        "a clean stretch gets the burst back"
    );
    controller.repaired(at + SETTLED);
    assert_eq!(controller.burst(at + SETTLED + ms(1)), SLOW_PACE);
}
