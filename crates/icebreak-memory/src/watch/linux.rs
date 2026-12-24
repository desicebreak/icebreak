//! The kernel's pressure stall information: a trigger on the system's memory
//! and on this app's own cgroup wakes a thread once tasks stall for memory,
//! so nothing runs while there's enough.
//!
//! A trigger any user may set is one of the kernel's averaging kind, which
//! also wakes as it's made and now and then with next to nothing stalled
//! (seen on Linux 7.3). So its word alone isn't taken: the stall time has to
//! grow by as much over the window that follows.

use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    os::fd::AsRawFd,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::Source;

/// Some task stalled for 200 ms in 2 s: a tenth of the time, the share at
/// which Rune's own probe warns. A window of whole 2 s is what the kernel
/// allows a user without privileges (Linux 6.5 and later).
const TRIGGER: &[u8] = b"some 200000 2000000\0";
/// The trigger's threshold, in the microseconds the file counts, and window.
const STALL_US: u64 = 200_000;
const WINDOW: Duration = Duration::from_secs(2);

/// A pressure file and the trigger on it.
type Watched = (PathBuf, File);

pub(super) fn start() {
    let watched: Vec<Watched> = [Some(PathBuf::from("/proc/pressure/memory")), own_cgroup()]
        .into_iter()
        .flatten()
        .filter_map(|path| {
            trigger(&path)
                .map(|file| (path.clone(), file))
                .inspect_err(|error| {
                    tracing::debug!(path = %path.display(), %error, "no memory pressure trigger");
                })
                .ok()
        })
        .collect();
    if watched.is_empty() {
        tracing::info!("no memory pressure triggers: only the window's own probe tells");
        return;
    }
    super::spawn("icebreak-memory-psi", move || wait(watched));
}

fn trigger(path: &Path) -> io::Result<File> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    // The kernel takes a trigger in one write.
    let written = file.write(TRIGGER)?;
    if written != TRIGGER.len() {
        return Err(io::Error::other("the trigger was cut short"));
    }
    Ok(file)
}

/// This process's cgroup's memory pressure, under cgroup v2: a limit of its
/// own shows there first.
fn own_cgroup() -> Option<PathBuf> {
    let groups = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    pressure_of(&groups)
}

fn pressure_of(groups: &str) -> Option<PathBuf> {
    let group = groups.lines().find_map(|line| line.strip_prefix("0::/"))?;
    let group = group.trim();
    if group.split('/').any(|part| part == "..") {
        return None;
    }
    Some(
        Path::new("/sys/fs/cgroup")
            .join(group)
            .join("memory.pressure"),
    )
}

/// The share still free of the tightest limit on this process's cgroup or
/// one around it; none without a limit.
pub(crate) fn own_free_percent() -> Option<u64> {
    let pressure = own_cgroup()?;
    pressure
        .ancestors()
        .skip(1)
        .take_while(|group| *group != Path::new("/sys/fs/cgroup"))
        .filter_map(|group| {
            let read = |name: &str| std::fs::read_to_string(group.join(name)).ok();
            let limit = read("memory.max")?;
            // Most have none, which `max` says.
            limit.trim().parse::<u64>().ok()?;
            free_of(&limit, &read("memory.current")?, &read("memory.stat")?)
        })
        .min()
}

/// The percent of `limit` that's free, counting the files kept in memory
/// that can go at once.
fn free_of(limit: &str, current: &str, stat: &str) -> Option<u64> {
    let limit = limit.trim().parse::<u64>().ok()?;
    let current = current.trim().parse::<u64>().ok()?;
    let files = stat
        .lines()
        .find_map(|line| line.strip_prefix("inactive_file "))
        .and_then(|bytes| bytes.trim().parse::<u64>().ok())
        .unwrap_or(0);
    let used = current.saturating_sub(files);
    limit
        .saturating_sub(used)
        .checked_mul(100)?
        .checked_div(limit)
}

fn wait(mut watched: Vec<Watched>) {
    while !watched.is_empty() {
        let mut polled: Vec<libc::pollfd> = watched
            .iter()
            .map(|(_, file)| libc::pollfd {
                fd: file.as_raw_fd(),
                events: libc::POLLPRI,
                revents: 0,
            })
            .collect();
        // SAFETY: `polled` holds as many descriptors as its length says, each
        // open for as long as `watched` is.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as libc::nfds_t, -1) };
        if ready < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return;
        }
        let woken: Vec<&Path> = polled
            .iter()
            .zip(&watched)
            .filter(|(polled, _)| polled.revents & libc::POLLPRI != 0)
            .map(|(_, (path, _))| path.as_path())
            .collect();
        if !woken.is_empty() && still_stalling(&woken) {
            crate::warn(Source::Stalls);
        }
        // A cgroup that went takes its trigger with it.
        let mut gone = polled.iter().map(|file| file.revents & libc::POLLERR != 0);
        watched.retain(|_| !gone.next().unwrap_or(false));
    }
}

/// Whether tasks stalled the trigger's share of the window from now, by the
/// count of any of `paths`.
fn still_stalling(paths: &[&Path]) -> bool {
    let read = |path: &&Path| stalled(&std::fs::read_to_string(path).ok()?);
    let before: Vec<Option<u64>> = paths.iter().map(read).collect();
    std::thread::sleep(WINDOW);
    paths.iter().zip(before).any(|(path, before)| {
        matches!(
            (before, read(path)),
            (Some(before), Some(after)) if after.saturating_sub(before) >= STALL_US
        )
    })
}

/// The microseconds some task has stalled, as a pressure file counts them.
fn stalled(pressure: &str) -> Option<u64> {
    let some = pressure.lines().find(|line| line.starts_with("some "))?;
    some.rsplit_once("total=")?.1.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_stall_time() {
        let pressure = "some avg10=0.00 avg60=0.00 avg300=0.00 total=4746\n\
                        full avg10=0.00 avg60=0.00 avg300=0.00 total=17\n";
        assert_eq!(stalled(pressure), Some(4746));
        assert_eq!(stalled(""), None);
    }

    #[test]
    fn reads_whats_free_of_a_limit() {
        let stat = "anon 700\ninactive_file 100\nactive_file 50\n";
        assert_eq!(free_of("1000\n", "900\n", stat), Some(20));
        assert_eq!(free_of("1000\n", "1200\n", ""), Some(0));
        assert_eq!(free_of("max\n", "900\n", stat), None);
    }

    #[test]
    fn reads_the_cgroups_pressure_file() {
        assert_eq!(
            pressure_of("0::/user.slice/app.scope\n"),
            Some("/sys/fs/cgroup/user.slice/app.scope/memory.pressure".into())
        );
        assert_eq!(
            pressure_of("1:cpu:/a\n0::/\n"),
            Some("/sys/fs/cgroup/memory.pressure".into())
        );
        assert_eq!(pressure_of("0::/../escape\n"), None);
        assert_eq!(pressure_of("12:memory:/old\n"), None);
    }
}
