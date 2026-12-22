use super::*;

impl Session {
    /// Check the call against the installed plugin and the current gesture
    /// before the application can act on its behalf.
    pub(super) fn authorize(
        &self,
        shared: &Shared,
        plugin: &PluginId,
        mut app: AppCall,
    ) -> Result<AppCall, HostReturn> {
        let registry = shared.registry();
        let Some(entry) = registry.entry(plugin) else {
            return Err(HostReturn::Error {
                message: format!("{plugin} isn't installed"),
            });
        };
        let permissions = &entry.manifest.permissions;
        if let Some(capability) = app_capability(&app)
            && let Err(denial) = icebreak_plugins_store::permissions::check(permissions, capability)
            && !app_also_allowed_by(&app).is_some_and(|other| permissions.allows(other))
        {
            return Err(HostReturn::Denied {
                reason: denial.reason().to_owned(),
            });
        }
        // An unfurl is Discord's servers opening each link as the account: the
        // links reach what `http.fetch` would, the listed hosts, or any with
        // `net.any` once the person allowed it.
        if let AppCall::More(super::super::more_calls::MoreCall::Unfurl { urls }) = &app
            && let Some(reason) = super::super::more_calls::unlisted_link(
                permissions,
                urls.iter().map(String::as_str),
            )
        {
            if !permissions.allows(Capability::NetAny) {
                return Err(HostReturn::Denied { reason });
            }
            self.powerful_gate(shared, plugin, permissions, Capability::NetAny)?;
        }
        if let Some(capability) = app_asks_first(&app) {
            self.powerful_gate(shared, plugin, permissions, capability)?;
        }
        // The desktop's notifications are the one surface a plugin posts to
        // that isn't Icebreak's own: a burst is held to a rate the daemon takes.
        if matches!(app, AppCall::Notify { .. }) && !shared.may_notify(plugin) {
            return Err(HostReturn::Denied {
                reason: format!(
                    "{plugin} is posting more than {NOTIFY_LIMIT} notifications in {window} \
                     seconds",
                    window = NOTIFY_WINDOW.as_secs()
                ),
            });
        }
        // A plugin's files go with a send, under the send's own rails below.
        if let AppCall::Send { made, .. } = &app
            && !made.is_empty()
            && let Err(denial) =
                icebreak_plugins_store::permissions::check(permissions, Capability::MessagesAttach)
        {
            return Err(HostReturn::Denied {
                reason: denial.reason().to_owned(),
            });
        }
        // §9.1's guard rails for sending: a person's action behind it, or the
        // capability that says the plugin sends on its own, and five sends in
        // any ten seconds either way. Editing, deleting and reacting act as
        // the person under the same `messages.send`, so they share the rails:
        // without them a plugin could delete every message a moderator can
        // reach, or react in a loop, with nobody at the keyboard.
        if matches!(
            app,
            AppCall::Send { .. }
                | AppCall::SendVoice { .. }
                | AppCall::Edit { .. }
                | AppCall::Delete { .. }
                | AppCall::React { .. }
        ) {
            let mut agent = false;
            // Editing, deleting or reacting to the person's own message just
            // after they sent one through this plugin's pre-send hook stands
            // behind that send, as a hook that tidies up after itself does.
            let own_after_send = shared.sent_through(plugin)
                && match &app {
                    AppCall::Edit { room, message, .. }
                    | AppCall::Delete { room, message }
                    | AppCall::React { room, message, .. } => shared
                        .world
                        .message(room, message)
                        .is_some_and(|view| view.author.own),
                    _ => false,
                };
            if !own_after_send
                && !shared.has_gesture(plugin)
                && !permissions.allows(Capability::MessagesSendBackground)
            {
                // An agent's send: no keystroke behind it, and the person said
                // in a red dialog that this plugin may, at the rate its
                // manifest names.
                if !permissions.allows(Capability::MessagesSendAgent) {
                    return Err(HostReturn::Denied {
                        reason: format!(
                            "{plugin} wants to send without you doing anything: that needs \
                             `messages.send.background` or `messages.send.agent`, and automated \
                             sending can get a Discord account banned"
                        ),
                    });
                }
                self.powerful_gate(shared, plugin, permissions, Capability::MessagesSendAgent)?;
                if !shared.may_send_as_agent(plugin, permissions.agent_per_minute()) {
                    return Err(HostReturn::Denied {
                        reason: format!(
                            "{plugin} is sending as an agent more than {} times a minute, the \
                             rate its manifest names",
                            permissions.agent_per_minute()
                        ),
                    });
                }
                agent = true;
            }
            if !shared.may_send(plugin) {
                return Err(HostReturn::Denied {
                    reason: format!(
                        "{plugin} is sending more than {SEND_LIMIT} messages in {window} seconds",
                        window = SEND_WINDOW.as_secs()
                    ),
                });
            }
            if agent {
                if let AppCall::Send { agent: marked, .. } = &mut app {
                    *marked = true;
                }
                shared.announce(Notice::AgentSent {
                    plugin: plugin.clone(),
                });
            }
        }
        // §9.1's scheme list, checked where the manifest is in hand.
        if let Err(reason) = opened_scheme_allowed(permissions, &app) {
            return Err(HostReturn::Denied {
                reason: format!("{plugin} wants to open {reason}"),
            });
        }
        // A navigation or compose action needs no capability, and does need a
        // person's own hand behind it: a plugin must not move the window or
        // start a reply while nobody is there.
        // A plugin with `startup.open` opens its room once as Icebreak starts.
        let at_start = matches!(
            app,
            AppCall::OpenRoom { .. }
                | AppCall::OpenBeside { .. }
                | AppCall::More(super::super::more_calls::MoreCall::UiOpenPage(_))
        ) && permissions.allows(Capability::StartupOpen)
            && !shared.has_gesture(plugin)
            && shared.startup_open(plugin);
        if needs_gesture(&app) && !at_start && !shared.has_gesture(plugin) {
            let what = if matches!(app, AppCall::SaveFile { .. }) {
                "open a save dialog"
            } else if matches!(app, AppCall::OpenFile(_)) {
                "open a file picker"
            } else if matches!(app, AppCall::Copy { .. }) {
                "write the clipboard"
            } else {
                "move the window or write the composer"
            };
            return Err(HostReturn::Denied {
                reason: format!(
                    "{plugin} wants to {what} without you doing anything: that needs a click \
                     of yours first"
                ),
            });
        }
        Ok(app)
    }

