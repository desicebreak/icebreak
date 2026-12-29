use super::*;

impl Dave {
    pub fn new(user_id: u64, channel_id: u64) -> Self {
        Self {
            user_id,
            channel_id,
            session: None,
            version: 0,
            pending: HashMap::new(),
            users: HashSet::from([user_id]),
            keyless: false,
            unreadable: None,
        }
    }

    /// Who the voice server says is connected, this account too.
    pub fn users(&self) -> &HashSet<u64> {
        &self.users
    }

    /// Nobody else is connected, so there's no one to share a key with: the
    /// voice server starts the group once someone joins.
    pub fn alone(&self) -> bool {
        self.users.iter().all(|&user| user == self.user_id)
    }

    /// Someone the voice server says is in the stream: a stream server
    /// announces its streamer through video attributes rather than op 11.
    pub fn recognise(&mut self, user: u64) {
        self.users.insert(user);
    }

    /// Starts with the protocol version from the session description.
    pub fn start(&mut self, version: u16) -> Vec<Out> {
        self.version = version;
        self.reinit()
    }

    /// Whether frames wait for a key: a group that had one was made anew, as
    /// when the last viewer leaves a stream. They're dropped, never sent in
    /// the clear.
    fn waits_for_key(&mut self) -> bool {
        let keyless = self.version != 0
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.is_ready() && !session.can_encrypt());
        if keyless && !self.keyless {
            tracing::info!("the new DAVE group has no key yet; holding frames until it does");
        }
        self.keyless = keyless;
        keyless
    }

    /// Encrypts a video frame once the group is ready. Until then frames go
    /// out as they are, as Discord's clients send audio, and receivers pass them
    /// through during the transition. None when a ready group couldn't
    /// encrypt it, or has no key ([`Self::waits_for_key`]): the frame is dropped rather than sent in the clear.
    pub fn encrypt<'a>(&mut self, codec: rtp::Codec, frame: &'a [u8]) -> Option<Cow<'a, [u8]>> {
        let codec = match codec {
            rtp::Codec::Vp8 => Codec::VP8,
            rtp::Codec::Vp9 => Codec::VP9,
            rtp::Codec::H264 => Codec::H264,
            rtp::Codec::H265 => Codec::H265,
            rtp::Codec::Av1 => Codec::AV1,
        };
        if self.waits_for_key() {
            return None;
        }
        if self.version != 0
            && let Some(session) = self.session.as_mut()
            && session.is_ready()
        {
            return match session.encrypt(MediaType::VIDEO, codec, frame) {
                Ok(encrypted) => Some(encrypted),
                Err(error) => {
                    tracing::warn!(?error, "could not end-to-end encrypt a frame");
                    None
                }
            };
        }
        Some(Cow::Borrowed(frame))
    }

    /// End-to-end encrypts an Opus frame once the group is ready, as
    /// [`Self::encrypt`] does video. A frame that crosses in the clear is the
    /// caller's own bytes rather than a copy of them: a call and a stream send
    /// a frame every 20 ms, and most of the frames this is asked about have
    /// nothing to encrypt.
    pub fn encrypt_opus<'a>(&mut self, frame: &'a [u8]) -> Option<Cow<'a, [u8]>> {
        if self.waits_for_key() {
            return None;
        }
        if self.version != 0
            && let Some(session) = self.session.as_mut()
            && session.is_ready()
        {
            return match session.encrypt_opus(frame) {
                Ok(encrypted) => Some(encrypted),
                Err(error) => {
                    tracing::warn!(?error, "could not end-to-end encrypt sound");
                    None
                }
            };
        }
        Some(Cow::Borrowed(frame))
    }

    /// Decrypts a received frame from `sender`. Before the group is ready,
    /// frames without DAVE's marker pass through, as Discord's clients allow;
    /// once it is, only during a transition, which the session times, so the
    /// voice server can't slip unencrypted frames into an encrypted call.
    /// Frames that can't be decrypted are dropped. A frame that needed no
    /// decrypting comes back as it came, in the caller's own buffer.
    pub fn decrypt(&mut self, sender: u64, frame: Vec<u8>) -> Option<Vec<u8>> {
        match self.decrypt_media(sender, MediaType::VIDEO, &frame)? {
            Cow::Owned(decrypted) => Some(decrypted),
            Cow::Borrowed(_) => Some(frame),
        }
    }

    /// Decrypts a received Opus frame from `sender`, as [`Self::decrypt`]
    /// does video, and hands back the caller's own bytes when there's nothing
    /// to decrypt: a call's packets come hundreds a second, and one that
    /// crosses in the clear needs no buffer of its own.
    pub fn decrypt_opus<'a>(&mut self, sender: u64, frame: &'a [u8]) -> Option<Cow<'a, [u8]>> {
        self.decrypt_media(sender, MediaType::AUDIO, frame)
    }
    pub(super) fn decrypt_media<'a>(
        &mut self,
        sender: u64,
        media: MediaType,
        frame: &'a [u8],
    ) -> Option<Cow<'a, [u8]>> {
        // https://daveprotocol.com/#protocol-frame-check: a tag, a size
        // byte and the magic marker at least.
        if self.version == 0 {
            return Some(Cow::Borrowed(frame));
        }
        let Some(session) = self.session.as_mut().filter(|session| session.is_ready()) else {
            if frame.len() < 11 || !frame.ends_with(&[0xfa, 0xfa]) {
                return Some(Cow::Borrowed(frame));
            }
            self.unreadable = Some("not in the group yet".to_owned());
            return None;
        };
        match session.decrypt(sender, media, frame) {
            Ok(decrypted) => Some(Cow::Owned(decrypted)),
            Err(error) => {
                self.unreadable = Some(format!("{error:?}"));
                None
            }
        }
    }

    /// Whether frames leave end-to-end encrypted.
    pub fn encrypting(&self) -> bool {
        self.version != 0 && self.session.as_ref().is_some_and(DaveSession::can_encrypt)
    }

    /// The group's voice privacy code, 30 digits, which Discord's clients
    /// show so the people in a call can compare it, while frames leave
    /// end-to-end encrypted.
    pub fn privacy_code(&self) -> Option<&str> {
        self.session
            .as_ref()
            .filter(|_| self.encrypting())
            .and_then(DaveSession::voice_privacy_code)
    }

    /// Where the MLS handshake is, for the log: with the group's epoch and
    /// voice privacy code, which Discord's clients show in a call's
    /// encryption details, so the two ends can be compared.
    pub fn status(&self) -> String {
        match &self.session {
            _ if self.version == 0 => "off".to_owned(),
            Some(session) => format!(
                "{:?}, ready {}, epoch {}, code {}",
                session.status(),
                session.is_ready(),
                session.epoch().map_or(0, |epoch| epoch.as_u64()),
                session.voice_privacy_code().unwrap_or("none"),
            ),
            None => "no session".to_owned(),
        }
    }

    pub fn handle(&mut self, event: Event) -> Vec<Out> {
        match event {
            Event::ClientsConnect(event) => {
                self.users.extend(event.user_ids.iter().map(|user| user.0));
                vec![]
            }
            Event::ClientDisconnect(event) => {
                self.users.remove(&event.user_id.0);
                vec![]
            }
            Event::DavePrepareTransition(event) => {
                tracing::info!(
                    transition_id = event.transition_id,
                    version = event.protocol_version,
                    "DAVE prepares a transition"
                );
                self.prepare(event.transition_id, event.protocol_version)
                    .unwrap_or_else(|error| {
                        tracing::warn!(%error, "could not prepare DAVE transition");
                        vec![]
                    })
            }
            Event::DaveExecuteTransition(event) => {
                self.execute(event.transition_id);
                tracing::info!(
                    transition_id = event.transition_id,
                    dave = self.status(),
                    "DAVE executed a transition"
                );
                vec![]
            }
            Event::DavePrepareEpoch(event) if event.epoch == 1 => {
                tracing::info!(
                    version = event.protocol_version,
                    "DAVE starts a new group; sending a new key package"
                );
                self.version = event.protocol_version;
                self.reinit()
            }
            Event::DaveMlsExternalSender(event) => {
                if let Some(session) = self.session.as_mut()
                    && let Err(error) = session.set_external_sender(&event.external_sender)
                {
                    tracing::warn!(?error, "could not set the MLS external sender");
                }
                vec![]
            }
            Event::DaveMlsProposals(event) => {
                let operation = match event.operation_type {
                    DaveMlsProposalsOperationType::Append => ProposalsOperationType::APPEND,
                    DaveMlsProposalsOperationType::Revoke => ProposalsOperationType::REVOKE,
                };
                if operation == ProposalsOperationType::APPEND {
                    self.follow(proposals_group(&event.proposals));
                }
                let mut out = vec![];
                let users: Vec<u64> = self.users.iter().copied().collect();
                let result = self.session.as_mut().map(|session| {
                    session.process_proposals(operation, &event.proposals, Some(&users))
                });
                match result {
                    Some(Ok(Some(commit))) => {
                        tracing::info!(
                            welcome = commit.welcome.is_some(),
                            "committing DAVE proposals"
                        );
                        out.push(Out::Binary(Event::from(DaveMlsCommitWelcome {
                            commit: commit.commit,
                            welcome: commit.welcome,
                        })));
                    }
                    // Until the welcome arrives, proposals for the group
                    // others are in don't match Icebreak's empty one.
                    Some(Err(error))
                        if self
                            .session
                            .as_ref()
                            .is_some_and(|session| session.status() != SessionStatus::ACTIVE) =>
                    {
                        tracing::info!(?error, "DAVE proposals for a group Icebreak isn't in yet");
                    }
                    Some(Err(error)) => {
                        tracing::warn!(?error, "could not process MLS proposals");
                    }
                    _ => {}
                }
                out
            }
            Event::DaveMlsAnnounceCommitTransition(event) => {
                self.follow(message_group(&event.commit_message));
                let Some(session) = self.session.as_mut() else {
                    return vec![];
                };
                match session.process_commit(&event.commit_message) {
                    Ok(false) => vec![],
                    result => self.joined(
                        event.transition_id,
                        result.map(|_| ()).map_err(|error| error.to_string()),
                    ),
                }
            }
            Event::DaveMlsWelcome(event) => {
                let Some(session) = self.session.as_mut() else {
                    return vec![];
                };
                let users = self.users.iter().copied().collect::<Vec<_>>();
                let result = session.process_welcome(&event.welcome, Some(&users));
                self.joined(
                    event.transition_id,
                    result.map_err(|error| error.to_string()),
                )
            }
            _ => vec![],
        }
    }

    /// Moves to the group the voice server's messages name, when it isn't
    /// the guessed one. A stream's group isn't its voice channel's.
    pub(super) fn follow(&mut self, group: Option<u64>) {
        let Some(group) = group.filter(|&group| group != self.channel_id) else {
            return;
        };
        tracing::info!(
            group,
            guessed = self.channel_id,
            "the stream's DAVE group isn't the one guessed; moving to it"
        );
        self.channel_id = group;
        if let Some(session) = self.session.as_mut()
            && let Err(error) = session.set_channel_id(group)
        {
            tracing::warn!(?error, "could not move to the stream's DAVE group");
        }
    }

    /// After a commit or welcome: ready for the transition, or start over.
    pub(super) fn joined(&mut self, transition_id: u16, result: Result<(), String>) -> Vec<Out> {
        match result.and_then(|()| self.prepare(transition_id, self.version)) {
            Ok(messages) => messages,
            Err(error) => {
                tracing::warn!(%error, "MLS commit or welcome failed");
                let mut out = vec![Out::Json(Event::from(DaveMlsInvalidCommitWelcome {
                    transition_id,
                }))];
                out.extend(self.reinit());
                out
            }
        }
    }

    fn prepare(&mut self, id: u16, version: u16) -> Result<Vec<Out>, String> {
        if let Some(session) = self.session.as_mut() {
            session
                .prepare_transition(id, version)
                .map_err(|error| error.to_string())?;
        }
        // Transition zero takes effect inside prepare_transition.
        if id == 0 {
            self.version = version;
            Ok(vec![])
        } else {
            self.pending.insert(id, version);
            Ok(vec![self.ready(id, version)])
        }
    }

    pub(super) fn ready(&self, transition_id: u16, protocol_version: u16) -> Out {
        Out::Json(Event::from(DaveTransitionReady {
            transition_id,
            protocol_version,
        }))
    }

    pub(super) fn reinit(&mut self) -> Vec<Out> {
        self.pending.clear();
        let Some(version) = NonZeroU16::new(self.version) else {
            if let Some(session) = self.session.as_mut() {
                if let Err(error) = session.reset() {
                    tracing::warn!(?error, "could not reset the DAVE session");
                }
                session.set_passthrough_mode(true, Some(10));
            }
            return vec![];
        };
        let key_package = match self.session.as_mut() {
            Some(session) => session
                .reinit(version, self.user_id, self.channel_id, None)
                .map_err(|error| format!("{error:?}"))
                .and_then(|()| {
                    session
                        .create_key_package()
                        .map_err(|error| format!("{error:?}"))
                }),
            None => DaveSession::new(version, self.user_id, self.channel_id, None)
                .map_err(|error| format!("{error:?}"))
                .and_then(|mut session| {
                    let key_package = session
                        .create_key_package()
                        .map_err(|error| format!("{error:?}"));
                    self.session = Some(session);
                    key_package
                }),
        };
        match key_package {
            Ok(key_package) => vec![Out::Binary(Event::DaveMlsKeyPackage(DaveMlsKeyPackage {
                key_package,
            }))],
            Err(error) => {
                tracing::warn!(%error, "could not start the DAVE session");
                vec![]
            }
        }
    }

    pub(super) fn execute(&mut self, transition_id: u16) {
        let Some(version) = self.pending.remove(&transition_id) else {
            tracing::warn!(transition_id, "DAVE transition to an unknown id");
            return;
        };
        if let Some(session) = self.session.as_mut()
            && !matches!(session.execute_transition(transition_id), Ok(true))
        {
            tracing::warn!(transition_id, "could not execute DAVE transition");
            return;
        }
        let old = std::mem::replace(&mut self.version, version);
        // Upgraded from transport-only encryption: unencrypted frames pass
        // for libdave's transition expiry, 10 s, while senders switch. In
        // davey, as in libdave's decryptor, turning passthrough on ignores
        // the expiry and lasts until turned off; turning it off is what
        // keeps it for the expiry.
        if transition_id > 0
            && old == 0
            && version != 0
            && let Some(session) = self.session.as_mut()
        {
            session.set_passthrough_mode(true, None);
            session.set_passthrough_mode(false, Some(10));
        }
    }
}

