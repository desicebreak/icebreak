//! A plugin's settings and storage, kept in this process so a read is
//! answered at once.
//!
//! A read used to be a round trip to the parent, answered `pending` when the
//! parent took longer than the sync wait to answer: under load a plugin read
//! a setting inside a hook and got its default. The parent now sends the
//! whole of both with [`ToHelper::Kept`](icebreak_plugin_api::message::ToHelper)
//! before it hands over a module and again whenever the person changes a
//! setting; the plugin's own writes still go to the parent, which owns the
//! file and the quota, and are mirrored here when the parent took them. A
//! posted write is mirrored at once; if the parent refuses it, it sends the
//! whole again, which takes the write back.

use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{
    HostCall, HostReturn, StorageGet, StorageList, StorageSet, method,
};
use serde_json::Value;

#[derive(Default)]
struct Kept {
    settings: serde_json::Map<String, Value>,
    /// None when the plugin may not keep anything, or keeps more than one
    /// frame carries: its reads then go to the parent as before.
    storage: Option<BTreeMap<String, Value>>,
    /// Posted writes the parent hasn't answered, by call id and in order: what
    /// the parent sends meanwhile was made without them.
    coming: Vec<(u64, HostCall)>,
}

static KEPT: LazyLock<Mutex<HashMap<PluginId, Kept>>> = LazyLock::new(Default::default);

fn kept() -> std::sync::MutexGuard<'static, HashMap<PluginId, Kept>> {
    KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What the parent sent: the plugin's settings, and its storage when this
/// process answers its reads.
pub fn keep(
    plugin: PluginId,
    settings: serde_json::Map<String, Value>,
    storage: Option<BTreeMap<String, Value>>,
) {
    let mut all = kept();
    let kept = all.entry(plugin).or_default();
    kept.settings = settings;
    kept.storage = storage;
    if let Some(storage) = &mut kept.storage {
        for (_, write) in &kept.coming {
            apply(storage, write);
        }
    }
}

/// Forgets a plugin that was unloaded.
pub fn forget(plugin: &PluginId) {
    kept().remove(plugin);
}

/// The answer to a read this process can give, or none to ask the parent.
pub fn read(plugin: &PluginId, call: &HostCall) -> Option<HostReturn> {
    let kept = kept();
    let kept = kept.get(plugin)?;
    match call.method.as_str() {
        method::SETTINGS_GET => {
            let key = call.parse::<StorageGet>().ok()?.key;
            Some(match kept.settings.get(&key) {
                Some(value) => HostReturn::Ok(value.clone()),
                None => HostReturn::Error {
                    message: format!("{plugin} declares no setting named `{key}`"),
                },
            })
        }
        method::STORAGE_GET => {
            let storage = kept.storage.as_ref()?;
            let key = call.parse::<StorageGet>().ok()?.key;
            let Some(value) = storage.get(&key) else {
                return Some(HostReturn::Ok(Value::Null));
            };
            // A value larger than one answer goes to the parent, which says so.
            if exceeds_json_bytes(value, icebreak_plugin_api::frame::MAX_FRAME - 4096) {
                return None;
            }
            Some(HostReturn::Ok(value.clone()))
        }
        method::STORAGE_LIST => {
            let storage = kept.storage.as_ref()?;
            let prefix = call.parse::<StorageList>().ok()?.prefix;
            let keys: Vec<Value> = storage
                .keys()
                .filter(|key| key.starts_with(&prefix))
                .map(|key| Value::String(key.clone()))
                .collect();
            Some(HostReturn::Ok(Value::Array(keys)))
        }
        _ => None,
    }
}

/// A write a plugin made, mirrored here once the parent took it, or will:
/// `pending` means it is on its way, and a refusal changes nothing.
pub fn wrote(plugin: &PluginId, call: &HostCall, answer: &HostReturn) {
    if !matches!(answer, HostReturn::Ok(_) | HostReturn::Pending { .. }) {
        return;
    }
    let mut kept = kept();
    let Some(storage) = kept.get_mut(plugin).and_then(|kept| kept.storage.as_mut()) else {
        return;
    };
    apply(storage, call);
}

/// A write a plugin posted, which it hears no answer to: it reads as written
/// from here on, unless the parent refuses it.
pub fn posted(plugin: &PluginId, id: u64, call: &HostCall) {
    let mut kept = kept();
    let Some(kept) = kept.get_mut(plugin) else {
        return;
    };
    let Some(storage) = &mut kept.storage else {
        return;
    };
    apply(storage, call);
    kept.coming.push((id, call.clone()));
}