    /// Answers a guest's host call.
    ///
    /// `call` is the guest's own number for it, which the runtime handed out
    /// when `icebreak.call` answered `pending`: the answer goes back under it, and the
    /// runtime delivers it to the guest in its next event batch.
    ///
    /// `http.fetch` goes beside the conversation instead of inside it: a plugin
    /// waiting on the network must not stop events reaching the others.
    pub(in super::super) fn on_call(
        &mut self,
        shared: &Arc<Shared>,
        call: u64,
        plugin: PluginId,
        mut request: HostCall,
    ) {
        if icebreak_plugins_store::devtools::on() {
            let sent = serde_json::to_vec(&request.payload).map_or(0, |bytes| bytes.len());
            icebreak_plugins_store::devtools::called(plugin.as_str(), call, &request.method, sent);
        }
        if request.method == call::method::PLUGIN_CALL {
            self.call_plugin(shared, call, plugin, request);
            return;
        }
        // One shape of each id from here on: a plugin that kept a person as
        // `discord:<id>` or a server as `discord:<guild>` reaches the same
        // one every surface sends ("Ids" in docs/plugins/abi.md). A call to
        // another plugin is that plugin's payload and goes as written.
        icebreak_plugin_api::shapes::accept(&mut request.payload);
        // Check before a request can fetch a remote history page, prompt the
        // person, or reach the application. Plugin-to-plugin data is opaque.
        if let Some(room) = request
            .payload
            .get("room")
            .and_then(serde_json::Value::as_str)
        {
            let network = icebreak_plugins_store::networks::id_of(room);
            if shared
                .registry()
                .entry(&plugin)
                .is_some_and(|entry| !entry.manifest.works_on(network))
            {
                self.reply(
                    &plugin,
                    call,
                    HostReturn::Denied {
                        reason: format!("{plugin} does not support {network}"),
                    },
                );
                return;
            }
        }
        // A powerful ability's first use waits for the person's answer and
        // then goes on, rather than being refused and left to be tried again.
        if let Some(capability) = self.powerful_unasked(shared, &plugin, &request) {
            self.wait_for_powerful(shared, plugin, capability, call, request);
            return;
        }
        if request.method == call::method::HTTP_FETCH {
            self.fetch(shared, call, plugin, request);
            return;
        }
        if request.method == call::method::OAUTH_LOGIN
            || request.method == call::method::OAUTH_TOKEN
        {
            self.oauth(shared, call, plugin, request);
            return;
        }
        // The powerful tier's two calls that answer later: a picture decoded
        // off this task, and an endpoint whose requests are answers to come.
        if request.method == call::method::FS_THUMBNAIL {
            self.thumbnail(shared, call, plugin, request);
            return;
        }
        if request.method == call::method::NET_LISTEN {
            self.listen(shared, call, plugin);
            return;
        }
        if request.method == call::method::NET_CONNECT {
            self.connect(shared, call, plugin, request);
            return;
        }
        match self.app_call(shared, &plugin, &request) {
            Ok(Some(request)) => {
                if call >= Self::CALL_RANGE {
                    self.reply(
                        &plugin,
                        call,
                        HostReturn::Error {
                            message: "too many calls in this helper session".into(),
                        },
                    );
                    return;
                }
                shared.announce(Notice::Call {
                    plugin,
                    call: self.call_base + call,
                    request,
                });
                return;
            }
            Err(answer) => {
                if request.method == call::method::AUDIO_PLAY {
                    refused_sound(&plugin, &answer);
                }
                self.reply(&plugin, call, answer);
                return;
            }
            Ok(None) => {}
        }
        // Being told of a change is the one call whose answer only exists
        // later: the guest is answered `pending` now, and every change after it
        // travels under this id.
        if request.method == call::method::SETTINGS_ON_CHANGE {
            self.watch_settings(&plugin, call);
            return;
        }
        let writes = matches!(
            request.method.as_str(),
            call::method::STORAGE_SET | call::method::STORAGE_DELETE | call::method::STORAGE_CLEAR
        );
        let answer = self.answer(shared, &plugin, request);
        let refused = matches!(answer, HostReturn::Denied { .. } | HostReturn::Error { .. });
        self.reply(&plugin, call, answer);
        // The helper already shows the plugin what it wrote, so a write that
        // was refused is taken back by sending what is really kept.
        if writes && refused {
            self.send_kept(shared, &plugin);
        }
    }
}

