use super::*;

mod app;
mod keep;
mod overlay;
mod preferences;
mod slots;

impl Session {
    pub(in super::super) fn answer(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        call: HostCall,
    ) -> HostReturn {
        // The powerful tier's reads and writes take the registry themselves,
        // so they go before the guard below is held.
        match call.method.as_str() {
            call::method::FS_LIST
            | call::method::FS_STAT
            | call::method::FS_READ
            | call::method::FS_WRITE => return self.files_call(shared, plugin, &call),
            call::method::NET_RESPOND => return self.respond(shared, plugin, &call),
            call::method::NET_SEND | call::method::NET_CLOSE => {
                return self.socket_call(shared, plugin, &call);
            }
            call::method::UPLOADS_READ
            | call::method::UPLOADS_WRITE
            | call::method::UPLOADS_FINISH => return upload_call(shared, plugin, &call),
            call::method::HTTP_READ | call::method::MICROPHONE_READ => {
                let request: call::BodyRead = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(&call.method, error),
                };
                return match shared.read_body(plugin, &request) {
                    Ok((piece, bytes, eof)) => answered(&call::UploadPiece {
                        data_base64: call::base64::encode(&piece),
                        offset: request.offset,
                        bytes,
                        eof,
                    }),
                    Err(message) => HostReturn::Error { message },
                };
            }
            call::method::HTTP_RELEASE => {
                let body = call
                    .payload
                    .get("body")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or_default();
                return HostReturn::Ok(serde_json::Value::Bool(shared.release_body(plugin, body)));
            }
            call::method::OAUTH_LOGOUT => {
                return super::super::session_oauth::oauth_logout(shared, plugin, &call);
            }
            // Kept here, beside the manifest's sounds the window asks for,
            // and read from the store, so before the registry's guard below.
            call::method::SOUNDS_REPLACE | call::method::SOUNDS_CLEAR => {
                return sounds_call(shared, plugin, &call);
            }
            _ => {}
        }
        let registry = shared.registry();
        let Some(entry) = registry.entry(plugin) else {
            return HostReturn::Error {
                message: format!("{plugin} isn't installed"),
            };
        };
        let permissions = &entry.manifest.permissions;
        let method = call.method.as_str();
        let capability = match method {
            call::method::STORAGE_GET
            | call::method::STORAGE_SET
            | call::method::STORAGE_DELETE
            | call::method::STORAGE_LIST
            | call::method::STORAGE_CLEAR => Some(Capability::Storage),
            // A read is a capability, and it is checked here rather than by
            // the method that answers it: a plugin that declares none of these
            // gets `denied` with the capability's name in the sentence.
            call::method::ROOMS_SELECTED | call::method::ROOMS_GET | call::method::ROOMS_LIST => {
                Some(Capability::ServersRead)
            }
            call::method::MESSAGES_GET | call::method::MESSAGES_HISTORY => {
                Some(Capability::MessagesRead)
            }
            call::method::PEOPLE_GET
            | call::method::PEOPLE_MEMBER
            | call::method::PEOPLE_MEMBERS => Some(Capability::PeopleRead),
            call::method::MEDIA_GET => Some(Capability::MediaRead),
            // Who is in the call and who is talking is what people do, read
            // the way presence is: a capability the review names.
            call::method::VOICE_STATE => Some(Capability::VoiceRead),
            // A plugin's slots, notices, toasts and dialogs need no
            // capability: each is the plugin's own surface and is drawn under
            // its name, so nothing it shows can pass for Icebreak's. `ui.modify`
            // is for changing Icebreak's own interface, which says so at
            // install in the danger tone; asking it for a panel made every
            // plugin that draws one look as though it rewrote the window.
            call::method::WINDOW_SET_TITLE => Some(Capability::WindowTitle),
            _ => None,
        };
        if let Some(capability) = capability
            && let Err(denial) = icebreak_plugins_store::permissions::check(permissions, capability)
        {
            return HostReturn::Denied {
                reason: denial.reason().to_owned(),
            };
        }
        match method {
            call::method::WINDOW_SET_TITLE
            | call::method::STORAGE_GET
            | call::method::STORAGE_SET
            | call::method::STORAGE_DELETE
            | call::method::STORAGE_LIST
            | call::method::STORAGE_CLEAR
            | call::method::SETTINGS_GET
            | call::method::SETTINGS_SAVED
            | call::method::TIMERS_AFTER
            | call::method::TIMERS_EVERY
            | call::method::TIMERS_CANCEL
            | call::method::PLUGIN_PUBLISH
            | call::method::PLUGIN_SUBSCRIBE => self.answer_keep(shared, plugin, call, entry),
            call::method::OVERLAY_SET
            | call::method::OVERLAY_CLEAR
            | call::method::OVERLAY_PICTURE
            | call::method::UI_REDECORATE
            | call::method::UI_REDECORATE_MEMBERS
            | call::method::UI_MARK_PLACE
            | call::method::UI_CLEAR_PLACES => self.answer_overlay(shared, plugin, call, entry),
            call::method::UI_PICKER_OPTIONS
            | call::method::UI_MEDIA_OPTIONS
            | call::method::VOICE_HIDE_VIDEO
            | call::method::UI_TIME_OPTIONS
            | call::method::MESSAGES_REVEAL_SPOILERS
            | call::method::UI_SET_SUGGESTIONS
            | call::method::IDENTITY_REFRESH => {
                self.answer_preferences(shared, plugin, call, entry)
            }
            call::method::APP_NOW
            | call::method::APP_VERSION
            | call::method::APP_LOCALE
            | call::method::APP_THEME_MODE
            | call::method::ACCOUNT_ME
            | call::method::ROOMS_SELECTED
            | call::method::ROOMS_GET
            | call::method::ROOMS_LIST
            | call::method::MESSAGES_GET
            | call::method::MESSAGES_HISTORY
            | call::method::PEOPLE_GET
            | call::method::PEOPLE_MEMBERS
            | call::method::PEOPLE_MEMBER => self.answer_app(shared, call, &entry.manifest),
            call::method::UI_SET_SLOT
            | call::method::UI_MARK_ROW
            | call::method::UI_CLEAR_ROWS
            | call::method::UI_CLEAR_SLOT
            | call::method::UI_NOTICE
            | call::method::UI_TOAST
            | call::method::UI_OPEN_DIALOG
            | call::method::MEDIA_GET
            | call::method::VOICE_STATE
            | call::method::ASSETS_LIST
            | call::method::ASSETS_GET => self.answer_slots(shared, plugin, call, entry),
            // Everything else is named in the contract so a plugin can
            // feature-detect it, and answers so rather than failing to link.
            _ => HostReturn::Unsupported,
        }
    }
}
