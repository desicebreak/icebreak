//! The window's desktop, made of this crate's desktop modules: the `Desktop`
//! of `icebreak_protocol::desktop` that the Rune window takes (`provides`), and
//! its updates. The modules behind them: keybinds (`keybinds`), the artwork of
//! the tray's and the window's icons (`icon`), idle time on Linux (`idle`),
//! the AppImage's desktop entry (`desktop_entry`) and updates (`update`). The
//! tray, notifications, the single instance, the clipboard, files dropped,
//! starting at sign-in, Discord's links, the colour scheme and reduced motion
//! are Rune's own.

mod provides;

use std::sync::{Arc, Mutex, OnceLock};

use icebreak_protocol::{
    desktop::{Heard, Offered, Tell, UpdateChoices, UpdatesShown},
    runtime::BackgroundRuntime,
};
use icebreak_text::i18n::{self, tr};

use icebreak_releases::Looked;

use crate::update::{
    self, Release,
    install::{self, Prepared, Progress, Stage},
};

/// What the window asks of the desktop, for one start of Icebreak.
pub struct Shell {
    runtime: Arc<BackgroundRuntime>,
    tell: OnceLock<Tell>,
    updates: Arc<Mutex<Updating>>,
}

/// What the last look at the releases found, and an update under way. The
/// tasks write their results here.
#[derive(Default)]
struct Updating {
    /// The last look at the releases.
    looked: Looked,
    /// The last look's task and the last update's: dropping one stops it,
    /// and a finished one is replaced by the next.
    look: Option<icebreak_protocol::runtime::BackgroundTask<()>>,
    install: Option<icebreak_protocol::runtime::BackgroundTask<()>>,
    installing: Option<Arc<Progress>>,
    install_error: String,
    /// An update that is ready for `main` to finish once the window closes.
    prepared: Option<Prepared>,
}

impl Shell {
    pub fn new(runtime: Arc<BackgroundRuntime>) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            tell: OnceLock::new(),
            updates: Arc::default(),
        })
    }

    /// The update downloaded and checked, for `main` to finish.
    pub fn take_prepared(&self) -> Option<Prepared> {
        self.lock_updates().prepared.take()
    }

    fn lock_updates(&self) -> std::sync::MutexGuard<'_, Updating> {
        self.updates
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn tell(&self, heard: Heard) {
        if let Some(tell) = self.tell.get() {
            tell(heard);
        }
    }
}

/// Gives back memory freed with the window: glibc's free heap on Linux; the
/// heap compacted and the working set emptied on Windows, where Task
/// Manager shows the private working set.
pub fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: malloc_trim only returns free memory to the system.
        unsafe { malloc_trim(0) };
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::{
            Memory::{GetProcessHeap, HeapCompact},
            Threading::{GetCurrentProcess, SetProcessWorkingSetSize},
        };
        // SAFETY: both act on this process's own heap and working set; -1 for
        // both sizes asks Windows to take out every page it can.
        unsafe {
            HeapCompact(GetProcessHeap(), 0);
            SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }
    }
    tracing::debug!("memory released");
}

/// Whether Update and restart is offered for `release`, and the line under it:
/// what it will do, or why this copy can't update itself. A package manager's
/// copy says so elsewhere on the page.
fn install_offer(release: &Release) -> (bool, String) {
    match install::target(release) {
        Ok(target) => {
            let megabytes = target.asset().size.div_ceil(1_000_000);
            (
                true,
                i18n::fill(
                    tr("{} MB. Icebreak restarts when it's done."),
                    &[&megabytes],
                ),
            )
        }
        Err(_) if update::source().manager().is_some() => (false, String::new()),
        Err(reason) => (false, reason),
    }
}

impl icebreak_protocol::desktop::Updates for Shell {
    fn look(&self) {
        let mut updating = self.lock_updates();
        if updating.looked.checking {
            return;
        }
        updating.looked.checking = true;
        let (shared, tell) = (self.updates.clone(), self.tell.get().cloned());
        updating.look = Some(self.runtime.spawn(async move {
            let found = update::check().await;
            if let Err(error) = &found {
                tracing::warn!(%error, "could not look for a newer release");
            }
            let mut updating = shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            updating.looked.checking = false;
            updating.looked.found = Some(found);
            drop(updating);
            if let Some(tell) = tell {
                tell(Heard::Updates);
            }
        }));
        drop(updating);
        self.tell(Heard::Updates);
    }

