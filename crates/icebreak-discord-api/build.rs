fn main() {
    if std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        println!("cargo:rerun-if-changed=network_cost.c");
        println!("cargo:rustc-link-lib=framework=Network");
        cc::Build::new()
            .file("network_cost.c")
            .flag("-fblocks")
            .compile("network_cost");
    }
}
