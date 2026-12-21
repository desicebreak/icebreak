//! Builds the picture converter, `native/picture.c`, against the libyuv in the
//! libwebrtc archive webrtc-sys links, so it matches its code.

#[path = "build/clang_cl.rs"]
mod clang_cl;

fn main() {
    println!("cargo:rerun-if-changed=native/picture.c");
    let include = webrtc_sys_build::webrtc_dir().join("include");
    let mut picture = cc::Build::new();
    picture
        .file("native/picture.c")
        .include(include.join("third_party/libyuv/include"))
        .warnings(true);
    clang_cl::use_clang_cl(&mut picture);
    picture.compile("icebreak_picture");
}
