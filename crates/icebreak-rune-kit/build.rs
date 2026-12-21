//! Names the `desktop` cfg: everything but Android and iOS, where the system
//! has no tray, single instance, login item or crash dialog of Icebreak's own.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(desktop)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if !matches!(os.as_str(), "android" | "ios") {
        println!("cargo::rustc-cfg=desktop");
    }
}
