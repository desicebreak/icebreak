use super::*;
use icebreak_plugins_store::registry::Entry;

impl Session {
    pub(super) fn answer_slots(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        call: HostCall,
        entry: &Entry,
    ) -> HostReturn {
        let permissions = &entry.manifest.permissions;
        let method = call.method.as_str();
        match method {
            call::method::UI_SET_SLOT => {
                let request: SetSlot = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                // A part's own slot is the plugin's only when its manifest
                // replaces that part, which the review listed.
                if let Some(part) = Slot::from_id(&request.slot).and_then(Slot::replaces)
                    && !entry
                        .manifest
                        .ui
                        .as_ref()
                        .is_some_and(|ui| ui.parts.replace.iter().any(|named| named == part.id()))
                {
                    return HostReturn::Denied {
                        reason: format!(
                            "`{}` draws in place of Icebreak's own, which needs `ui.modify` and \
                             the part in the manifest's `ui.parts.replace`",
                            request.slot
                        ),
                    };
                }
                self.paint_slot(shared, plugin, &entry.manifest.parts, request)
            }
            call::method::UI_MARK_ROW | call::method::UI_CLEAR_ROWS => {
                if let Err(denial) = icebreak_plugins_store::permissions::check(
                    permissions,
                    Capability::ChannelsDecorate,
                ) {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                if method == call::method::UI_CLEAR_ROWS {
                    let request: call::ClearRows = match call.parse() {
                        Ok(request) => request,
                        Err(error) => return wrong_payload(method, error),
                    };
                    self.clear_rows(plugin, request.room)
                } else {
                    let request: call::MarkRow = match call.parse() {
                        Ok(request) => request,
                        Err(error) => return wrong_payload(method, error),
                    };
                    // Sorting the DM list or renaming a row changes Icebreak's
                    // own list, which the review names as an interface change.
                    if (request.order.is_some()
                        || request.name.is_some()
                        || request.colour.is_some()
                        || request.section.is_some())
                        && icebreak_plugins_store::permissions::check(
                            permissions,
                            Capability::UiModify,
                        )
                        .is_err()
                    {
                        return HostReturn::Denied {
                            reason: "an order, a name, a colour or a section changes Icebreak's \
                                     own list, which needs `ui.modify`"
                                .to_owned(),
                        };
                    }
                    self.mark_row(plugin, request)
                }
            }
            call::method::UI_CLEAR_SLOT => {
                let request: ClearSlot = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                self.clear_paint(plugin, &request.slot, request.person)
            }
            call::method::UI_NOTICE => {
                let request: Line = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                if request.room.is_some() || request.id.is_some() || request.toast_only() {
                    return HostReturn::Error {
                        message: "a notice takes only text and icon; room, id, title, from, \
                                  avatar, person, message, timeout_ms, sticky and key are a \
                                  toast's (ui.toast)"
                            .to_owned(),
                    };
                }
                self.paint_line(
                    plugin,
                    &entry.manifest.parts,
                    Slot::Banner,
                    &request.text,
                    request.icon.as_deref().unwrap_or_default(),
                    None,
                )
            }
            call::method::UI_TOAST => {
                let request: Line = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                // A person named is shown as Icebreak knows them: what a
                // plugin is told of them is unchanged.
                let person = request
                    .person
                    .as_deref()
                    .filter(|person| !person.is_empty())
                    .and_then(|person| shared.world.person(person));
                self.toast_or_hold(shared, plugin, &entry.manifest.parts, request, person)
            }
            call::method::UI_OPEN_DIALOG => {
                let request: OpenDialog = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                // Keeping the person out of their own window is a grant of
                // its own, red in the review.
                if request.lock
                    && let Err(denial) =
                        icebreak_plugins_store::permissions::check(permissions, Capability::UiLock)
                {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                self.paint_slot_locked(
                    shared,
                    plugin,
                    &entry.manifest.parts,
                    SetSlot {
                        slot: Slot::Dialog.id().to_owned(),
                        tree: request.tree,
                        part: None,
                        person: None,
                    },
                    request.subject,
                    request.lock,
                )
            }
            call::method::MEDIA_GET => {
                let request: MediaGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                // The store is the application's, and a build without one
                // answers `unsupported` rather than pretending it has no
                // pictures: the difference matters to a plugin telling the two
                // builds apart.
                let pictures = shared
                    .pictures
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                match pictures {
                    Some(pictures) => {
                        icebreak_plugins_store::media::answer(pictures.as_ref(), &request.url)
                    }
                    None => HostReturn::Unsupported,
                }
            }
            call::method::VOICE_STATE => answered_option(shared.world.voice()),
            // A plugin's own assets need no capability: they are what its
            // package carried and the review listed, and nobody else's.
            call::method::ASSETS_LIST => match shared.asset_infos(plugin) {
                Ok(infos) => answered(infos),
                Err(message) => HostReturn::Error { message },
            },
            call::method::ASSETS_GET => {
                let request: icebreak_plugin_api::call::AssetGet = match call.parse() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                match shared.asset(plugin, &request.name) {
                    Ok((kind, bytes)) => answered(icebreak_plugin_api::call::AssetBytes {
                        name: request.name,
                        kind,
                        bytes: bytes.len() as u64,
                        bytes_base64: call::base64::encode(&bytes),
                    }),
                    Err(message) => HostReturn::Error { message },
                }
            }
            _ => HostReturn::Unsupported,
        }
    }
}