/// A plugin's sound refused here (no `audio.play`, or bytes that aren't a sound
/// Icebreak carries) is said in the log: otherwise a plugin that plays nothing
/// looks the same as one that never asked.
pub(super) fn refused_sound(plugin: &PluginId, answer: &HostReturn) {
    let why = match answer {
        HostReturn::Denied { reason } => reason,
        HostReturn::Error { message } => message,
        _ => return,
    };
    tracing::warn!(%plugin, why = %why, "a plugin's sound was refused");
}

/// What kind of asset a call that carries bytes may name instead.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum Carried {
    Picture,
    Sound,
}

/// The bytes a call brought base64, or the ones of the asset it named instead:
/// one of the two, never both, and an asset of the kind the call uses.
pub(in super::super) fn carried(
    shared: &Shared,
    plugin: &PluginId,
    encoded: &str,
    asset: Option<&str>,
    cap: usize,
    kind: Carried,
) -> Result<Vec<u8>, String> {
    let Some(name) = asset else {
        return brought(encoded, cap);
    };
    if !encoded.is_empty() {
        return Err("this call names an asset and carries bytes too: one or the other".to_owned());
    }
    let (found, bytes) = shared.asset(plugin, name)?;
    let fits = match kind {
        Carried::Picture => found.is_picture(),
        Carried::Sound => found.is_sound(),
    };
    if !fits {
        return Err(format!(
            "the asset `{name}` is {found}, which this call doesn't take"
        ));
    }
    if bytes.len() > cap {
        return Err(format!(
            "the asset `{name}` is {} bytes, and {cap} is the most this call takes",
            bytes.len()
        ));
    }
    Ok(bytes)
}

/// The sound `audio.play` plays: bytes inside the call, up to what one call
/// can carry, or an asset or a kept body, which stay in Icebreak and so may be
/// as large as [`PlaySound::MAX_KEPT_BYTES`].
pub(super) fn played_sound(
    shared: &Shared,
    plugin: &PluginId,
    sound_base64: &str,
    asset: Option<&str>,
    body: Option<u64>,
) -> Result<Vec<u8>, String> {
    let Some(body) = body else {
        let cap = if asset.is_some() {
            PlaySound::MAX_KEPT_BYTES as usize
        } else {
            MAX_PLAYED_SOUND_BYTES
        };
        return carried(shared, plugin, sound_base64, asset, cap, Carried::Sound);
    };
    if !sound_base64.is_empty() || asset.is_some() {
        return Err("a sound is `sound_base64`, `asset` or `body`, one of them".to_owned());
    }
    shared.body_bytes(plugin, body, PlaySound::MAX_KEPT_BYTES)
}