/// The parent answered a call: if it was a posted write, it no longer has to
/// be added to what the parent sends.
pub fn answered(plugin: &PluginId, id: u64) {
    if let Some(kept) = kept().get_mut(plugin) {
        kept.coming.retain(|(coming, _)| *coming != id);
    }
}

fn apply(storage: &mut BTreeMap<String, Value>, call: &HostCall) {
    match call.method.as_str() {
        method::STORAGE_SET => {
            if let Ok(set) = call.parse::<StorageSet>() {
                storage.insert(set.key, set.value);
            }
        }
        method::STORAGE_DELETE => {
            if let Ok(gone) = call.parse::<StorageGet>() {
                storage.remove(&gone.key);
            }
        }
        method::STORAGE_CLEAR => storage.clear(),
        _ => {}
    }
}

struct CountWriter {
    count: usize,
    limit: usize,
}

impl std::io::Write for CountWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.count = self.count.saturating_add(buf.len());
        if self.count > self.limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "limit exceeded",
            ));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn exceeds_json_bytes(value: &Value, limit: usize) -> bool {
    let mut writer = CountWriter { count: 0, limit };
    serde_json::to_writer(&mut writer, value).is_err() || writer.count > limit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(method: &str, payload: Value) -> HostCall {
        HostCall {
            method: method.to_owned(),
            payload,
        }
    }

    #[test]
    fn reads_are_answered_here_and_writes_mirrored() {
        let plugin = PluginId::parse("com.example.kept").unwrap();
        let get = call(method::SETTINGS_GET, serde_json::json!({ "key": "volume" }));
        assert_eq!(read(&plugin, &get), None, "nothing kept: ask the parent");
        let mut settings = serde_json::Map::new();
        settings.insert("volume".into(), Value::from(3));
        keep(plugin.clone(), settings, Some(BTreeMap::new()));
        assert_eq!(read(&plugin, &get), Some(HostReturn::Ok(Value::from(3))));
        let unknown = call(method::SETTINGS_GET, serde_json::json!({ "key": "nope" }));
        assert!(matches!(
            read(&plugin, &unknown),
            Some(HostReturn::Error { .. })
        ));
        let stored = call(method::STORAGE_GET, serde_json::json!({ "key": "a" }));
        assert_eq!(
            read(&plugin, &stored),
            Some(HostReturn::Ok(Value::Null)),
            "an absent key is answered absent"
        );
        let set = call(
            method::STORAGE_SET,
            serde_json::json!({ "key": "a", "value": 1 }),
        );
        wrote(
            &plugin,
            &set,
            &HostReturn::Denied {
                reason: "full".into(),
            },
        );
        assert_eq!(
            read(&plugin, &stored),
            Some(HostReturn::Ok(Value::Null)),
            "a refused write changes nothing"
        );
        wrote(&plugin, &set, &HostReturn::Pending { tag: String::new() });
        assert_eq!(read(&plugin, &stored), Some(HostReturn::Ok(Value::from(1))));
        let list = call(method::STORAGE_LIST, serde_json::json!({}));
        assert_eq!(
            read(&plugin, &list),
            Some(HostReturn::Ok(serde_json::json!(["a"])))
        );
        forget(&plugin);
        assert_eq!(read(&plugin, &get), None);
    }

    #[test]
    fn a_posted_write_outlasts_what_the_parent_sent_before_reading_it() {
        let plugin = PluginId::parse("com.example.posted").unwrap();
        let set = |key: &str| {
            call(
                method::STORAGE_SET,
                serde_json::json!({ "key": key, "value": 1 }),
            )
        };
        let keys = || read(&plugin, &call(method::STORAGE_LIST, serde_json::json!({})));
        let resend = || keep(plugin.clone(), Default::default(), Some(BTreeMap::new()));
        resend();
        posted(&plugin, 1, &set("refused"));
        posted(&plugin, 2, &set("taken"));
        assert_eq!(
            keys(),
            Some(HostReturn::Ok(serde_json::json!(["refused", "taken"])))
        );
        // The parent refuses the first, and sends what it holds before it has
        // read the second.
        answered(&plugin, 1);
        resend();
        assert_eq!(keys(), Some(HostReturn::Ok(serde_json::json!(["taken"]))));
        forget(&plugin);
    }
}