    fn installing(&self) -> bool {
        let updating = self.lock_updates();
        updating.installing.is_some() || updating.prepared.is_some()
    }

    fn shown(&self, choices: &UpdateChoices) -> UpdatesShown {
        let updating = self.lock_updates();
        let (mut shown, available) = updating
            .looked
            .shown(&crate::build_info::current(), choices);
        tr(update::source().manager().unwrap_or_default()).clone_into(&mut shown.manager);
        shown.install_error.clone_from(&updating.install_error);
        shown.installing = updating.installing.is_some() || updating.prepared.is_some();
        if let Some(release) = available {
            let (can_install, note) = install_offer(&release);
            shown.can_install = can_install && updating.installing.is_none();
            shown.install_note = note;
        }
        if let Some(installing) = &updating.installing {
            let (stage, fraction) = installing.read();
            (shown.install_text, shown.install_progress) = match (stage, fraction) {
                (Stage::Starting, _) => (tr("Preparing…").to_owned(), -1.0),
                (Stage::Downloading, Some(done)) => (
                    i18n::fill(tr("Downloading {}%"), &[&format!("{:.0}", done * 100.0)]),
                    done,
                ),
                (Stage::Downloading, None) => (tr("Downloading").to_owned(), -1.0),
                (Stage::Testing, _) => (tr("Checking the update…").to_owned(), -1.0),
                (Stage::Installing, _) => (tr("Restarting…").to_owned(), 1.0),
                (Stage::Cancelled, _) => (String::new(), -1.0),
            };
            shown.can_cancel = matches!(stage, Stage::Starting | Stage::Downloading);
        } else if updating.prepared.is_some() {
            (shown.install_text, shown.install_progress) = (tr("Restarting…").to_owned(), 1.0);
        }
        shown
    }

    fn offered(&self, choices: &UpdateChoices) -> Option<Offered> {
        self.lock_updates()
            .looked
            .offered(&crate::build_info::current(), choices)
    }

    fn install(&self, choices: &UpdateChoices) {
        let mut updating = self.lock_updates();
        if updating.installing.is_some() || updating.prepared.is_some() {
            return;
        }
        let Some(release) = updating
            .looked
            .available(&crate::build_info::current(), choices)
        else {
            return;
        };
        updating.install_error.clear();
        let started = install::target(&release)
            .and_then(|target| update::client().map(|client| (target, client)));
        let (target, client) = match started {
            Ok(started) => started,
            Err(why) => {
                updating.install_error = why;
                drop(updating);
                self.tell(Heard::Updates);
                return;
            }
        };
        let progress = Arc::new(Progress::default());
        let (runtime, shared, tell) = (
            self.runtime.clone(),
            self.updates.clone(),
            self.tell.get().cloned(),
        );
        let reading = progress.clone();
        updating.install = Some(self.runtime.spawn(async move {
            let result =
                install::prepare(&runtime, &client, &release, &target, reading.clone()).await;
            let mut updating = shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !updating
                .installing
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &reading))
            {
                return;
            }
            updating.installing = None;
            match result {
                Ok(prepared) => {
                    tracing::info!(?prepared, "the update is ready; restarting to finish it");
                    updating.prepared = Some(prepared);
                }
                Err(error) => {
                    tracing::warn!(%error, "the update failed");
                    updating.install_error = error;
                }
            }
            drop(updating);
            if let Some(tell) = tell {
                tell(Heard::Updates);
            }
        }));
        updating.installing = Some(progress);
        drop(updating);
        self.tell(Heard::Updates);
    }

    fn cancel(&self) {
        let mut updating = self.lock_updates();
        let Some(installing) = &updating.installing else {
            return;
        };
        // Past the download, the new version is being tried, and goes on.
        if !installing.cancel() {
            return;
        }
        updating.installing = None;
        updating.install = None;
        drop(updating);
        self.tell(Heard::Updates);
    }

    fn ready(&self) -> bool {
        self.lock_updates().prepared.is_some()
    }
}
