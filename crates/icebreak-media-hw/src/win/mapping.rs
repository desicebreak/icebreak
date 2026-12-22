//! The memory the worker and the window share: the pictures' [`Slots`],
//! named, backed by the page file, and gone once both close it.

use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        },
        System::Memory::{
            CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
            OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
        },
    },
    core::HSTRING,
};

use crate::slots::Slots;

pub(super) struct Mapping {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    name: String,
}

// SAFETY: the view is memory only touched through the slots' atomics, and
// the handle and view are only closed by Drop.
unsafe impl Send for Mapping {}
// SAFETY: as above.
unsafe impl Sync for Mapping {}

impl Mapping {
    /// A new one, all zero, under a name of its own.
    pub(super) fn create() -> Result<Self> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        // The time tells this process from an earlier one of the same id.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos() as u64);
        let name = format!(
            "Local\\icebreak-pictures-{}-{}-{nanos:x}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        );
        // SAFETY: page-file backed, of the slots' size, under a valid name.
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size_of::<Slots>() as u32,
                &HSTRING::from(&name),
            )
        }
        .context("could not make the pictures' shared memory")?;
        // SAFETY: the thread's error from the call above.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: the handle was just returned to this code.
            let _ = unsafe { CloseHandle(handle) };
            bail!("the pictures' shared memory is someone else's");
        }
        Self::view(handle, name)
    }

    /// The one [`Self::create`] made under `name`, in another process.
    pub(super) fn open(name: &str) -> Result<Self> {
        // SAFETY: opens by name; a wrong name is an error.
        let handle =
            unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, &HSTRING::from(name)) }
                .context("could not open the pictures' shared memory")?;
        Self::view(handle, name.to_owned())
    }

    fn view(handle: HANDLE, name: String) -> Result<Self> {
        // SAFETY: a live file mapping; a view smaller than the slots fails.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size_of::<Slots>()) };
        if view.Value.is_null() {
            let error = windows::core::Error::from_thread();
            // SAFETY: the handle is this code's.
            let _ = unsafe { CloseHandle(handle) };
            return Err(error).context("could not map the pictures' shared memory");
        }
        Ok(Self { handle, view, name })
    }

    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn slots(&self) -> &Slots {
        // SAFETY: the view holds a whole Slots, page aligned, all atomics,
        // whose all-zero bytes are a valid one; it lives as long as self.
        unsafe { &*self.view.Value.cast::<Slots>() }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: the view and handle are live and this code's alone.
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

impl std::fmt::Debug for Mapping {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.name)
    }
}
