//! Builds the I420 picture converter against libyuv.

#[path = "build/clang_cl.rs"]
mod clang_cl;

fn main() {
    println!("cargo:rerun-if-changed=native/picture.c");
    let mut picture = cc::Build::new();
    picture.file("native/picture.c").warnings(true);
    #[cfg(target_os = "linux")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let yuv = pkg_config::probe_library("libyuv").expect("install libyuv development files");
        picture.includes(yuv.include_paths);
    } else {
        println!("cargo:rerun-if-env-changed=LK_CUSTOM_WEBRTC");
        let archive = std::env::var_os("LK_CUSTOM_WEBRTC").expect("target media archive");
        picture
            .include(std::path::PathBuf::from(archive).join("include/third_party/libyuv/include"));
    }
    #[cfg(not(target_os = "linux"))]
    picture.include(webrtc_sys_build::webrtc_dir().join("include/third_party/libyuv/include"));
    clang_cl::use_clang_cl(&mut picture);
    picture.compile("icebreak_picture");
}
