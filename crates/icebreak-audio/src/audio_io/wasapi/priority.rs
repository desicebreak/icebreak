//! The calling thread's place in an MMCSS task, and the process's power
//! throttling: how a call's audio threads keep their time.

use std::cell::RefCell;

use windows::{
    Win32::{
        Foundation::HANDLE,
        System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW},
    },
    core::w,
};

/// A thread's place in an MMCSS task, given back as it ends.
struct Mmcss(HANDLE);

impl Drop for Mmcss {
    fn drop(&mut self) {
        // SAFETY: the handle AvSetMmThreadCharacteristicsW gave this thread.
        let _ = unsafe { AvRevertMmThreadCharacteristics(self.0) };
    }
}

thread_local! {
    static MMCSS: RefCell<Option<Mmcss>> = const { RefCell::new(None) };
}

/// Threads that play join "Pro Audio", MMCSS's highest category, as
/// Discord's and browsers' do; a microphone's joins "Audio", the category
/// below, which is still above every ordinary thread. Says how it raised
/// the calling thread, or why it couldn't.
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "Discord voice uses MMCSS thread priorities")
)]
pub fn raise_priority(priority: crate::audio_io::Priority) -> Result<&'static str, String> {
    let (name, how) = match priority {
        crate::audio_io::Priority::Playback => (w!("Pro Audio"), "MMCSS Pro Audio"),
        crate::audio_io::Priority::Capture => (w!("Audio"), "MMCSS Audio"),
    };
    MMCSS.with_borrow_mut(|held| {
        if held.is_none() {
            let mut task = 0;
            // SAFETY: registers the calling thread; the name is a constant.
            let handle = unsafe { AvSetMmThreadCharacteristicsW(name, &mut task) }
                .map_err(|error| error.to_string())?;
            *held = Some(Mmcss(handle));
        }
        Ok(how)
    })
}

/// Opts this process out of power throttling and asks for a 1 ms timer, or
/// gives both back to the system. Windows 11 may run a process whose window
/// is minimized or hidden at EcoQoS, on efficient cores at a low clock, and
/// ignores its timer resolution, unless it opts out
/// (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED` and
/// `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`, both cleared). With
/// the 1 ms timer, a call's 20 ms ticks come on time rather than on the
/// default 15.6 ms clock. Windows before 10's 1709 update doesn't know the
/// setting, and keeps only the timer.
#[cfg(feature = "discord")]
pub fn full_speed(on: bool) {
    use windows::Win32::{
        Media::{timeBeginPeriod, timeEndPeriod},
        System::Threading::{
            GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
            ProcessPowerThrottling, SetProcessInformation,
        },
    };
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        // Off, the masks name what the process controls with every state
        // bit clear, which runs it at full speed; nothing named hands both
        // back to the system.
        ControlMask: if on {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
                | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION
        } else {
            0
        },
        StateMask: 0,
    };
    // SAFETY: the current process's pseudo handle, and a state of the size
    // given, which outlives the call.
    let set = unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            std::ptr::from_ref(&state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    };
    if let Err(error) = set {
        tracing::debug!(%error, "Windows keeps its power throttling for Icebreak");
    }
    // SAFETY: plain calls, each timeBeginPeriod balanced by a timeEndPeriod.
    unsafe {
        if on {
            timeBeginPeriod(1);
        } else {
            timeEndPeriod(1);
        }
    }
}
