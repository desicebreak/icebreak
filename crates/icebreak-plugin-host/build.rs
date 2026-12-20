//! The helper's Windows link: DLLs it imports but doesn't use at start are
//! delay-loaded, so they load only if they are called.
//!
//! `crypt32.dll` (certificate checks for `fetch`, which runs outside the
//! sandbox) and `userenv.dll` (`sandbox-diag`, the profile folder) are only
//! used by commands that aren't `run`, so they wait.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os != "windows" || env != "msvc" {
        return;
    }
    for dll in ["crypt32.dll", "userenv.dll"] {
        println!("cargo:rustc-link-arg-bin=icebreak-plugins=/DELAYLOAD:{dll}");
    }
    // The delay-load helper (__delayLoadHelper2) is the CRT's.
    println!("cargo:rustc-link-arg-bin=icebreak-plugins=delayimp.lib");
}
