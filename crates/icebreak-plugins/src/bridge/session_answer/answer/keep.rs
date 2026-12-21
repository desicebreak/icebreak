use super::*;
use icebreak_plugins_store::registry::Entry;

impl Session {
    pub(super) fn answer_keep(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        call: HostCall,
        entry: &Entry,
    ) -> HostReturn {
        let storage_cap = entry.manifest.limits.storage_bytes;
        let method = call.method.as_str();
        match method {
            call::method::WINDOW_SET_TITLE => {
                let request: call::WindowTitle = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let suffix = match request.suffix.as_deref().map(str::trim) {
                    None | Some("") => None,
                    Some(words) => {
                        if words.chars().count() > call::WindowTitle::MAX_SUFFIX {
                            return HostReturn::Error {
                                message: format!(
                                    "the window's title takes at most {} characters from a plugin",
                                    call::WindowTitle::MAX_SUFFIX
                                ),
                            };
                        }
                        if let Err(why) = icebreak_plugin_api::text::check(words) {
                            return HostReturn::Error {
                                message: format!("those words can't go in the title: {why}"),
                            };
                        }
                        Some(words.to_owned())
                    }
                };
                shared.announce(Notice::WindowTitle {
                    plugin: plugin.clone(),
                    suffix,
                });
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            call::method::STORAGE_GET => {
                let request: StorageGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let value = shared.store().storage_get(plugin, &request.key);
                let value = value.unwrap_or(serde_json::Value::Null);
                // A value can be as large as the plugin's whole quota, and one
                // answer is one frame: the guest is told rather than handed
                // nothing, which would read as an absent key.
                let bytes = value.to_string().len();
                if bytes > icebreak_plugin_api::frame::MAX_FRAME - 4096 {
                    return HostReturn::Error {
                        message: format!(
                            "`{}` is {} bytes, and one answer carries at most {}: \
                             keep a value under that, or split it across keys",
                            request.key,
                            bytes,
                            icebreak_plugin_api::frame::MAX_FRAME - 4096
                        ),
                    };
                }
                HostReturn::Ok(value)
            }
            call::method::STORAGE_SET => {
                let request: StorageSet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                match shared
                    .store()
                    .storage_set(plugin, &request.key, request.value, storage_cap)
                {
                    Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                    Err(reason) => HostReturn::Denied { reason },
                }
            }
            call::method::STORAGE_DELETE => {
                let request: StorageGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                match shared.store().storage_delete(plugin, &request.key) {
                    Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                    Err(reason) => HostReturn::Denied { reason },
                }
            }
            call::method::STORAGE_LIST => {
                let request: StorageList = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let keys = shared.store().storage_list(plugin, &request.prefix);
                match serde_json::to_value(keys) {
                    Ok(value) => HostReturn::Ok(value),
                    Err(error) => HostReturn::Error {
                        message: format!("could not answer `{method}`: {error}"),
                    },
                }
            }
            // PLAN.md 10.4's last storage method: everything the plugin keeps,
            // gone, its quota with it. It takes no payload.
            call::method::STORAGE_CLEAR => {
                shared.store().storage_clear(plugin);
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            call::method::SETTINGS_GET => {
                let request: StorageGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let settings = shared.store().settings(plugin, &entry.manifest);
                match settings.get(&request.key) {
                    // A setting the manifest doesn't declare has no answer to
                    // give: an empty one would look like a value the person set.
                    Some(value) => HostReturn::Ok(value.clone()),
                    None => HostReturn::Error {
                        message: format!("{plugin} declares no setting named `{}`", request.key),
                    },
                }
            }
            // The settings file as it was saved, a key the manifest no longer
            // declares included; null for one never saved.
            call::method::SETTINGS_SAVED => {
                let request: StorageGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let path = shared.store().settings_path(plugin);
                let saved = icebreak_plugins_ui::settings::read_with_pending(&path);
                HostReturn::Ok(
                    saved
                        .as_ref()
                        .and_then(|saved| saved.get(&request.key))
                        .cloned()
                        .unwrap_or(serde_json::Value::Null),
                )
            }
            call::method::TIMERS_AFTER | call::method::TIMERS_EVERY => {
                let request: TimerRequest = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                self.set_timer(plugin, request, method == call::method::TIMERS_EVERY)
            }
            call::method::TIMERS_CANCEL => {
                let request: TimerCancel = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let key = TimerKey {
                    plugin: plugin.clone(),
                    tag: request.tag,
                };
                HostReturn::Ok(serde_json::Value::Bool(self.timers.remove(&key).is_some()))
            }
            call::method::PLUGIN_PUBLISH => self.publish(shared, plugin, call),
            call::method::PLUGIN_SUBSCRIBE => self.subscribe(shared, plugin, call),
            _ => HostReturn::Unsupported,
        }
    }
}
