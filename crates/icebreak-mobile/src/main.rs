//! The iOS app's program: `scripts/build-ios` builds it and puts it in the
//! bundle. Android has no program, only the library.

fn main() {
    #[cfg(target_os = "ios")]
    icebreak_mobile::ios::start();
}
