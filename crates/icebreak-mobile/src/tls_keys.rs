//! Thread-local keys past Android's limit. A process has about 128
//! `pthread_key_t`s, Rust takes one for each `thread_local!` on Android, and
//! a call with the microphone open passes that: the standard library then
//! aborts the app ("out of TLS keys").
//!
//! The linker sends this library's `pthread_key_*` calls here (`build.rs`,
//! `--wrap`), and every key made here shares one real key, which holds each
//! thread's table of values. Keys made by the system's own libraries stay
//! the system's, and pass through.

use std::{
    ffi::{c_int, c_void},
    sync::atomic::{AtomicPtr, AtomicUsize, Ordering},
};

/// Many times what Icebreak makes; a slot costs 16 bytes a thread.
const SLOTS: usize = 1024;
/// Marks a key of this module. The system's have the top bit set and no
/// others this high.
const OURS: libc::pthread_key_t = 0x4000_0000;
/// As POSIX's `PTHREAD_DESTRUCTOR_ITERATIONS`.
const ROUNDS: usize = 4;

type Destructor = unsafe extern "C" fn(*mut c_void);

#[cfg(not(test))]
unsafe extern "C" {
    #[link_name = "__real_pthread_key_create"]
    fn real_create(key: *mut libc::pthread_key_t, destructor: Option<Destructor>) -> c_int;
    #[link_name = "__real_pthread_key_delete"]
    fn real_delete(key: libc::pthread_key_t) -> c_int;
    #[link_name = "__real_pthread_getspecific"]
    fn real_get(key: libc::pthread_key_t) -> *mut c_void;
    #[link_name = "__real_pthread_setspecific"]
    fn real_set(key: libc::pthread_key_t, value: *const c_void) -> c_int;
}
// The tests run on the desktop, whose calls aren't wrapped.
#[cfg(test)]
use libc::{
    pthread_getspecific as real_get, pthread_key_create as real_create,
    pthread_key_delete as real_delete, pthread_setspecific as real_set,
};

/// A slot's turn: odd while a key holds it, and higher for each new holder,
/// so a value set under an earlier key reads as unset.
static TURNS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static DESTRUCTORS: [AtomicPtr<c_void>; SLOTS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];
/// The one real key, plus one; 0 until it's made. No `Once` here: the
/// standard library's may itself ask for a thread-local key.
static MASTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy)]
struct Entry {
    turn: usize,
    value: *mut c_void,
}

type Table = [Entry; SLOTS];

fn master() -> Option<libc::pthread_key_t> {
    let made = MASTER.load(Ordering::Acquire);
    if made != 0 {
        return Some((made - 1) as libc::pthread_key_t);
    }
    let mut key = 0;
    // SAFETY: `key` is writable, and the destructor takes what's set under it.
    if unsafe { real_create(&mut key, Some(thread_ends)) } != 0 {
        return None;
    }
    match MASTER.compare_exchange(0, key as usize + 1, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => Some(key),
        Err(first) => {
            // SAFETY: made just now and never used.
            unsafe { real_delete(key) };
            Some((first - 1) as libc::pthread_key_t)
        }
    }
}

fn slot(key: libc::pthread_key_t) -> Option<usize> {
    let index = (key & !OURS) as usize;
    (key & OURS != 0 && key & (1 << 31) == 0 && index < SLOTS).then_some(index)
}

/// This thread's table, made at its first value if `make`.
fn table(make: bool) -> Option<*mut Table> {
    let master = master()?;
    // SAFETY: a key this module made.
    let held = unsafe { real_get(master) }.cast::<Table>();
    if !held.is_null() {
        return Some(held);
    }
    if !make {
        return None;
    }
    // SAFETY: zeroes are an unset entry: turn 0 is no key's, and null.
    let new = unsafe { libc::calloc(1, size_of::<Table>()) }.cast::<Table>();
    // SAFETY: as above; `new` is freed when the thread ends.
    if new.is_null() || unsafe { real_set(master, new.cast()) } != 0 {
        // SAFETY: not kept anywhere.
        unsafe { libc::free(new.cast()) };
        return None;
    }
    Some(new)
}

/// Runs a thread's destructors as it ends, as the system would for keys of
/// its own.
unsafe extern "C" fn thread_ends(held: *mut c_void) {
    let Some(master) = master() else {
        return;
    };
    let table = held.cast::<Table>();
    // The system cleared the key to call this; the destructors must still
    // find their values.
    // SAFETY: the key this module made.
    unsafe { real_set(master, held) };
    for _ in 0..ROUNDS {
        let mut ran = false;
        for index in 0..SLOTS {
            // SAFETY: this thread's own table, and no borrow of it is held
            // while a destructor, which may write it, runs.
            let entry = unsafe { &mut (*table)[index] };
            let destructor = DESTRUCTORS[index].load(Ordering::Acquire);
            let current = entry.turn == TURNS[index].load(Ordering::Acquire);
            if entry.value.is_null() || destructor.is_null() || !current {
                continue;
            }
            let value = std::mem::replace(&mut entry.value, std::ptr::null_mut());
            // SAFETY: stored from a `Destructor` in `__wrap_pthread_key_create`.
            let destructor: Destructor = unsafe { std::mem::transmute(destructor) };
            // SAFETY: the key's destructor with the value set under it.
            unsafe { destructor(value) };
            ran = true;
        }
        if !ran {
            break;
        }
    }
    // SAFETY: cleared so the system doesn't call this again for a freed table.
    unsafe {
        real_set(master, std::ptr::null());
        libc::free(held);
    }
}

