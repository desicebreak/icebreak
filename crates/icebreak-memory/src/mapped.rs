//! The program's and its libraries' files, mapped into memory. What a start or
//! a page somebody opened once ran stays mapped, and a graphics driver maps
//! more than Icebreak itself does.
//!
//! Letting go of it loses nothing: the system keeps the files in its cache, as
//! far as there's room, and maps a page again as it's next run.

/// Lets go of the pages of loaded files that nothing ever wrote to, and says
/// how many bytes were mapped. Elsewhere nothing is done.
pub(crate) fn release() -> u64 {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        linux::release()
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    0
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod linux {
    use std::{
        ffi::{c_int, c_void},
        ops::Range,
    };

    /// A mapping of a file that can't be written and never was.
    #[derive(Debug, PartialEq, Eq)]
    pub(super) struct Clean {
        pub addresses: Range<usize>,
        pub resident: u64,
    }

    /// Those of `smaps`, the text of `/proc/self/smaps`. A driver may have
    /// patched its own code: such a mapping has anonymous pages, which exist
    /// nowhere else, so it's left out whole.
    pub(super) fn clean(smaps: &str) -> Vec<Clean> {
        let mut found = Vec::new();
        let mut current: Option<Clean> = None;
        for line in smaps.lines() {
            if let Some(mapping) = header(line) {
                current = mapping;
            } else if let Some(resident) = kilobytes(line, "Rss:") {
                if let Some(current) = &mut current {
                    current.resident = resident * 1024;
                }
            } else if let Some(anonymous) = kilobytes(line, "Anonymous:")
                && let Some(mapping) = current.take()
                && anonymous == 0
                && mapping.resident > 0
            {
                found.push(mapping);
            }
        }
        found
    }

    /// A mapping's first line; `Some(None)` for one that isn't a file's or
    /// can be written.
    fn header(line: &str) -> Option<Option<Clean>> {
        let mut fields = line.split_ascii_whitespace();
        let (start, end) = fields.next()?.split_once('-')?;
        let start = usize::from_str_radix(start, 16).ok()?;
        let end = usize::from_str_radix(end, 16).ok()?;
        let read_only = matches!(fields.next()?, "r--p" | "r-xp");
        let file = fields.nth(3).is_some_and(|path| path.starts_with('/'));
        Some((read_only && file).then_some(Clean {
            addresses: start..end,
            resident: 0,
        }))
    }

    fn kilobytes(line: &str, name: &str) -> Option<u64> {
        let value = line.strip_prefix(name)?;
        value.split_ascii_whitespace().next()?.parse().ok()
    }

    #[derive(Default)]
    struct Release {
        clean: Option<Vec<Clean>>,
        bytes: u64,
    }

    pub(super) fn release() -> u64 {
        let mut release = Release::default();
        // SAFETY: `each` matches the callback's type and gets `release` back,
        // which outlives the call.
        unsafe { libc::dl_iterate_phdr(Some(each), (&raw mut release).cast()) };
        release.bytes
    }

    /// One loaded file. The loader's lock is held throughout, so none is
    /// unloaded meanwhile, and nothing else can have come to be at its
    /// addresses: that's why other mapped files, such as fonts, are left.
    unsafe extern "C" fn each(
        info: *mut libc::dl_phdr_info,
        _size: libc::size_t,
        release: *mut c_void,
    ) -> c_int {
        // SAFETY: `release` is what `release()` passed, and the loader gives
        // a valid `info` with `dlpi_phnum` headers.
        let (release, info) = unsafe { (&mut *release.cast::<Release>(), &*info) };
        let clean = release.clean.get_or_insert_with(|| {
            std::fs::read_to_string("/proc/self/smaps")
                .map(|smaps| self::clean(&smaps))
                .unwrap_or_default()
        });
        if info.dlpi_phdr.is_null() {
            return 0;
        }
        // SAFETY: as above.
        let headers =
            unsafe { std::slice::from_raw_parts(info.dlpi_phdr, usize::from(info.dlpi_phnum)) };
        for header in headers {
            if header.p_type != libc::PT_LOAD || header.p_flags & libc::PF_W != 0 {
                continue;
            }
            let start = info.dlpi_addr as usize + header.p_vaddr as usize;
            let segment = start..start + header.p_memsz as usize;
            for mapping in clean.iter().filter(|mapping| {
                mapping.addresses.start < segment.end && segment.start < mapping.addresses.end
            }) {
                let Range { start, end } = mapping.addresses;
                // SAFETY: a loaded file's own pages, read-only and with none
                // changed since they were read from it: they're read from
                // it again when next touched.
                let gone = unsafe {
                    libc::madvise(start as *mut c_void, end - start, libc::MADV_DONTNEED)
                };
                if gone == 0 {
                    release.bytes += mapping.resident;
                }
            }
        }
        0
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::*;

    #[test]
    fn only_files_nothing_wrote_to_are_let_go_of() {
        let mapping = |head: &str, resident: u32, anonymous: u32| {
            format!(
                "{head}\nSize: 64 kB\nRss: {resident} kB\nAnonymous: {anonymous} kB\nVmFlags: rd mr\n"
            )
        };
        let smaps = [
            mapping("1000-2000 r-xp 00000000 00:1f 7 /usr/bin/icebreak", 4, 0),
            // Patched by its own driver.
            mapping("2000-3000 r-xp 00000000 00:1f 8 /usr/lib/libGL.so", 4, 4),
            mapping("3000-4000 rw-p 00000000 00:1f 7 /usr/bin/icebreak", 4, 0),
            mapping("4000-5000 rw-p 00000000 00:00 0 ", 4, 4),
            mapping("5000-6000 r--p 00000000 00:00 0 [vvar]", 4, 0),
            mapping("6000-7000 r--p 00000000 00:1f 9 /usr/lib/libc.so", 0, 0),
            mapping("7000-9000 r--p 00000000 00:1f 9 /usr/lib/a b.so", 8, 0),
        ]
        .concat();
        let found: Vec<_> = linux::clean(&smaps)
            .into_iter()
            .map(|mapping| (mapping.addresses.start, mapping.resident))
            .collect();
        assert_eq!(found, [(0x1000, 4096), (0x7000, 8192)]);
    }

    #[test]
    fn the_program_runs_on_after_letting_go() {
        static WORDS: [&str; 3] = ["read", "only", "data"];
        // Other threads run code of the same files meanwhile.
        let busy = std::thread::spawn(|| {
            (0..200_000_u64).fold(0, |sum, n| sum ^ format!("{n}").len() as u64)
        });
        for _ in 0..20 {
            assert!(release() > 0);
            assert_eq!(WORDS.concat(), "readonlydata");
        }
        busy.join().unwrap();
    }
}
