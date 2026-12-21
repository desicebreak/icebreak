//! CUDA's first start, once a process and before anything else loads
//! NVIDIA's libraries.
//!
//! NVIDIA's VA-API driver starts CUDA from its ELF constructor, which runs
//! under the dynamic loader's lock, and CUDA's first start takes CUDA's own
//! lock and then loads a library, which takes the loader's. When one thread
//! opens a VA-API display on NVIDIA's driver while another opens NVENC, each
//! holds the lock the other waits for, and every thread that starts after
//! them waits too: the process hangs. Started here first, on a thread that
//! holds neither lock, CUDA is running when either of them asks.

use std::sync::OnceLock;

/// Starts CUDA where NVIDIA's driver is installed, and does nothing where
/// it isn't. Call it before whatever would start CUDA anyway, such as a
/// VA-API display on NVIDIA's driver or FFmpeg's NVENC, so it costs no
/// more than they do.
pub fn start_first() {
    // CUDA stays loaded, as NVIDIA's driver and NVENC keep it.
    static CUDA: OnceLock<Option<libloading::Library>> = OnceLock::new();
    CUDA.get_or_init(|| {
        // SAFETY: loading libcuda runs only its own initialisers, and
        // `cuInit` is `CUresult cuInit(unsigned int Flags)` (cuda.h), which
        // takes no pointers; 0 is the only flag it accepts.
        unsafe {
            let library = libloading::Library::new("libcuda.so.1").ok()?;
            if let Ok(init) = library.get::<unsafe extern "C" fn(u32) -> i32>(b"cuInit\0") {
                let result = init(0);
                tracing::debug!(result, "started CUDA");
            }
            Some(library)
        }
    });
}

/// Whether opening a VA-API display on a node whose own driver is `driver`
/// loads NVIDIA's: `LIBVA_DRIVER_NAME` picks the driver for every node.
pub fn loads_nvidia(driver: Option<&str>) -> bool {
    match std::env::var("LIBVA_DRIVER_NAME") {
        Ok(named) => named == "nvidia",
        Err(_) => driver == Some("nvidia"),
    }
}
