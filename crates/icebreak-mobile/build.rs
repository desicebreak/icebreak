//! Tells the linker what libwebrtc asks of an iOS program.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // libwebrtc's Objective-C categories are dropped unless every object with
    // one is loaded. webrtc-sys asks for this too, but a dependency's link
    // arguments don't reach the program.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rustc-link-arg=-ObjC");
    }
}
