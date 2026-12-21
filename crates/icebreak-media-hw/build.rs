//! Compiles the Vulkan encoder's convert pass from WGSL to SPIR-V, with
//! Rune's compiler, when the `vulkan` feature builds it.

fn main() {
    #[cfg(feature = "vulkan")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        compile_convert();
    }
}

/// Writes `convert.wgsl`, compiled, to `$OUT_DIR/vulkan_convert.spv`.
#[cfg(feature = "vulkan")]
fn compile_convert() {
    println!("cargo::rerun-if-changed=src/linux/vulkan/convert.wgsl");
    let source =
        std::fs::read_to_string("src/linux/vulkan/convert.wgsl").expect("convert.wgsl is there");
    let words = rune_wgsl::compile_to_spv(&source, &rune_wgsl::spv::SpvOptions::default())
        .unwrap_or_else(|error| panic!("convert.wgsl doesn't compile: {error:?}"));
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    std::fs::write(out.join("vulkan_convert.spv"), bytes).expect("OUT_DIR is writable");
}
