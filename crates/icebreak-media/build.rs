//! Builds the Go Live codec shims, the GIF thumbnail encoder, the video file
//! reader and the cameras against the libvpx, FFmpeg, dav1d, libyuv and
//! WebRTC headers in the same libwebrtc archive webrtc-sys links, so they
//! match its code, and off Linux the H264 encoder against x264
//! (vendor/x264-src) and the GPU encoders and HEVC decoder against FFmpeg
//! (vendor/ffmpeg-src).

#[path = "../icebreak-model/build/clang_cl.rs"]
mod clang_cl;

use clang_cl::use_clang_cl;

fn main() {
    for file in [
        "vp8.c",
        "h264.c",
        "clip.c",
        "decode.c",
        "no_ffmpeg.c",
        "av1.c",
        "video.c",
        "camera.cc",
        "hwenc.c",
        "hevc.c",
        "video_hevc.c",
        "video_hevc.h",
    ] {
        println!("cargo:rerun-if-changed=native/{file}");
    }
    let include = webrtc_sys_build::webrtc_dir().join("include");
    let third_party = include.join("third_party");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    // Windows captures through DirectShow, in the capture module of the
    // libwebrtc archive; Linux through PipeWire, in Rust.
    if target_os == "windows" {
        let mut camera = cc::Build::new();
        camera
            .cpp(true)
            .file("native/camera.cc")
            .include(&include)
            .include(third_party.join("abseil-cpp"))
            .include(third_party.join("libyuv/include"))
            .std("c++20")
            .flag("-Wno-deprecated-declarations")
            // libwebrtc's headers mark some pointers and not others.
            .flag("-Wno-nullability-completeness")
            .warnings(true);
        use_clang_cl(&mut camera);
        // The toolchain sets its own hardening mode.
        for (key, value) in webrtc_sys_build::webrtc_defines() {
            if key != "_LIBCPP_HARDENING_MODE" {
                camera.define(&key, value.as_deref());
            }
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
            .file("native/hevc.c")
            .file("native/video_hevc.c")
            .warnings(true);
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
    // x264-src's build script hands over its headers' folder, off Linux:
    // Linux encodes H264 on a GPU only.
    if let Some(x264) = std::env::var_os("DEP_X264_INCLUDE") {
        codecs.file("native/h264.c").include(x264);
        println!("cargo:rustc-cfg=x264");
    }
    codecs
        .file("native/vp8.c")
        .file("native/clip.c")
        .file("native/av1.c")
        .include(third_party.join("libvpx/source/libvpx"))
        .include(third_party.join("ffmpeg"))
        .include(third_party.join("dav1d/libdav1d/include"))
        .include(third_party.join("libyuv/include"))
        // FFmpeg's configuration for the Chrome build libwebrtc uses.
        .include(third_party.join(format!("ffmpeg/chromium/config/Chrome/{os}/{arch}")))
        .warnings(true);
    use_clang_cl(&mut codecs);
    // Android's libwebrtc archive has no FFmpeg, which decode.c and video.c
    // call: no_ffmpeg.c has their functions, with nothing to decode or read.
    if target_os == "android" {
        codecs.file("native/no_ffmpeg.c");
    } else {
        codecs.file("native/decode.c").file("native/video.c");
    }
    codecs.compile("icebreak_codecs");
}
