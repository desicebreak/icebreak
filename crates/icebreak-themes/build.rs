//! Lists `assets/themes/template/` for the theme scaffold.

use std::fmt::Write as _;
use std::{env, path::PathBuf};

fn main() {
    theme_template();
}

/// Lists `assets/themes/template/` for `icebreak theme new`, which writes a new
/// theme's folder from it: `OUT_DIR/theme_template.rs` holds each file's
/// path in the folder and its bytes.
fn theme_template() {
    let root =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/themes/template");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("assets/themes/template is there") {
            let path = entry.expect("assets/themes/template reads").path();
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else {
                let relative = path
                    .strip_prefix(&root)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                files.push((relative, path.canonicalize().unwrap()));
            }
        }
    }
    files.sort();
    let mut out = String::from(
        "/// `assets/themes/template/`'s files: each path in the folder and its bytes.\n",
    );
    out.push_str("pub(crate) const TEMPLATE: &[(&str, &[u8])] = &[\n");
    for (relative, path) in &files {
        let _ = writeln!(
            out,
            "    ({relative:?}, include_bytes!({:?})),",
            path.display().to_string()
        );
    }
    out.push_str("];\n");
    let target = PathBuf::from(env::var("OUT_DIR").unwrap()).join("theme_template.rs");
    std::fs::write(target, out).expect("OUT_DIR is writable");
}
