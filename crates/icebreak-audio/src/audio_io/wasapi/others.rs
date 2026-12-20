//! Other applications' sound, through process loopback, and the windows' audio.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};

use windows::{
    Win32::{
        Foundation::WAIT_TIMEOUT,
        Media::Audio::{
            AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
            AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
            IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
            IActivateAudioInterfaceCompletionHandler_Impl,
            PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        },
        System::{
            Com::{
                BLOB,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, Interface, Ref, implement},
};

use super::*;
use crate::audio_io::{Hear, Heard, RATE};

/// What a packet of other applications' sound holds at most.
const LISTENING: Duration = Duration::from_millis(100);
/// How often the capture thread looks for `stop` while nothing plays.
const STOP_CHECK_MS: u32 = 100;

/// How many processes above this one a walk looks through for Icebreak's
/// own: more than any launcher's chain, and enough that a snapshot naming
/// a cycle of them ends.
const LOOK_UP: usize = 64;

pub fn others(
    _skip: fn(&str) -> bool,
    heard: Hear,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<()>> {
    capture(None, heard, stop)
}

pub fn window_audio(window: u64, heard: Hear, stop: Arc<AtomicBool>) -> Result<JoinHandle<()>> {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetWindowThreadProcessId};
    let mut process = 0;
    // SAFETY: the handle is only queried; an invalid window returns zero.
    let thread =
        unsafe { GetWindowThreadProcessId(HWND(window as usize as *mut _), Some(&mut process)) };
    anyhow::ensure!(
        thread != 0 && process != 0,
        "The selected audio window is no longer available"
    );
    anyhow::ensure!(
        process != icebreak_process()? && process != std::process::id(),
        "Cannot share Icebreak's own audio"
    );
    capture(Some(process), heard, stop)
}

/// The program each of `windows` belongs to, by its file's name in
/// lower case, from one look at the running processes.
pub fn window_programs(windows: &[u64]) -> Vec<Option<String>> {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetWindowThreadProcessId};
    let processes: Vec<u32> = windows
        .iter()
        .map(|&window| {
            let mut process = 0;
            // SAFETY: the handle is only queried; an invalid window
            // leaves the process zero.
            let _ = unsafe {
                GetWindowThreadProcessId(HWND(window as usize as *mut _), Some(&mut process))
            };
            process
        })
        .collect();
    let mut programs = vec![None; windows.len()];
    // SAFETY: a snapshot this function owns, and entries sized as asked.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return programs;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(snapshot, &mut entry).is_ok();
        while found {
            let process = entry.th32ProcessID;
            if process != 0 && processes.contains(&process) {
                let length = entry.szExeFile.iter().position(|&unit| unit == 0);
                let name = String::from_utf16_lossy(&entry.szExeFile[..length.unwrap_or(260)])
                    .to_lowercase();
                for (program, owner) in programs.iter_mut().zip(&processes) {
                    if *owner == process {
                        *program = Some(name.clone());
                    }
                }
            }
            found = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    programs
}

fn capture(process: Option<u32>, mut heard: Hear, stop: Arc<AtomicBool>) -> Result<JoinHandle<()>> {
    let (opened, opening) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("icebreak-stream-hear".into())
        .spawn(move || {
            com();
            let format = Format {
                rate: RATE,
                channels: 2,
                float: true,
            };
            // Icebreak's own tree is left out of everything, unless a window
            // of another's is asked for, whose tree alone is heard.
            let target = match process {
                Some(process) => Ok(process),
                None => icebreak_process(),
            };
            let stream = target
                .and_then(|target| activate(target, process.is_some()))
                .and_then(|client| {
                    Stream::initialize(client, format, LISTENING, AUDCLNT_STREAMFLAGS_LOOPBACK)
                })
                .and_then(|mut stream| {
                    // SAFETY: an initialized client.
                    let capture = unsafe { stream.client.GetService::<IAudioCaptureClient>() }?;
                    stream.start()?;
                    Ok((stream, capture))
                });
            let (stream, capture) = match stream {
                Ok(stream) => {
                    let _ = opened.send(Ok(()));
                    stream
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                    return;
                }
            };
            heard(Heard::Started { source: 0, process });
            if let Err(error) = hear(&stream, &capture, &mut *heard, &stop) {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "stopped hearing other applications"
                );
            }
            heard(Heard::Stopped { source: 0 });
        })
        .context("could not start hearing other applications")?;
    match opening.recv() {
        Ok(Ok(())) => Ok(thread),
        Ok(Err(error)) => {
            let _ = thread.join();
            Err(error.context("Windows won't share other applications' sound"))
        }
        Err(_) => {
            let _ = thread.join();
            Err(anyhow!("could not hear other applications"))
        }
    }
}

/// Passes on what the stream hears until `stop`.
fn hear(
    stream: &Stream,
    capture: &IAudioCaptureClient,
    heard: &mut dyn FnMut(Heard<'_>),
    stop: &AtomicBool,
) -> Result<()> {
    // A packet, copied out of the engine's: the engine lends it only until
    // ReleaseBuffer, and the mixer that hears it waits on its own lock,
    // which the engine must never wait on too. The room is made once, as
    // big as the largest packet, so a packet allocates nothing.
    let mut packet: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        // SAFETY: the event lives as long as the stream.
        let waited = unsafe { WaitForSingleObject(stream.event, STOP_CHECK_MS) };
        ensure!(
            waited == WAIT_OBJECT_0 || waited == WAIT_TIMEOUT,
            "the sound stopped"
        );
        loop {
            // SAFETY: an initialized, running client.
            if unsafe { capture.GetNextPacketSize() }? == 0 {
                break;
            }
            let (mut data, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
            let mut playing = false;
            // SAFETY: the engine lends `count` frames of stereo floats
            // at `data` until ReleaseBuffer, which they leave before
            // anything hears them.
            unsafe {
                capture.GetBuffer(&mut data, &mut count, &mut flags, None, None)?;
                // Nothing playing: the mixer hears nothing rather than silence.
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                if !silent {
                    copy_packet(data.cast(), count as usize * 2, &mut packet);
                    playing = !packet.is_empty();
                }
                capture.ReleaseBuffer(count)?;
            }
            if playing {
                heard(Heard::Samples {
                    source: 0,
                    samples: &packet,
                });
            }
        }
    }
    Ok(())
}

/// Copies a packet of `length` stereo floats out of the engine's buffer
/// into `packet`, and leaves it holding them.
fn copy_packet(data: *const u8, length: usize, packet: &mut Vec<f32>) {
    packet.clear();
    packet.reserve(length);
    // SAFETY: the caller read the packet from GetBuffer, which lends that
    // many floats until ReleaseBuffer; the room for them was just reserved,
    // and floats are copied as bytes, which an address of any alignment
    // suits.
    unsafe {
        std::ptr::copy_nonoverlapping(
            data,
            packet.as_mut_ptr().cast::<u8>(),
            size_of::<f32>() * length,
        );
        packet.set_len(length);
    }
}

/// Signals once Windows has made the loopback stream.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Includes or excludes `process` and its child processes.
fn activate(process: u32, include: bool) -> Result<IAudioClient> {
    let mut parameters = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: process,
                ProcessLoopbackMode: if include {
                    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
                } else {
                    PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
                },
            },
        },
    };
    // Never cleared, which would free the parameters it points to.
    let variant = std::mem::ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&parameters) as u32,
                        pBlobData: (&raw mut parameters).cast(),
                    },
                },
                ..Default::default()
            }),
        },
    });
    let (done, activated) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done).into();
    // SAFETY: the parameters outlive the call, which copies them, and
    // the operation's result is read only once it completes.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *variant),
            &handler,
        )?;
        activated
            .recv_timeout(Duration::from_secs(5))
            .context("Windows didn't answer")?;
        let (mut result, mut client) = (HRESULT(0), None);
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        Ok(client.context("no stream")?.cast()?)
    }
}