/// # Safety
/// As `pthread_key_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_pthread_key_create(
    key: *mut libc::pthread_key_t,
    destructor: Option<Destructor>,
) -> c_int {
    for (index, turn) in TURNS.iter().enumerate() {
        let free = turn.load(Ordering::Acquire);
        if free.is_multiple_of(2)
            && turn
                .compare_exchange(free, free + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let destructor = destructor.map_or(std::ptr::null_mut(), |run| run as *mut c_void);
            DESTRUCTORS[index].store(destructor, Ordering::Release);
            // SAFETY: the caller's to write.
            unsafe { *key = OURS | index as libc::pthread_key_t };
            return 0;
        }
    }
    libc::EAGAIN
}

/// # Safety
/// As `pthread_key_delete`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_pthread_key_delete(key: libc::pthread_key_t) -> c_int {
    let Some(index) = slot(key) else {
        // SAFETY: the system's own key.
        return unsafe { real_delete(key) };
    };
    let held = TURNS[index].load(Ordering::Acquire);
    if held.is_multiple_of(2) {
        return libc::EINVAL;
    }
    DESTRUCTORS[index].store(std::ptr::null_mut(), Ordering::Release);
    TURNS[index].store(held + 1, Ordering::Release);
    0
}

/// # Safety
/// As `pthread_getspecific`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_pthread_getspecific(key: libc::pthread_key_t) -> *mut c_void {
    let Some(index) = slot(key) else {
        // SAFETY: the system's own key.
        return unsafe { real_get(key) };
    };
    let Some(table) = table(false) else {
        return std::ptr::null_mut();
    };
    // SAFETY: this thread's own table.
    let entry = unsafe { (*table)[index] };
    if entry.turn == TURNS[index].load(Ordering::Acquire) {
        entry.value
    } else {
        std::ptr::null_mut()
    }
}

/// # Safety
/// As `pthread_setspecific`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wrap_pthread_setspecific(
    key: libc::pthread_key_t,
    value: *const c_void,
) -> c_int {
    let Some(index) = slot(key) else {
        // SAFETY: the system's own key.
        return unsafe { real_set(key, value) };
    };
    let turn = TURNS[index].load(Ordering::Acquire);
    if turn.is_multiple_of(2) {
        return libc::EINVAL;
    }
    let Some(table) = table(!value.is_null()) else {
        // Nothing set yet, and nothing to set.
        return if value.is_null() { 0 } else { libc::ENOMEM };
    };
    // SAFETY: this thread's own table.
    unsafe {
        (*table)[index] = Entry {
            turn,
            value: value.cast_mut(),
        }
    };
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(destructor: Option<Destructor>) -> libc::pthread_key_t {
        let mut key = 0;
        // SAFETY: `key` is writable.
        let made = unsafe { __wrap_pthread_key_create(&mut key, destructor) };
        assert_eq!(made, 0);
        key
    }

    static ENDED: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" fn count(value: *mut c_void) {
        ENDED.fetch_add(value as usize, Ordering::SeqCst);
    }

    #[test]
    fn many_more_keys_than_the_system_gives_hold_their_own_values() {
        let keys: Vec<_> = (0..300).map(|_| create(None)).collect();
        for (at, &key) in keys.iter().enumerate() {
            // SAFETY: a key of this module; the values are never followed.
            unsafe { __wrap_pthread_setspecific(key, (at + 1) as *const c_void) };
        }
        for (at, &key) in keys.iter().enumerate() {
            // SAFETY: as above.
            assert_eq!(unsafe { __wrap_pthread_getspecific(key) } as usize, at + 1);
        }
        let other = std::thread::spawn({
            let key = keys[7];
            // SAFETY: as above.
            move || unsafe { __wrap_pthread_getspecific(key) } as usize
        });
        assert_eq!(other.join().unwrap(), 0, "each thread has its own");
        for key in keys {
            // SAFETY: a key of this module.
            assert_eq!(unsafe { __wrap_pthread_key_delete(key) }, 0);
        }
    }

    #[test]
    fn a_thread_that_ends_runs_its_destructors() {
        let key = create(Some(count));
        std::thread::spawn(move || {
            // SAFETY: the destructor reads the value as a number.
            unsafe { __wrap_pthread_setspecific(key, 5 as *const c_void) };
        })
        .join()
        .unwrap();
        assert_eq!(ENDED.load(Ordering::SeqCst), 5);
        // SAFETY: a key of this module.
        unsafe { __wrap_pthread_key_delete(key) };
    }

    #[test]
    fn a_new_key_does_not_read_the_old_ones_value() {
        let old = create(None);
        // SAFETY: keys of this module; the value is never followed.
        unsafe {
            __wrap_pthread_setspecific(old, 9 as *const c_void);
            __wrap_pthread_key_delete(old);
            assert_ne!(__wrap_pthread_setspecific(old, 9 as *const c_void), 0);
        }
        // Whichever slot it takes, its value starts unset.
        let new = create(None);
        // SAFETY: as above.
        unsafe {
            assert!(__wrap_pthread_getspecific(new).is_null());
            __wrap_pthread_key_delete(new);
        }
    }
}
