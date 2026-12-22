//! Compiles the C shim over FFmpeg's hardware decoders (VA-API's on Linux,
//! Direct3D 11's on Windows), and the Vulkan encoder's convert pass from
//! WGSL to SPIR-V with Rune's compiler, as the features ask.

#[path = "../icebreak-model/build/clang_cl.rs"]
mod clang_cl;

fn main() {
    // Windows decodes where the vendored FFmpeg is built: on x86-64.
    println!("cargo::rustc-check-cfg=cfg(d3d11va)");
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if cfg!(feature = "d3d11va")
        && windows
        && std::env::var("DEP_FFMPEG_ENCODERS").as_deref() == Ok("1")
    {
        compile_d3d11va();
        println!("cargo::rustc-cfg=d3d11va");
    }
    if cfg!(feature = "vaapi") && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let file = "src/linux/vaapi/codec.c";
        println!("cargo::rerun-if-changed={file}");
        println!("cargo::rerun-if-env-changed=CROS_LIBVA_H_PATH");
        let mut build = cc::Build::new();
        if let Some(headers) = std::env::var_os("CROS_LIBVA_H_PATH") {
            build.include(headers);
        }
        for library in ["libavcodec", "libavutil"] {
            build.includes(
                pkg_config::probe_library(library)
                    .expect("FFmpeg headers")
                    .include_paths,
            );
        }
        build.file(file).compile("icebreak_vaapi");
    }
    #[cfg(feature = "vulkan")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        compile_convert();
    }
}

/// `decode.c` against the vendored FFmpeg's headers, its symbols renamed as
/// that build's are.
fn compile_d3d11va() {
    let file = "src/win/decode.c";
    println!("cargo::rerun-if-changed={file}");
    let folders = std::env::var_os("DEP_FFMPEG_INCLUDE").expect("ffmpeg-src's headers");
    let rename = std::env::var("DEP_FFMPEG_RENAME").expect("ffmpeg-src's renames");
    let mut build = cc::Build::new();
    clang_cl::use_clang_cl(&mut build);
    build.file(file).includes(std::env::split_paths(&folders));
    if build.get_compiler().is_like_msvc() {
        build.flag("/std:c17").flag(format!("/FI{rename}"));
    } else {
        build.flag("-std=c17").flag("-include").flag(&rename);
    }
    build.compile("icebreak_d3d11va");
}

/// Writes `convert.wgsl`, compiled with `sdr.wgsl` and with `tonemap.wgsl`,
/// to `$OUT_DIR/vulkan_convert.spv` and `vulkan_convert_hdr.spv`.
#[cfg(feature = "vulkan")]
fn compile_convert() {
    let read = |file: &str| {
        let path = format!("src/linux/vulkan/{file}");
        println!("cargo::rerun-if-changed={path}");
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{file}: {error}"))
    };
    let pass = read("convert.wgsl");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    for (shows, name) in [
        ("sdr.wgsl", "vulkan_convert.spv"),
        ("tonemap.wgsl", "vulkan_convert_hdr.spv"),
    ] {
        let source = format!("{pass}\n{}", read(shows));
        let words = rune_wgsl::compile_to_spv(&source, &rune_wgsl::spv::SpvOptions::default())
            .unwrap_or_else(|error| panic!("convert.wgsl with {shows}: {error:?}"));
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        std::fs::write(out.join(name), bytes).expect("OUT_DIR is writable");
    }
}