/// The process whose tree is Icebreak's own: the Icebreak that started this
/// stream worker, or this process when it's Icebreak itself.
///
/// Everything that tree plays is left out of what's heard, so it must never
/// be smaller than Icebreak's own: leaving out only this worker would hear
/// the window's call and share it back to the people in it. So a process
/// list Windows won't give is an error here, not a guess at this process
/// alone.
fn icebreak_process() -> Result<u32> {
    let own = std::process::id();
    // SAFETY: a snapshot this function owns, and entries sized as asked; it's
    // closed before returning, whichever way that is.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).context(
            "Windows wouldn't list its processes, so there's no telling which sound is Icebreak's",
        )?;
        let listed = |process: u32| {
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut found = Process32FirstW(snapshot, &mut entry).is_ok();
            while found && entry.th32ProcessID != process {
                found = Process32NextW(snapshot, &mut entry).is_ok();
            }
            found.then_some(entry)
        };
        let name = |entry: &PROCESSENTRY32W| {
            let length = entry.szExeFile.iter().position(|&unit| unit == 0);
            String::from_utf16_lossy(&entry.szExeFile[..length.unwrap_or(260)]).to_lowercase()
        };
        let mut here = listed(own).context(
            "Windows wouldn't list this process, so there's no telling which sound is Icebreak's",
        )?;
        let running = name(&here);
        // The processes above this one, nearest first, as many as the
        // snapshot lists: one that has already exited isn't there, so the
        // walk ends at it.
        let mut above = Vec::new();
        for _ in 0..LOOK_UP {
            let Some(parent) = listed(here.th32ParentProcessID) else {
                break;
            };
            above.push((parent.th32ProcessID, name(&parent)));
            here = parent;
        }
        let _ = CloseHandle(snapshot);
        Ok(icebreaks(own, &running, above))
    }
}

