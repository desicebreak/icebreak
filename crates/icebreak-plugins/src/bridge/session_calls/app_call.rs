use super::*;

impl Session {
    // Give each helper a distinct range of application tickets. Only
    // calls leaving this session need it. The guest keeps its original ID.
    pub(in super::super) const CALL_RANGE: u64 = 1 << 40;

    /// Decode calls handled by the application. An unrecognized method or a
    /// cached media request stays in the bridge. Invalid payloads fail here.
    pub(super) fn app_call(
        &self,
        shared: &Shared,
        plugin: &PluginId,
        request: &HostCall,
    ) -> Result<Option<AppCall>, HostReturn> {
        let error = |message| HostReturn::Error { message };
        let app = match request.method.as_str() {
            call::method::MESSAGES_GET | call::method::MESSAGES_HISTORY => {
                let Some(read) = elsewhere(shared, request) else {
                    return Ok(None);
                };
                read
            }
            call::method::MESSAGES_SEND | call::method::MESSAGES_ATTACH => {
                let sent: SendMessage = parsed(request)?;
                if sent.files.len() + sent.attachments.len() > SendMessage::MAX_FILES {
                    return Err(HostReturn::Error {
                        message: format!(
                            "a message carries at most {} files, as Discord takes them",
                            SendMessage::MAX_FILES
                        ),
                    });
                }
                AppCall::Send {
                    room: sent.room,
                    body: sent.body,
                    files: self.attached(shared, plugin, &sent.files)?,
                    made: made_files(shared, plugin, &sent.attachments)?,
                    agent: false,
                }
            }
            call::method::ACTIVITY_SET => {
                let activity: icebreak_plugin_api::account::ActivitySet = parsed(request)?;
                activity.problems().map_err(error)?;
                AppCall::SetPluginActivity {
                    activity: Some(Box::new(activity)),
                }
            }
            call::method::ACTIVITY_CLEAR => AppCall::SetPluginActivity { activity: None },
            call::method::PROFILE_SET => {
                let profile: icebreak_plugin_api::account::ProfileSet = parsed(request)?;
                profile.problems().map_err(error)?;
                AppCall::SetProfile(profile)
            }
            call::method::MESSAGES_SEARCH => AppCall::Search(parsed(request)?),
            call::method::DRAFTS_LIST => AppCall::Drafts,
            call::method::ACCOUNT_SESSIONS => AppCall::Sessions,
            call::method::MICROPHONE_START => {
                let start = parsed::<Option<call::MicrophoneStart>>(request)?.unwrap_or_default();
                AppCall::Record {
                    format: start.format,
                    max_seconds: start.max_seconds,
                }
            }
            call::method::MICROPHONE_STOP => AppCall::RecordStop,
            call::method::VOICE_SETTINGS => AppCall::VoiceSettings,
            call::method::VOICE_SET => {
                let set: call::VoiceSet = parsed(request)?;
                set.check().map_err(error)?;
                AppCall::VoiceSet(set)
            }
            call::method::MICROPHONE_PLAY => {
                let play: call::MicrophonePlay = parsed(request)?;
                match play.recording.filter(|_| !play.stop) {
                    None => AppCall::PlayRecording {
                        path: None,
                        volume: None,
                    },
                    Some(id) => {
                        let (path, _, _) = shared.recording(plugin, id).map_err(error)?;
                        AppCall::PlayRecording {
                            path: Some(path),
                            volume: play.volume.map(|v| v.min(100)),
                        }
                    }
                }
            }
            call::method::SERVERS_DETAILS => {
                let asked: call::ServerDetails = parsed(request)?;
                AppCall::ServerDetails {
                    server: asked.server,
                }
            }
            call::method::GIFS_FAVOURITES => AppCall::FavouriteGifs,
            call::method::SERVERS_LIST => AppCall::Servers,
            call::method::SERVERS_FOLDERS => AppCall::Folders,
            call::method::DISCORD_MODERATE => AppCall::Moderate(parsed(request)?),
            call::method::SERVERS_ARRANGE => {
                let asked: call::ArrangeServers = parsed(request)?;
                AppCall::Arrange(asked.entries)
            }
            call::method::PEOPLE_PROFILE => {
                let asked: call::PeopleBadges = parsed(request)?;
                AppCall::Profile {
                    person: asked.person,
                    server: asked.server,
                }
            }
            call::method::PEOPLE_FRIENDS => AppCall::Relations { blocked: false },
            call::method::PEOPLE_BLOCKED => AppCall::Relations { blocked: true },
            call::method::SETTINGS_SET => {
                let set: call::SettingSet = parsed(request)?;
                AppCall::SetSetting {
                    key: set.key,
                    value: set.value,
                }
            }
            call::method::MESSAGES_RETAIN_STYLE => AppCall::RetainStyle(parsed(request)?),
            // A picture the store doesn't have yet, from Discord's CDN: the
            // application fetches it, through its own session, and answers
            // later. Anything the store holds, or any other address, is
            // answered here as before.
            call::method::MEDIA_GET => {
                let Some(url) = media_to_fetch(shared, request) else {
                    return Ok(None);
                };
                AppCall::MediaFetch { url }
            }
            call::method::PEOPLE_BADGES => {
                let asked: call::PeopleBadges = parsed(request)?;
                AppCall::Badges {
                    person: asked.person,
                    server: asked.server,
                }
            }
            call::method::MESSAGES_VOICE => {
                let voice: call::VoiceSend = parsed(request)?;
                let (path, duration_ms, waveform) =
                    shared.recording(plugin, voice.recording).map_err(error)?;
                AppCall::SendVoice {
                    room: voice.room,
                    path,
                    duration_ms,
                    waveform,
                }
            }
            call::method::RELATIONSHIPS_AFFINITIES => {
                AppCall::Affinities(parsed::<Option<_>>(request)?.unwrap_or_default())
            }
            spotify if call::method::SPOTIFY.contains(&spotify) => AppCall::Spotify(
                icebreak_plugin_api::account::SpotifyAction::of(spotify, &request.payload)
                    .map_err(error)?,
            ),
            call::method::MESSAGES_EDIT => {
                let edit: EditMessage = parsed(request)?;
                AppCall::Edit {
                    room: edit.room,
                    message: edit.message,
                    body: edit.body,
                }
            }
            call::method::MESSAGES_DELETE => {
                let deleted: MessageRef = parsed(request)?;
                AppCall::Delete {
                    room: deleted.room,
                    message: deleted.message,
                }
            }
            call::method::MESSAGES_REACT => {
                let react: ReactMessage = parsed(request)?;
                AppCall::React {
                    room: react.room,
                    message: react.message,
                    emoji: react.emoji,
                    add: react.add,
                }
            }
            call::method::MESSAGES_JUMP_TO => {
                let jump: MessageRef = parsed(request)?;
                AppCall::JumpTo {
                    room: jump.room,
                    message: jump.message,
                }
            }
            call::method::COMPOSER_GET_DRAFT => {
                let draft: DraftRequest = parsed(request)?;
                AppCall::GetDraft {
                    room: draft.room,
                    detail: draft.detail,
                }
            }
            call::method::COMPOSER_SET_DRAFT => {
                let draft: DraftRequest = parsed(request)?;
                AppCall::SetDraft {
                    room: draft.room,
                    body: draft.body.unwrap_or_default(),
                }
            }
            call::method::COMPOSER_INSERT => {
                let insert: InsertText = parsed(request)?;
                AppCall::Insert {
                    room: insert.room,
                    text: insert.text,
                }
            }
            call::method::NOTIFY_SEND => {
                let notify: NotifySend = parsed(request)?;
                let buttons = checked_buttons(&notify.buttons).map_err(error)?;
                // A button's press must reach the plugin, as a click does.
                let id = notify
                    .id
                    .or_else(|| (!buttons.is_empty()).then(String::new));
                AppCall::Notify {
                    text: notify.text,
                    click: icebreak_plugins_ui::ui::Click::asked(notify.room, id).map(Box::new),
                    buttons,
                }
            }
            call::method::CLIPBOARD_WRITE => {
                let copy: CopyText = parsed(request)?;
                if copy.text.len() > limits::MAX_CLIPBOARD_BYTES {
                    return Err(HostReturn::Error {
                        message: format!(
                            "`clipboard.write` takes at most {} bytes of text; this was {}",
                            limits::MAX_CLIPBOARD_BYTES,
                            copy.text.len()
                        ),
                    });
                }
                AppCall::Copy { text: copy.text }
            }
            call::method::OPEN_URL => {
                let open: OpenUrl = parsed(request)?;
                AppCall::Open { url: open.url }
            }
            call::method::DISCORD_SET_STATUS => {
                let set: SetStatus = parsed(request)?;
                AppCall::SetStatus { status: set.status }
            }
            call::method::DISCORD_SET_CUSTOM_STATUS => {
                let set: SetCustomStatus = parsed(request)?;
                AppCall::SetCustomStatus {
                    emoji: set.emoji,
                    text: set.text,
                    clear_after: set.clear_after,
                }
            }
            call::method::DISCORD_SET_ACTIVITY => {
                let set: SetActivity = parsed(request)?;
                AppCall::SetActivity {
                    enabled: set.enabled,
                }
            }
            // Nothing to read: clearing an activity has no argument.
            call::method::DISCORD_CLEAR_ACTIVITY => AppCall::SetActivity { enabled: false },
            call::method::DISCORD_MARK_READ => {
                let room: RoomGet = parsed(request)?;
                AppCall::MarkRead { room: room.room }
            }
            call::method::DISCORD_SET_MUTE => {
                let set: SetMute = parsed(request)?;
                AppCall::SetMute {
                    room: set.room,
                    muting: set.muting,
                }
            }
            call::method::DISCORD_OPEN_ROOM => {
                let room: RoomGet = parsed(request)?;
                AppCall::OpenRoom { room: room.room }
            }
            call::method::UI_OPEN_PROFILE => {
                let asked: call::OpenProfile = parsed(request)?;
                AppCall::OpenProfile {
                    person: asked.person,
                    server: asked.server,
                }
            }
            call::method::UI_OPEN_BESIDE => {
                let asked: call::OpenBeside = parsed(request)?;
                AppCall::OpenBeside { room: asked.room }
            }
            call::method::UI_CLOSE_BESIDE => AppCall::CloseBeside,
            call::method::VOICE_JOIN => {
                let asked: call::VoiceJoin = parsed(request)?;
                AppCall::VoiceJoin {
                    room: asked.room,
                    video: asked.video,
                }
            }
            call::method::VOICE_LEAVE => AppCall::VoiceLeave,
            call::method::DISCORD_INVITE => {
                let asked: call::InviteCode = parsed(request)?;
                AppCall::Invite { code: asked.code }
            }
            call::method::UI_OPEN_INVITE => {
                let asked: call::InviteCode = parsed(request)?;
                AppCall::OpenInvite { code: asked.code }
            }
            call::method::UI_SWAP_BESIDE => AppCall::SwapBeside,
            call::method::UI_OPEN_ROLE_SETTINGS => {
                let asked: call::OpenRoleSettings = parsed(request)?;
                AppCall::OpenRoleSettings {
                    server: asked.server,
                    role: asked.role,
                }
            }
            call::method::DISCORD_START_REPLY => {
                let asked: MessageRef = parsed(request)?;
                AppCall::StartReply {
                    room: asked.room,
                    message: asked.message,
                }
            }
            call::method::DISCORD_START_EDIT => {
                let asked: MessageRef = parsed(request)?;
                AppCall::StartEdit {
                    room: asked.room,
                    message: asked.message,
                }
            }
            call::method::DISCORD_REACTORS => {
                let asked: MessageRef = parsed(request)?;
                AppCall::Reactors {
                    room: asked.room,
                    message: asked.message,
                }
            }
            call::method::DISCORD_PAUSE_INVITES => {
                let asked: PauseInvites = parsed(request)?;
                AppCall::PauseInvites {
                    server: asked.server,
                    invites: asked.invites,
                    dms: asked.dms,
                    hours: asked.hours,
                }
            }
            // A picture a plugin brings is base64 inside the one frame the
            // call arrived in, so a picture over the cap is refused here
            // rather than carried, decoded and remembered.
            call::method::DISCORD_ADD_EMOJI => {
                let emoji: AddEmoji = parsed(request)?;
                let image = carried(
                    shared,
                    plugin,
                    &emoji.image_base64,
                    emoji.asset.as_deref(),
                    MAX_ADDED_EMOJI_BYTES,
                    Carried::Picture,
                )
                .map_err(error)?;
                AppCall::AddEmoji {
                    server: emoji.server,
                    name: emoji.name,
                    image,
                }
            }
            call::method::DISCORD_ADD_STICKER => {
                let sticker: AddSticker = parsed(request)?;
                let image = carried(
                    shared,
                    plugin,
                    &sticker.image_base64,
                    sticker.asset.as_deref(),
                    MAX_ADDED_STICKER_BYTES,
                    Carried::Picture,
                )
                .map_err(error)?;
                AppCall::AddSticker {
                    server: sticker.server,
                    name: sticker.name,
                    tags: sticker.tags,
                    description: sticker.description,
                    image,
                }
            }
            call::method::AUDIO_PLAY => {
                let PlaySound {
                    sound,
                    sound_base64,
                    asset,
                    body,
                    volume,
                } = parsed(request)?;
                if let Some(sound) = sound {
                    if !sound_base64.is_empty() || asset.is_some() || body.is_some() {
                        return Err(error(
                            "`audio.play` takes `sound_base64`, `asset`, `body` or `sound`, one of them".to_owned()
                        ));
                    }
                    if !LoadedSound::is_name(&sound) {
                        return Err(error(format!("`{sound}` isn't a name `audio.load` gives")));
                    }
                    AppCall::PlayLoaded { sound, volume }
                } else {
                    let sound = played_sound(shared, plugin, &sound_base64, asset.as_deref(), body)
                        .map_err(error)?;
                    AppCall::PlaySound { sound, volume }
                }
            }
            call::method::AUDIO_LOAD => {
                let load: LoadSound = parsed(request)?;
                let sound = played_sound(
                    shared,
                    plugin,
                    &load.sound_base64,
                    load.asset.as_deref(),
                    load.body,
                )
                .map_err(error)?;
                AppCall::LoadSound { sound }
            }
            call::method::AUDIO_SPEAK => {
                let speak: Speak = parsed(request)?;
                AppCall::Speak {
                    text: speak.text,
                    voice: speak.voice,
                    rate: speak.rate,
                    volume: speak.volume,
                }
            }
            // The bytes are the plugin's and the folder is the person's: the
            // name is checked to be a name and no path, the bytes to fit one
            // frame, and the application asks where they go.
            call::method::FILES_SAVE => {
                let save: SaveFile = parsed(request)?;
                let name = saved_name(&save.name).map_err(error)?;
                let bytes = match (save.text, save.bytes_base64) {
                    (Some(text), None) => text.into_bytes(),
                    (None, Some(encoded)) => {
                        brought(&encoded, limits::MAX_SAVED_FILE_BYTES).map_err(error)?
                    }
                    _ => {
                        return Err(error(
                            "`files.save` takes `text` or `bytes_base64`, and one of them"
                                .to_owned(),
                        ));
                    }
                };
                if bytes.len() > limits::MAX_SAVED_FILE_BYTES {
                    return Err(error(format!(
                        "`files.save` writes at most {} bytes, and this file is {}",
                        limits::MAX_SAVED_FILE_BYTES,
                        bytes.len()
                    )));
                }
                AppCall::SaveFile { name, bytes }
            }
            call::method::FILES_OPEN => {
                let mut open: call::OpenFile = parsed(request)?;
                open.title = open
                    .title
                    .map(|title| title.chars().filter(|c| !c.is_control()).take(80).collect());
                open.extensions.truncate(16);
                open.extensions.retain(|extension| {
                    (1..=12).contains(&extension.len())
                        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                });
                AppCall::OpenFile(open)
            }
            _ => match more_calls::parse(request) {
                Ok(call) => AppCall::More(call),
                Err(HostReturn::Unsupported) => return Ok(None),
                Err(answer) => return Err(answer),
            },
        };
        self.authorize(shared, plugin, app).map(Some)
    }
}
