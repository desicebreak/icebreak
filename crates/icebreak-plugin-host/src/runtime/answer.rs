//! What crosses between a guest and the helper: payloads, answers, and the
//! faults that say why neither came.

use serde::Serialize;
use serde::de::DeserializeOwned;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::{Fault, FaultKind};

/// The longest reason a fault carries: a sentence for a person, not a dump.
const MAX_REASON_BYTES: usize = 1024;

/// An export as its author wrote it: `hook` for `ib_hook`.
pub(super) fn shown(export: &str) -> &str {
    match export {
        "" => "script",
        _ => export.strip_prefix("ib_").unwrap_or(export),
    }
}

pub(super) fn read_answer<T: DeserializeOwned>(
    plugin: &PluginId,
    export: &str,
    bytes: &[u8],
    cap: usize,
) -> Result<T, Fault> {
    if bytes.len() > cap {
        return Err(Fault {
            kind: FaultKind::BadAnswer,
            reason: format!(
                "`{plugin}`'s {} answered {} bytes, over its {cap}",
                shown(export),
                bytes.len()
            ),
        });
    }
    serde_json::from_slice(bytes).map_err(|error| Fault {
        kind: FaultKind::BadAnswer,
        reason: format!(
            "`{plugin}`'s {} answered something else than the ABI says: {error}",
            shown(export)
        ),
    })
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, Fault> {
    serde_json::to_vec(value).map_err(|error| Fault {
        kind: FaultKind::BadAnswer,
        reason: format!("a payload couldn't be written as JSON: {error}"),
    })
}

pub(super) fn bad_module(reason: String) -> Fault {
    Fault {
        kind: FaultKind::BadModule,
        reason,
    }
}

pub(super) fn not_loaded(plugin: &PluginId) -> Fault {
    bad_module(format!("`{plugin}` was never loaded"))
}

pub(super) fn cut(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

pub(super) fn summarize(reason: String) -> String {
    let truncated = reason.len() > MAX_REASON_BYTES;
    let mut reason = cut(reason, MAX_REASON_BYTES);
    if truncated {
        reason.push('…');
    }
    reason
}
