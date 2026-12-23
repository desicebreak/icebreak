//! Tells the linker what libwebrtc asks of an iOS program, and sends the
//! Android library's thread-local keys through `src/tls_keys.rs`, and its audio
//! streams through `src/voice_streams.rs`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS");
    // libwebrtc's Objective-C categories are dropped unless every object with
    // one is loaded. webrtc-sys asks for this too, but a dependency's link
    // arguments don't reach the program.
    if os.as_deref() == Ok("ios") {
        println!("cargo:rustc-link-arg=-ObjC");
    }
    // Every call of these in the library, Rust's and libwebrtc's alike.
    if os.as_deref() == Ok("android") {
        for call in ["key_create", "key_delete", "getspecific", "setspecific"] {
            println!("cargo:rustc-link-arg-cdylib=-Wl,--wrap=pthread_{call}");
        }
        println!("cargo:rustc-link-arg-cdylib=-Wl,--wrap=AAudioStreamBuilder_openStream");
    }
}
