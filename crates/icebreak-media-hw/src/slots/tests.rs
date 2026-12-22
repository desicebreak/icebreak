use super::*;

fn picture(texture: u32) -> Described {
    Described {
        texture,
        width: 1920,
        height: 1080,
        ten_bit: false,
        color: Color::BT601,
        orientation: Orientation::default(),
    }
}

/// The worker's side of one picture; false where it had to drop it.
fn send(slots: &Slots, texture: u32) -> bool {
    let Some(slot) = slots.claim() else {
        return false;
    };
    slots.publish(slot, &picture(texture));
    true
}

#[test]
fn a_slow_window_gets_the_newest_and_delays_nothing() {
    let slots = Slots::default();
    assert_eq!(slots.take(), None);
    assert!(!slots.waiting());
    for texture in 1..=100 {
        assert!(send(&slots, texture), "the worker never waits");
    }
    assert!(slots.waiting());
    assert_eq!(slots.take().unwrap().described.texture, 100);
    // The older ones were freed, not left to be shown after it.
    assert_eq!(slots.take(), None);
    assert!(!slots.waiting());
}

#[test]
fn a_taken_picture_is_not_written_until_released() {
    let slots = Slots::default();
    let mut held = Vec::new();
    for texture in 1..=SLOTS as u32 - 1 {
        assert!(send(&slots, texture));
        held.push(slots.take().unwrap());
    }
    // One slot is left, which the worker writes over and over.
    for texture in 10..20 {
        let slot = slots.claim().unwrap();
        assert!(held.iter().all(|taken| taken.slot != slot));
        slots.publish(slot, &picture(texture));
    }
    held.push(slots.take().unwrap());
    assert!(!send(&slots, 30), "every slot is the window's: dropped");
    let first = held.remove(0);
    slots.release(first.slot, first.picture);
    assert_eq!(slots.claim(), Some(first.slot));
    slots.abandon(first.slot);
    assert!(send(&slots, 31));
}

#[test]
fn a_late_release_frees_nothing_newer() {
    let slots = Slots::default();
    send(&slots, 1);
    let old = slots.take().unwrap();
    slots.release(old.slot, old.picture);
    send(&slots, 2);
    let new = slots.take().unwrap();
    assert_eq!(new.slot, old.slot);
    // Said twice: the slot holds another picture now.
    slots.release(old.slot, old.picture);
    for texture in 3..8 {
        let slot = slots.claim().unwrap();
        assert_ne!(slot, new.slot);
        slots.publish(slot, &picture(texture));
    }
    slots.release(SLOTS, 1);
}

#[test]
fn a_picture_arrives_as_it_was_described() {
    let slots = Slots::default();
    let said = Described {
        texture: 7,
        width: 2560,
        height: 1440,
        ten_bit: true,
        color: Color {
            matrix: Matrix::Bt2020,
            transfer: Transfer::Pq,
            gamut: Gamut::Bt2020,
            range: Range::Full,
            peak_nits: Some(1000),
        },
        orientation: Orientation {
            turns: 3,
            flip: true,
        },
    };
    let slot = slots.claim().unwrap();
    slots.publish(slot, &said);
    assert_eq!(slots.take().unwrap().described, said);
    for matrix in MATRICES {
        for transfer in TRANSFERS {
            let color = Color {
                matrix,
                transfer,
                ..Color::BT601
            };
            let described = Described { color, ..said };
            assert_eq!(decode(encode(&described)), Some(described));
        }
    }
}

#[test]
fn a_size_no_picture_has_is_dropped() {
    let slots = Slots::default();
    for (width, height) in [(0, 2), (3, 2), (MOST_SIDE + 2, 2)] {
        let slot = slots.claim().unwrap();
        slots.publish(
            slot,
            &Described {
                width,
                height,
                ..picture(1)
            },
        );
        assert_eq!(slots.take(), None, "{width}x{height}");
    }
    // Their slots came back.
    for texture in 0..SLOTS as u32 {
        send(&slots, texture);
        assert!(slots.take().is_some());
    }
}

#[test]
fn names_the_windows_adapter_and_new_textures() {
    let slots = Slots::default();
    assert_eq!(slots.adapter(), None);
    slots.set_adapter((-1, 0xffff_fffe));
    assert_eq!(slots.adapter(), Some((-1, 0xffff_fffe)));
    assert_eq!((slots.new_texture(), slots.new_texture()), (1, 2));
}

/// The worker and the window at once: every picture taken is whole, and
/// they come in order.
#[test]
fn taken_pictures_are_whole_and_newer_each_time() {
    let slots = Slots::default();
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            for number in 1..20_000u32 {
                let Some(slot) = slots.claim() else { continue };
                slots.publish(
                    slot,
                    &Described {
                        width: 2 * (number % 1000 + 1),
                        height: 2 * (number % 1000 + 1),
                        ..picture(number)
                    },
                );
            }
        });
        let mut last = 0;
        while !worker.is_finished() || slots.waiting() {
            let Some(taken) = slots.take() else { continue };
            let described = taken.described;
            assert_eq!(described.width, 2 * (described.texture % 1000 + 1));
            assert_eq!(described.height, described.width);
            assert!(taken.picture > last);
            last = taken.picture;
            slots.release(taken.slot, taken.picture);
        }
    });
}
