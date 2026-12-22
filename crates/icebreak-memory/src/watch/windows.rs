//! Windows' low-memory resource notification, and each graphics card's video
//! memory budget, both waited on: nothing wakes until the system says.

use std::time::Duration;

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
            DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
        },
        System::{
            Memory::{
                CreateMemoryResourceNotification, LowMemoryResourceNotification,
                QueryMemoryResourceNotification,
            },
            Threading::{CreateEventW, INFINITE, WaitForMultipleObjects, WaitForSingleObject},
        },
    },
    core::{BOOL, Interface},
};

use crate::Source;

/// How often a notification that stays set is heard again.
const STILL_EVERY: Duration = Duration::from_secs(5);

pub(super) fn start() {
    super::spawn("icebreak-memory-low", low_memory);
    super::spawn("icebreak-memory-video", video_budget);
}

fn low_memory() {
    // SAFETY: the handle is this thread's, and lives as long as it does.
    let Ok(low) = (unsafe { CreateMemoryResourceNotification(LowMemoryResourceNotification) })
    else {
        return;
    };
    let still_low = || {
        let mut set = BOOL(0);
        // SAFETY: `low` is a notification handle and `set` a BOOL to write.
        unsafe { QueryMemoryResourceNotification(low, &raw mut set) }.is_ok() && set.as_bool()
    };
    // SAFETY: `low` stays open.
    while unsafe { WaitForSingleObject(low, INFINITE) } == WAIT_OBJECT_0 {
        // The notification stays set for as long as memory is low.
        loop {
            crate::warn(Source::LowMemory);
            std::thread::sleep(STILL_EVERY);
            if !still_low() {
                break;
            }
        }
    }
    // SAFETY: nothing waits on it after this.
    let _ = unsafe { CloseHandle(low) };
}

/// Warns when a graphics card's budget for this process falls under what it
/// holds, as when other programs need the card's memory.
fn video_budget() {
    let (cards, events) = budget_events();
    if events.is_empty() {
        return;
    }
    loop {
        // SAFETY: every event is open for as long as this thread runs.
        let woke = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        let which = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        let Some(card) = cards.get(which) else {
            return;
        };
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: `card` is a live adapter and `info` is its to fill.
        if unsafe { card.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &raw mut info) }
            .is_ok()
            && info.CurrentUsage > info.Budget
        {
            crate::warn(Source::VideoMemory);
        }
    }
}

/// Each hardware card, with the event its budget's changes signal. The events
/// stay open, registered, until the process ends.
fn budget_events() -> (Vec<IDXGIAdapter3>, Vec<HANDLE>) {
    let (mut cards, mut events) = (Vec::new(), Vec::new());
    // SAFETY: creating a factory has no preconditions.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return (cards, events);
    };
    for index in 0.. {
        // SAFETY: enumerating past the last card only fails.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: the adapter is live.
        let software = unsafe { adapter.GetDesc1() }
            .is_ok_and(|description| description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0);
        let Ok(card) = adapter.cast::<IDXGIAdapter3>() else {
            continue;
        };
        if software {
            continue;
        }
        // SAFETY: an unnamed auto-reset event with default security.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else {
            continue;
        };
        // SAFETY: the card and the event outlive the registration.
        if unsafe { card.RegisterVideoMemoryBudgetChangeNotificationEvent(event) }.is_err() {
            // SAFETY: nothing else holds the event.
            let _ = unsafe { CloseHandle(event) };
            continue;
        }
        cards.push(card);
        events.push(event);
    }
    (cards, events)
}
