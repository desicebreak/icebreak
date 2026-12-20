//! Validates a fetched Luau module before the parent is told it exists.
//!
//! Nothing here runs guest code: the bytes are checked as UTF-8 text and
//! compiled with Luau's parser/compiler (`mlua::chunk::Compiler`). A binary
//! file, non-UTF-8 blob, or script with syntax errors is refused with the
//! compiler's diagnostic.
//!
//! The module is already in memory — the fetch read it out of a git object —
//! and is at most [`icebreak_plugin_api::limits::MAX_MODULE_BYTES`], so this
//! checks the bytes it was handed rather than reading a file a second time.

use anyhow::bail;
use mlua::chunk::Compiler;

/// Refuses a module that isn't valid UTF-8 Luau source that compiles cleanly.
/// `shown` is what the manifest called it, for the sentence a person reads.
pub fn check(bytes: &[u8], shown: &str) -> anyhow::Result<()> {
    if bytes.contains(&0) {
        bail!("`{shown}` isn't a Luau source file: it contains NUL bytes");
    }
    let source = std::str::from_utf8(bytes)
        .map_err(|_| anyhow::anyhow!("`{shown}` isn't UTF-8 Luau source"))?;
    Compiler::new()
        .compile(source)
        .map_err(|error| anyhow::anyhow!("`{shown}` isn't valid Luau: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_luau_module_is_accepted() {
        let source = br#"
local M = {}
function M.yf_activate(payload: string): string
    return '{"ok":true}'
end
return M
"#;
        assert!(check(source, "plugin.luau").is_ok());
    }

    #[test]
    fn wasm_binary_is_refused() {
        let error = check(b"\0asm\x01\0\0\0", "plugin.luau")
            .unwrap_err()
            .to_string();
        assert!(error.contains("plugin.luau"), "{error}");
        assert!(error.contains("NUL"), "{error}");
    }

    #[test]
    fn invalid_utf8_is_refused() {
        let error = check(&[0xff, 0xfe, 0xfd], "plugin.luau")
            .unwrap_err()
            .to_string();
        assert!(error.contains("UTF-8"), "{error}");
    }

    #[test]
    fn shell_script_or_syntax_error_is_refused() {
        let error = check(b"#!/bin/sh\necho hi\n", "plugin.luau")
            .unwrap_err()
            .to_string();
        assert!(error.contains("plugin.luau"), "{error}");
        assert!(error.contains("valid Luau"), "{error}");
    }
}