/// Icebreak's own process: the nearest process in `above`, which lists the
/// ones above this one nearest first with the program each runs, that runs
/// Icebreak's own program. That's the window that started this stream
/// worker; nothing between the two plays Icebreak's sound, so a shell or a
/// debugger passes. When nothing above does, this process is Icebreak's
/// whole tree itself.
fn icebreaks(own: u32, running: &str, above: Vec<(u32, String)>) -> u32 {
    above
        .into_iter()
        .find(|(_, program)| program == running)
        .map_or(own, |(process, _)| process)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine may lend a packet at an address no float goes at, and it's
    /// still every sample it holds: they're copied as bytes. The room made
    /// for the largest packet is kept, so the next one allocates nothing.
    #[test]
    fn a_packet_is_copied_whatever_its_address() {
        let samples = [0.25f32, -0.5, 1.0, -0.0];
        let mut lent = vec![0u8; size_of_val(&samples) + 1];
        let bytes: Vec<u8> = samples
            .iter()
            .flat_map(|sample| sample.to_ne_bytes())
            .collect();
        lent[1..].copy_from_slice(&bytes);
        let mut packet: Vec<f32> = Vec::new();
        copy_packet(lent[1..].as_ptr().cast(), samples.len(), &mut packet);
        assert_eq!(&packet[..], &samples[..]);
        let room = packet.capacity();
        copy_packet(lent[1..].as_ptr().cast(), 2, &mut packet);
        assert_eq!(&packet[..], &samples[..2]);
        assert_eq!(packet.capacity(), room, "a packet copied into no new room");
    }

    /// The window that started the worker is Icebreak's own process, found
    /// past whatever else is between them; a worker started by anything
    /// else is Icebreak's whole tree itself.
    #[test]
    fn the_window_that_started_the_worker_is_icebreak() {
        let above = |processes: &[(u32, &str)]| {
            processes
                .iter()
                .map(|(process, program)| (*process, program.to_string()))
                .collect()
        };
        assert_eq!(
            icebreaks(400, "icebreak.exe", above(&[(300, "icebreak.exe")])),
            300,
            "the window that started the worker"
        );
        assert_eq!(
            icebreaks(
                400,
                "icebreak.exe",
                above(&[(300, "cmd.exe"), (200, "icebreak.exe")])
            ),
            200,
            "a shell between them plays nothing of Icebreak's"
        );
        assert_eq!(
            icebreaks(400, "icebreak.exe", above(&[(300, "explorer.exe")])),
            400,
            "started by something else, the worker is all of Icebreak there is"
        );
        assert_eq!(icebreaks(400, "icebreak.exe", above(&[])), 400);
    }

    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
        core::w,
    };

    /// A window of this process is known by the test program's own
    /// file name, and what's no window by nothing.
    #[test]
    fn a_window_is_known_by_its_programs_name() {
        // SAFETY: a message-only window of a system class, which shows
        // nothing and is destroyed below.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .expect("a window");
        let id = window.0 as usize as u64;
        let programs = super::window_programs(&[0, id, id]);
        // SAFETY: the window made above.
        let _ = unsafe { DestroyWindow(window) };
        let own = std::env::current_exe().expect("this program");
        let own = own.file_name().expect("its name").to_string_lossy();
        assert_eq!(programs[0], None, "no window");
        assert_eq!(programs[1].as_deref(), Some(own.to_lowercase().as_str()));
        assert_eq!(programs[1], programs[2]);
    }
}
