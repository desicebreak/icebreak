//! Validates a fetched module before the parent is told it exists.
//!
//! Nothing here runs guest code: the bytes are checked as UTF-8 text and parsed
//! by QuickJS, which refuses a script with a syntax error and says where.
//!
//! The module is already in memory — the fetch read it out of a git object —
//! and is at most [`icebreak_plugin_api::limits::MAX_MODULE_BYTES`], so this
//! checks the bytes it was handed rather than reading a file a second time.

use anyhow::bail;

/// Refuses a module that isn't UTF-8 JavaScript that parses. `shown` is what
/// the manifest called it, for the sentence a person reads.
pub fn check(bytes: &[u8], shown: &str) -> anyhow::Result<()> {
    if bytes.contains(&0) {
        bail!("`{shown}` isn't a JavaScript file: it contains NUL bytes");
    }
    let source = std::str::from_utf8(bytes)
        .map_err(|_| anyhow::anyhow!("`{shown}` isn't UTF-8 JavaScript"))?;
    crate::runtime::check_syntax(source)
        .map_err(|error| anyhow::anyhow!("`{shown}` isn't valid JavaScript: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(bytes: &[u8]) -> String {
        let error = check(bytes, "plugin.js").unwrap_err().to_string();
        assert!(error.contains("plugin.js"), "{error}");
        error
    }

    #[test]
    fn a_script_is_parsed_and_never_run() {
        assert!(check(b"icebreak.register({ activate() {} });", "plugin.js").is_ok());
        assert!(check(b"for (;;) {}", "plugin.js").is_ok());
        assert!(check(b"throw new Error('ran');", "plugin.js").is_ok());
    }

    #[test]
    fn what_is_not_a_script_is_refused() {
        assert!(refused(b"\0asm\x01\0\0\0").contains("NUL"));
        assert!(refused(&[0xff, 0xfe, 0xfd]).contains("UTF-8"));
        assert!(refused(b"#!/bin/sh\necho hi\n").contains("valid JavaScript"));
        // The language plugins were written in before.
        assert!(refused(b"local M = {}\nreturn M\n").contains("valid JavaScript"));
        // A module: `icebreak.register` is a script's whole interface.
        assert!(refused(b"export default {};").contains("valid JavaScript"));
    }
}
