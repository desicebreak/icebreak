//! The Wayland events the recording handles: captures completing, the output's mode.

use super::*;

impl Dispatch<source::WestonCaptureSourceV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &source::WestonCaptureSourceV1,
        event: source::Event,
        slot: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            source::Event::Format { drm_format } => state.format = Some(drm_format),
            source::Event::Size { width, height } => state.size = Some((width, height)),
            source::Event::Complete => {
                if let (Slot::Capturing(..), Some((from, to)), Some((width, _))) =
                    (state.slots[*slot], state.rows, state.size)
                {
                    let bytes = state.frame_bytes;
                    let pixels = state.pixels.as_ref().expect("mapped");
                    let frame = &pixels[slot * bytes..(slot + 1) * bytes];
                    let sums = row_sums(frame, width as usize, from, to);
                    state.summed.push((monotonic_nanos(), sums));
                    state.slots[*slot] = Slot::Idle;
                    state.captured += 1;
                    state.failed_in_a_row = 0;
                } else if let Slot::Capturing(asked, _) = state.slots[*slot] {
                    let bytes = state.frame_bytes;
                    let pixels = state.pixels.as_ref().expect("mapped");
                    let hash = hash(&pixels[slot * bytes..(slot + 1) * bytes]);
                    // An older frame not yet written never will be.
                    for other in state.slots.iter_mut() {
                        if matches!(other, Slot::Done(older, _) if *older < asked) {
                            *other = Slot::Idle;
                        }
                    }
                    state.slots[*slot] = Slot::Done(asked, hash);
                    state.captured += 1;
                    state.failed_in_a_row = 0;
                }
            }
            source::Event::Retry => {
                state.retried = true;
                state.slots[*slot] = Slot::Idle;
            }
            source::Event::Failed { msg } => {
                eprintln!(
                    "record_host: a capture failed: {}",
                    msg.as_deref().unwrap_or("no reason given")
                );
                state.failed += 1;
                state.failed_in_a_row += 1;
                state.slots[*slot] = Slot::Idle;
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Objects whose events the recording doesn't need.
macro_rules! ignore {
    ($($interface:ty),*) => {$(
        impl Dispatch<$interface, ()> for State {
            fn event(
                _: &mut Self,
                _: &$interface,
                _: <$interface as wayland_client::Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}
impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Mode { flags, refresh, .. } = event
            && flags
                .into_result()
                .is_ok_and(|flags| flags.contains(wl_output::Mode::Current))
            && refresh > 0
        {
            state.refresh = Some(Duration::from_nanos(1_000_000_000_000 / refresh as u64));
        }
    }
}

ignore!(
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_buffer::WlBuffer,
    capture::WestonCaptureV1
);
