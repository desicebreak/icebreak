use super::*;
use icebreak_plugins_store::registry::Entry;

impl Session {
    pub(super) fn answer_overlay(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        call: HostCall,
        entry: &Entry,
    ) -> HostReturn {
        let permissions = &entry.manifest.permissions;
        let method = call.method.as_str();
        match method {
            call::method::OVERLAY_SET | call::method::OVERLAY_CLEAR => {
                if let Err(denial) =
                    icebreak_plugins_store::permissions::check(permissions, Capability::Overlay)
                {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                // Its answer to a frame, or a change of its own: either way the
                // next frame may go.
                shared.overlay_waiting().remove(plugin);
                let layer = if method == call::method::OVERLAY_CLEAR {
                    None
                } else {
                    let layer: call::OverlaySet = match call.parse() {
                        Ok(layer) => layer,
                        Err(error) => return wrong_payload(method, error),
                    };
                    let held = shared
                        .overlay_pictures()
                        .get(plugin)
                        .cloned()
                        .unwrap_or_default();
                    if let Err(message) = overlay_problems(&layer, &entry.manifest, &held) {
                        return HostReturn::Error { message };
                    }
                    Some(layer)
                };
                shared.announce(Notice::Overlay {
                    plugin: plugin.clone(),
                    layer,
                });
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            call::method::OVERLAY_PICTURE => {
                if let Err(denial) =
                    icebreak_plugins_store::permissions::check(permissions, Capability::Overlay)
                {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                let request: call::OverlayPicture = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                let bytes = match call::base64::decode(&request.bytes_base64) {
                    Some(bytes) => bytes,
                    None => {
                        return HostReturn::Error {
                            message: "`bytes_base64` isn't base64".to_owned(),
                        };
                    }
                };
                if bytes.len() > call::OverlayPicture::MAX_BYTES {
                    return HostReturn::Error {
                        message: format!(
                            "an overlay's picture is at most {} bytes",
                            call::OverlayPicture::MAX_BYTES
                        ),
                    };
                }
                if !icebreak_plugin_api::assets::AssetKind::sniff(&bytes)
                    .is_some_and(|kind| kind.is_picture())
                {
                    return HostReturn::Error {
                        message: "those bytes aren't a PNG, JPEG, GIF or WebP picture".to_owned(),
                    };
                }
                let mut held = shared.overlay_pictures();
                let pictures = held.entry(plugin.clone()).or_default();
                // A new name each time, so a window that read the last one
                // under a name reads this one fresh.
                let next = pictures
                    .last()
                    .and_then(|(name, _)| name.strip_prefix("held:")?.parse::<u64>().ok())
                    .map_or(1, |last| last + 1);
                let name = format!("held:{next}");
                pictures.push((name.clone(), Arc::from(bytes)));
                if pictures.len() > call::OverlayPicture::MAX_HELD {
                    pictures.remove(0);
                }
                HostReturn::Ok(serde_json::json!({ "image": name }))
            }
            call::method::UI_REDECORATE => {
                // What was kept of its answers goes, and the rows on screen
                // ask again: a plugin whose answer changed (a review loaded,
                // a setting of its own) has no other way to say so.
                shared.decorated().forget(plugin);
                shared.announce(Notice::Redecorate {
                    plugin: plugin.clone(),
                });
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            call::method::UI_REDECORATE_MEMBERS => {
                // Its badges stay drawn until it answers again, so the list
                // doesn't blink; the people on screen are asked again.
                shared.announce(Notice::RedecorateMembers {
                    plugin: plugin.clone(),
                });
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            call::method::UI_MARK_PLACE => match call.parse::<call::MarkPlace>() {
                Ok(request) => {
                    let actions: Vec<String> = entry
                        .manifest
                        .rail_items
                        .iter()
                        .map(|item| item.action.clone())
                        .collect();
                    self.mark_place(plugin, permissions, &actions, request)
                }
                Err(error) => wrong_payload(method, error),
            },
            call::method::UI_CLEAR_PLACES => match call.parse::<call::ClearPlaces>() {
                Ok(request) => self.clear_places(plugin, request),
                Err(error) => wrong_payload(method, error),
            },
            _ => HostReturn::Unsupported,
        }
    }
}
