//! Linux uses standalone codec libraries. Other targets use the media
//! headers exported by webrtc-sys, plus the vendored hardware codecs.

#[path = "../icebreak-model/build/clang_cl.rs"]
mod clang_cl;

use clang_cl::use_clang_cl;

fn main() {
    for file in [
        "vp8.c",
        "h264.c",
        "h264_ffmpeg.c",
        "clip.c",
        "decode.c",
        "no_ffmpeg.c",
        "av1.c",
        "video.c",
        "video_internal.h",
        "video_packets.c",
        "video_picture.c",
        "video_sound.c",
        "camera.cc",
        "hwenc.c",
        "hwenc.h",
        "hwenc_d3d11.c",
        "hevc.c",
        "video_hevc.c",
        "video_hevc.h",
    ] {
        println!("cargo:rerun-if-changed=native/{file}");
    }
    let include = std::env::var_os("DEP_ICEBREAK_WEBRTC_INCLUDE").map(std::path::PathBuf::from);
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // Windows captures through DirectShow, in the capture module of the
    // libwebrtc archive; Linux through PipeWire, in Rust.
    if target_os == "windows" {
        let include = include.as_ref().expect("Windows camera headers");
        let third_party = include.join("third_party");
        let mut camera = cc::Build::new();
        camera
            .cpp(true)
            .file("native/camera.cc")
            .include(include)
            .include(third_party.join("abseil-cpp"))
            .include(third_party.join("libyuv/include"))
            .std("c++20")
            .flag("-Wno-deprecated-declarations")
            // libwebrtc's headers mark some pointers and not others.
            .flag("-Wno-nullability-completeness")
            .warnings(true);
        use_clang_cl(&mut camera);
        let definitions = std::env::var("DEP_ICEBREAK_WEBRTC_CAMERA_DEFINES").expect("camera ABI");
        if camera.get_compiler().is_like_msvc() {
            camera.flag(format!("/FI{definitions}"));
        } else {
            camera.flag("-include").flag(definitions);
        }
        camera.compile("icebreak_camera");
        // DirectShow's device list reads each camera's name and path as a
        // VARIANT; webrtc-sys links the rest.
        if target_os == "windows" {
            println!("cargo:rustc-link-lib=dylib=oleaut32");
        }
    }
    println!("cargo::rustc-check-cfg=cfg(hwenc)");
    println!("cargo::rustc-check-cfg=cfg(hevcdec)");
    println!("cargo::rustc-check-cfg=cfg(x264)");
    println!("cargo::rustc-check-cfg=cfg(dav1d)");
    println!("cargo::rustc-check-cfg=cfg(d3d11enc)");
    // Watched streams decode on the GPU through Direct3D 11 there too.
    println!("cargo::rustc-check-cfg=cfg(d3d11va)");
    if std::env::var_os("CARGO_FEATURE_DISCORD").is_none() {
        return;
    }
    // FFmpeg's hardware encoders and HEVC decoder, where ffmpeg-src builds
    // them: hwenc.c, hevc.c and video_hevc.c see only their headers, with
    // FFmpeg's names prefixed as in the library.
    if std::env::var("DEP_FFMPEG_ENCODERS").as_deref() == Ok("1") {
        let mut ffmpeg = cc::Build::new();
        use_clang_cl(&mut ffmpeg);
        ffmpeg
            .file("native/hwenc.c")
            .file("native/h264_ffmpeg.c")
            .file("native/hevc.c")
            .file("native/video_hevc.c")
            .warnings(true);
        // A Windows share that stays on the card: NVENC on Direct3D's
        // textures.
        if target_os == "windows" {
            ffmpeg.file("native/hwenc_d3d11.c");
            println!("cargo:rustc-cfg=d3d11enc");
            println!("cargo:rustc-cfg=d3d11va");
        }
        let folders = std::env::var_os("DEP_FFMPEG_INCLUDE").expect("ffmpeg-src's headers");
        ffmpeg.includes(std::env::split_paths(&folders));
        let rename = std::env::var("DEP_FFMPEG_RENAME").expect("ffmpeg-src's renames");
        // clang-cl, for Windows, spells the flags as MSVC does.
        if ffmpeg.get_compiler().is_like_msvc() {
            ffmpeg.flag("/std:c17").flag(format!("/FI{rename}"));
        } else {
            ffmpeg.flag("-std=c17").flag("-include").flag(&rename);
        }
        ffmpeg.compile("icebreak_hwenc");
        println!("cargo:rustc-cfg=hwenc");
        println!("cargo:rustc-cfg=x264");
        println!("cargo:rustc-cfg=hevcdec");
    }
    let os = match target_os.as_str() {
        "windows" => "win",
        "macos" => "mac",
        "android" => "android",
        "ios" => "ios",
        _ => "linux",
    };
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x64",
    };
    let mut codecs = cc::Build::new();
    if std::env::var("DEP_FFMPEG_ENCODERS").as_deref() == Ok("1") {
        codecs.define("ICEBREAK_FILE_HEVC", None);
    }
    // Only targets without a bundled FFmpeg build depend directly on x264.
    if let Some(x264) = std::env::var_os("DEP_X264_INCLUDE") {
        codecs.file("native/h264.c").include(x264);
        println!("cargo:rustc-cfg=x264");
    }
    codecs
        .file("native/vp8.c")
        .file("native/clip.c")
        .warnings(true);
    // dav1d decodes AV1 in software, which an iPhone leaves to its hardware.
    if target_os != "ios" {
        codecs.file("native/av1.c");
        println!("cargo:rustc-cfg=dav1d");
    }
    if target_os == "linux" {
        for name in [
            "vpx",
            "dav1d",
            "libyuv",
            "libavformat",
            "libavcodec",
            "libavutil",
        ] {
            let library = pkg_config::probe_library(name).unwrap_or_else(|e| panic!("{name}: {e}"));
            codecs.includes(library.include_paths);
        }
    } else {
        let third_party = include.expect("media headers").join("third_party");
        codecs
            .include(third_party.join("libvpx/source/libvpx"))
            .include(third_party.join("ffmpeg"))
            .include(third_party.join("dav1d/libdav1d/include"))
            .include(third_party.join("libyuv/include"))
            .include(third_party.join(format!("ffmpeg/chromium/config/Chrome/{os}/{arch}")));
    }
    use_clang_cl(&mut codecs);
    // Android's and iOS's libwebrtc archives have no FFmpeg, which decode.c and
    // video.c call: no_ffmpeg.c has their functions, with nothing to decode or
    // read. Both still build decode.c, for libvpx's VP8.
    match target_os.as_str() {
        "android" | "ios" => {
            codecs
                .file("native/decode.c")
                .file("native/no_ffmpeg.c")
                .define("ICEBREAK_NO_FFMPEG", None)
                .define("ICEBREAK_VPX_DECODER", None);
        }
        _ => {
            codecs
                .file("native/decode.c")
                .file("native/video.c")
                .file("native/video_packets.c")
                .file("native/video_picture.c")
                .file("native/video_sound.c");
        }
    }
    codecs.compile("icebreak_codecs");
}