/// The files a plugin made, that its package carries or that it fetched, for
/// a send: each a file name and no path, and one of bytes, an asset or a kept
/// body. Bytes come inside the call's one frame, so the frame is their cap; an
/// asset is read from the store, checked again as it is read; a body is read
/// from where `http.fetch` kept it, the plugin's own and at most a plugin's
/// largest file.
pub(super) fn made_files(
    shared: &Shared,
    plugin: &PluginId,
    attachments: &[call::Attachment],
) -> Result<Vec<crate::bridge::messages::MadeFile>, HostReturn> {
    attachments
        .iter()
        .map(|attachment| {
            let name = saved_name(&attachment.name).map_err(|message| HostReturn::Error {
                message: message.replace("`files.save` suggests", "an attachment has"),
            })?;
            let bytes = match (&attachment.bytes_base64, &attachment.asset, attachment.body) {
                (Some(encoded), None, None) => brought(encoded, frame::MAX_FRAME),
                (None, Some(asset), None) => shared.asset(plugin, asset).map(|(_, bytes)| bytes),
                (None, None, Some(body)) => {
                    shared.body_bytes(plugin, body, SendMessage::MAX_FILE_BYTES)
                }
                _ => Err(format!(
                    "the attachment `{name}` takes `bytes_base64`, `asset` or `body`, and one of them"
                )),
            }
            .map_err(|message| HostReturn::Error { message })?;
            Ok(crate::bridge::messages::MadeFile {
                name,
                bytes,
                spoiler: attachment.spoiler,
            })
        })
        .collect()
}

impl Session {
    /// The files a send carries, from the plugin's folder: `messages.attach`,
    /// at most ten, each resolved inside the folder and a file.
    pub(super) fn attached(
        &self,
        shared: &Shared,
        plugin: &PluginId,
        named: &[String],
    ) -> Result<Vec<std::path::PathBuf>, HostReturn> {
        if named.is_empty() {
            return Ok(Vec::new());
        }
        shared.require(plugin, Capability::MessagesAttach)?;
        let root = self.files_root(shared, plugin)?;
        named
            .iter()
            .map(|path| {
                root.file(path)
                    .map_err(|message| HostReturn::Error { message })
            })
            .collect()
    }
}

/// `messages.get` or `messages.history` about a Discord conversation that
/// isn't the one the window holds, as the call the application asks Discord.
pub(super) fn elsewhere(shared: &Shared, request: &HostCall) -> Option<AppCall> {
    // A zero-length page tells us if the timeline is open without copying a message.
    let held = |room: &str| shared.world.history(room, None, Some(0)).is_some();
    let discord = |room: &str| room.starts_with("discord:");
    match request.method.as_str() {
        call::method::MESSAGES_GET => {
            let asked: MessageGet = request.parse().ok()?;
            let wanted = discord(&asked.room) && !held(&asked.room);
            wanted.then_some(AppCall::Messages {
                room: asked.room,
                message: Some(asked.message),
                before: None,
                after: None,
                limit: None,
            })
        }
        call::method::MESSAGES_HISTORY => {
            let asked: call::MessageHistory = request.parse().ok()?;
            // A page going forward is Discord's: the timeline on screen holds
            // the newest messages, not those after an old one.
            let wanted = discord(&asked.room)
                && (!held(&asked.room) || asked.after.is_some())
                && !(asked.before.is_some() && asked.after.is_some());
            wanted.then_some(AppCall::Messages {
                room: asked.room,
                message: None,
                before: asked.before,
                after: asked.after,
                limit: asked.limit,
            })
        }
        _ => None,
    }
}

/// The address `media.get` asks for, when the store has nothing kept for it
/// and it is on Discord's CDN, which the application can fetch: an attachment
/// no conversation has shown yet, a text file, a sticker.
pub(super) fn media_to_fetch(shared: &Shared, request: &HostCall) -> Option<String> {
    let asked: MediaGet = request.parse().ok()?;
    let host = asked
        .url
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if !matches!(host, "cdn.discordapp.com" | "media.discordapp.net") {
        return None;
    }
    let pictures = shared
        .pictures
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()?;
    pictures.bytes(&asked.url).is_none().then_some(asked.url)
}

/// Buttons for a notification, from `notify.send` or a `notification_pre_show`
/// answer, checked: a few, each with an id and a line of words, refused whole
/// with the reason.
pub(in super::super) fn checked_buttons(
    buttons: &[icebreak_plugin_api::call::NotifyButton],
) -> Result<Vec<(String, String)>, String> {
    if buttons.len() > NotifySend::BUTTONS {
        return Err(format!(
            "a notification takes at most {} buttons",
            NotifySend::BUTTONS
        ));
    }
    buttons
        .iter()
        .map(|button| {
            let label = button.label.trim();
            if button.id.is_empty() || button.id.len() > 128 || button.id.contains('\u{1f}') {
                return Err("a notification button's id is 1 to 128 bytes".to_owned());
            }
            if label.is_empty() || label.chars().count() > NotifySend::LABEL_CHARS {
                return Err(format!(
                    "a notification button's words are 1 to {} characters",
                    NotifySend::LABEL_CHARS
                ));
            }
            icebreak_plugin_api::text::check(label)
                .map_err(|why| format!("a notification button's words: {why}"))?;
            Ok((button.id.clone(), label.to_owned()))
        })
        .collect()
}
