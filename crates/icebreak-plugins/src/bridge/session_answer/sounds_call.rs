use super::*;

/// `sounds.replace` and `sounds.clear`, with `sounds.replace`.
pub(super) fn sounds_call(shared: &Shared, plugin: &PluginId, call: &HostCall) -> HostReturn {
    if let Err(answer) = shared.require(plugin, Capability::SoundsReplace) {
        return answer;
    }
    let done = HostReturn::Ok(serde_json::Value::Bool(true));
    if call.method == call::method::SOUNDS_CLEAR {
        return match call.parse::<call::SoundsClear>() {
            Ok(asked) => {
                shared.clear_sounds(plugin, asked.event.as_deref());
                done
            }
            Err(error) => wrong_payload(&call.method, error),
        };
    }
    match call.parse::<call::SoundsReplace>() {
        Ok(asked) => match shared.replace_sound(plugin, asked) {
            Ok(()) => done,
            Err(message) => HostReturn::Error { message },
        },
        Err(error) => wrong_payload(&call.method, error),
    }
}

/// `uploads.read`, `uploads.write` and `uploads.finish`: a file the
/// `attachment.pre_upload` chain holds, read in pieces, replaced, and let go.
/// Each needs `uploads.intercept`, which is what put the plugin in the chain,
/// and each is refused for a file that isn't this plugin's to touch.
pub(in super::super) fn upload_call(
    shared: &Shared,
    plugin: &PluginId,
    call: &HostCall,
) -> HostReturn {
    if let Err(answer) = shared.require(plugin, Capability::UploadsIntercept) {
        return answer;
    }
    let method = call.method.as_str();
    let failed = |message: String| HostReturn::Error { message };
    match method {
        call::method::UPLOADS_READ => {
            let request: call::UploadRead = match call.parse() {
                Ok(request) => request,
                Err(error) => return wrong_payload(method, error),
            };
            match shared.uploads().read(plugin, &request) {
                Ok((piece, bytes, eof)) => answered(&call::UploadPiece {
                    data_base64: call::base64::encode(&piece),
                    offset: request.offset,
                    bytes,
                    eof,
                }),
                Err(message) => failed(message),
            }
        }
        call::method::UPLOADS_WRITE => {
            let request: call::UploadWrite = match call.parse() {
                Ok(request) => request,
                Err(error) => return wrong_payload(method, error),
            };
            let Some(bytes) = call::base64::decode(&request.data_base64) else {
                return failed("`data_base64` isn't base64".to_owned());
            };
            match shared
                .uploads()
                .write(plugin, request.upload, request.offset, &bytes)
            {
                Ok(written) => HostReturn::Ok(serde_json::json!({ "written": written })),
                Err(message) => failed(message),
            }
        }
        _ => {
            let request: call::UploadFinish = match call.parse() {
                Ok(request) => request,
                Err(error) => return wrong_payload(method, error),
            };
            let name = match request.name.as_deref().map(saved_name) {
                Some(Ok(name)) => Some(name),
                Some(Err(message)) => {
                    return failed(message.replace("`files.save` suggests", "an upload has"));
                }
                None => None,
            };
            let finished =
                shared
                    .uploads()
                    .finish(plugin, request.upload, request.send, name, request.insert);
            match finished {
                Ok(finished) => {
                    shared.announce(Notice::UploadFinished {
                        id: request.upload,
                        file: finished.file,
                        name: finished.name,
                        insert: finished.insert,
                    });
                    HostReturn::Ok(serde_json::Value::Bool(true))
                }
                Err(message) => failed(message),
            }
        }
    }
}

/// Why an overlay can't be drawn as asked: too many sprites or frames, a
/// picture that isn't one of the package's, or a size that isn't one.
pub(super) fn overlay_problems(
    layer: &call::OverlaySet,
    manifest: &icebreak_plugin_api::PluginManifest,
    held: &[(String, Arc<[u8]>)],
) -> Result<(), String> {
    if layer.sprites.len() > call::OverlaySet::MAX_SPRITES {
        return Err(format!(
            "an overlay draws at most {} sprites",
            call::OverlaySet::MAX_SPRITES
        ));
    }
    if layer.fps > call::OverlaySet::MAX_FPS {
        return Err(format!(
            "an overlay is asked for at most {} frames a second, the screen's pace",
            call::OverlaySet::MAX_FPS
        ));
    }
    for sprite in &layer.sprites {
        if !manifest.assets.contains_key(&sprite.image)
            && !held.iter().any(|(name, _)| *name == sprite.image)
        {
            return Err(format!(
                "`{}` isn't one of the manifest's `assets`",
                sprite.image
            ));
        }
        let finite = [sprite.x, sprite.y]
            .into_iter()
            .chain(sprite.width)
            .chain(sprite.height)
            .chain(sprite.opacity)
            .all(f32::is_finite);
        if !finite
            || sprite.width.is_some_and(|w| w < 0.0)
            || sprite.height.is_some_and(|h| h < 0.0)
        {
            return Err(format!(
                "sprite `{}` has a place or size that isn't a number",
                sprite.id
            ));
        }
    }
    Ok(())
}