/// The group the first of some appended proposals belongs to, as DAVE's
/// u64 id. Proposals are a length-prefixed run of MLS messages.
pub(super) fn proposals_group(proposals: &[u8]) -> Option<u64> {
    message_group(vector(proposals)?.0)
}

/// The group of an MLS message: a version, a wire format of 1 (a public
/// message, the only kind DAVE sends in the clear) and then the group id
/// (RFC 9420, 6 and 6.2).
pub(super) fn message_group(message: &[u8]) -> Option<u64> {
    let (version, rest) = message.split_first_chunk::<2>()?;
    let (format, rest) = rest.split_first_chunk::<2>()?;
    if u16::from_be_bytes(*version) != 1 || u16::from_be_bytes(*format) != 1 {
        return None;
    }
    let (group, _) = vector(rest)?;
    Some(u64::from_be_bytes(group.try_into().ok()?))
}

/// An MLS variable-length vector (RFC 9420, 2.1.2): its contents and what
/// follows.
pub(super) fn vector(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let first = *bytes.first()?;
    let prefix = 1usize << (first >> 6);
    if prefix > 4 || bytes.len() < prefix {
        return None;
    }
    let length = bytes[1..prefix]
        .iter()
        .fold(usize::from(first & 0x3f), |length, &byte| {
            length << 8 | usize::from(byte)
        });
    let rest = &bytes[prefix..];
    (rest.len() >= length).then(|| rest.split_at(length))
}
