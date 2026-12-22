use super::*;

impl DaveSession {
  /// Prepare for a transition from [dave_protocol_prepare_transition (21)](https://daveprotocol.com/#dave_protocol_prepare_transition-21).
  /// This should be called after successfully processing a commit or welcome.
  pub fn prepare_transition(
    &mut self,
    transition_id: u16,
    protocol_version: u16,
  ) -> Result<(), TransitionError> {
    debug!("Preparing transition {transition_id} to protocol version {protocol_version}");

    if protocol_version == 0 {
      for decryptor in self.decryptors.values_mut() {
        decryptor.expire_key_ratchets();
      }
    } else if self.has_established_group() {
      self.update_ratchets()?;
    }

    if transition_id == 0 {
      self.apply_transition(protocol_version)?;
    } else {
      self
        .pending_transitions
        .insert(transition_id, protocol_version);
    }

    Ok(())
  }

  /// Execute a transition from [dave_protocol_execute_transition (22)](https://daveprotocol.com/#dave_protocol_execute_transition-22), switching the encryption key.
  /// Returns whether a prepared transition was executed.
  pub fn execute_transition(&mut self, transition_id: u16) -> Result<bool, TransitionError> {
    let Some(protocol_version) = self.pending_transitions.remove(&transition_id) else {
      debug!("No prepared transition to execute for {transition_id}");
      return Ok(false);
    };

    debug!("Executing transition {transition_id} to protocol version {protocol_version}");
    self.apply_transition(protocol_version)?;

    Ok(true)
  }

  fn apply_transition(&mut self, protocol_version: u16) -> Result<(), TransitionError> {
    if protocol_version == 0 {
      self.reset()?;
      self.encryptor.clear_key_ratchet();
      self.privacy_code.clear();
    } else if self.has_established_group() {
      let ratchet = self.get_key_ratchet(self.user_id())?;
      self.encryptor.set_key_ratchet(ratchet);
    } else {
      // Reinitialized with no group yet, so there is no key to encrypt with
      self.encryptor.clear_key_ratchet();
    }

    Ok(())
  }

  /// Whether the session has a group past epoch 0, which is only for the pending group.
  pub(super) fn has_established_group(&self) -> bool {
    self
      .group
      .as_ref()
      .is_some_and(|group| group.epoch().as_u64() != 0)
  }

  /// Get the verification code of another member of the group.
  /// This is the equivalent of `generateDisplayableCode(getPairwiseFingerprint(0, userId), 45, 5)`.
  /// See [Displayable Codes](https://daveprotocol.com/#displayable-codes) in the DAVE whitepaper.
  pub fn get_verification_code(&self, user_id: u64) -> Result<String, GetVerificationCodeError> {
    let fingerprints = self.get_key_fingerprint_pair(0, user_id)?;
    let output = pairwise_fingerprints_internal(fingerprints)?;
    let code = generate_displayable_code_internal(&output, 45, 5)?;
    Ok(code)
  }

  /// Create a pairwise fingerprint of you and another member.
  /// See [Verification Fingerprint](https://daveprotocol.com/#verification-fingerprint) in the DAVE whitepaper.
  pub fn get_pairwise_fingerprint(
    &self,
    version: u16,
    user_id: u64,
  ) -> Result<Vec<u8>, GetPairwiseFingerprintError> {
    let fingerprints = self.get_key_fingerprint_pair(version, user_id)?;
    let pairwise_fingerprint = pairwise_fingerprints_internal(fingerprints)?;

    Ok(pairwise_fingerprint)
  }

  /// Get a pair of key fingerprints, one local and one from a user.
  /// For internal use in creating pairwise fingerprints.
  pub fn get_key_fingerprint_pair(
    &self,
    version: u16,
    user_id: u64,
  ) -> Result<[Vec<u8>; 2], GetPairwiseFingerprintError> {
    if self.status == SessionStatus::PENDING {
      return Err(GetPairwiseFingerprintError::NoEstablishedGroup);
    }
    let Some(group) = &self.group else {
      return Err(GetPairwiseFingerprintError::NoEstablishedGroup);
    };

    let our_uid = self.user_id();
    let their_uid = user_id;

    let member = group.members().find(|member| {
      let uid = u64::from_be_bytes(
        member
          .credential
          .serialized_content()
          .try_into()
          .unwrap_or([0, 0, 0, 0, 0, 0, 0, 0]),
      );
      uid == their_uid
    });

    let Some(member) = member else {
      return Err(GetPairwiseFingerprintError::UserNotInGroup);
    };

    Ok([
      generate_key_fingerprint(version, self.signer.public(), our_uid)?,
      generate_key_fingerprint(version, &member.signature_key, their_uid)?,
    ])
  }

  /// Should only be called when the session has a group
  fn update_ratchets(&mut self) -> Result<(), UpdateRatchetsError> {
    let group = self
      .group
      .as_ref()
      .expect("update ratchets called without a group");
    debug!(
      "Updating MLS ratchets for {:?} users",
      group.members().count()
    );

    // Update decryptors
    for member in group.members() {
      let Ok(user_id_bytes) = TryInto::<[u8; 8]>::try_into(member.credential.serialized_content())
      else {
        warn!("Failed to get uid for member index {:?}", member.index);
        continue;
      };
      let uid = u64::from_be_bytes(user_id_bytes);

      // Exclude making a decryptor for ourselves
      if uid == self.user_id() {
        continue;
      }

      let ratchet = self.get_key_ratchet(uid)?;
      let passthrough_mode = self.passthrough_mode;
      let decryptor = self.decryptors.entry(uid).or_insert_with(|| {
        debug!("Creating decryptor for user {uid:?}");
        let mut decryptor = Decryptor::new();
        if passthrough_mode {
          decryptor.transition_to_passthrough_mode(true, 0);
        }
        decryptor
      });
      decryptor.transition_to_key_ratchet(ratchet);
    }

    // Remove old decryptors
    let current_members: Vec<u64> = group
      .members()
      .map(|member| {
        u64::from_be_bytes(
          member
            .credential
            .serialized_content()
            .try_into()
            .unwrap_or([0, 0, 0, 0, 0, 0, 0, 0]),
        )
      })
      .collect();
    self
      .decryptors
      .retain(|&uid, _| current_members.contains(&uid));

    // Update privacy code
    let old_code = self.privacy_code.clone();
    let epoch_authenticator = self.group.as_ref().unwrap().epoch_authenticator();
    self.privacy_code = generate_displayable_code_internal(epoch_authenticator.as_slice(), 30, 5)?;
    if self.privacy_code != old_code {
      debug!("New Voice Privacy Code: {:?}", self.privacy_code);
    }

    self.is_ready = true;

    Ok(())
  }

  /// See [Sender Key Derivation](https://daveprotocol.com/#sender-key-derivation).
  fn get_key_ratchet(&self, user_id: u64) -> Result<HashRatchet, UpdateRatchetsError> {
    if self.status == SessionStatus::PENDING {
      return Err(UpdateRatchetsError::NoEstablishedGroup);
    }
    let Some(group) = &self.group else {
      return Err(UpdateRatchetsError::NoEstablishedGroup);
    };

    let base_secret = group
      .export_secret(
        self.provider.crypto(),
        USER_MEDIA_KEY_BASE_LABEL,
        &user_id.to_le_bytes(),
        AES_GCM_128_KEY_BYTES,
      )
      .map_err(UpdateRatchetsError::ExportingSecretFailed)?;

    trace!("Got base secret for user {:?}", user_id);
    Ok(HashRatchet::new(base_secret))
  }

  /// End-to-end encrypt a packet.
  pub fn encrypt<'a>(
    &mut self,
    media_type: MediaType,
    codec: Codec,
    packet: &'a [u8],
  ) -> Result<Cow<'a, [u8]>, EncryptError> {
    if !self.is_ready {
      return Err(EncryptError::NotReady);
    }

    // Return the packet back to the client (passthrough) if the packet is an opus silence packet
    // This may change in the future, see: https://daveprotocol.com/#silence-packets
    if codec == Codec::OPUS && packet == OPUS_SILENCE_PACKET {
      return Ok(Cow::Borrowed(packet));
    }

    let mut encrypted_packet = Vec::new();
    self.encrypt_into(media_type, codec, packet, &mut encrypted_packet)?;

    Ok(Cow::Owned(encrypted_packet))
  }

  /// End-to-end encrypt a packet into a provided buffer, which is resized to fit the encrypted packet.
  pub fn encrypt_into(
    &mut self,
    media_type: MediaType,
    codec: Codec,
    packet: &[u8],
    encrypted_packet: &mut Vec<u8>,
  ) -> Result<(), EncryptError> {
    if !self.is_ready {
      return Err(EncryptError::NotReady);
    }

    // Return the packet back to the client (passthrough) if the packet is an opus silence packet
    // This may change in the future, see: https://daveprotocol.com/#silence-packets
    if codec == Codec::OPUS && packet == OPUS_SILENCE_PACKET {
      encrypted_packet.clear();
      encrypted_packet.extend_from_slice(packet);
      return Ok(());
    }

    match self
      .encryptor
      .encrypt_to_vec(&media_type, codec, packet, encrypted_packet)
    {
      Err(EncryptorEncryptError::MissingKeyRatchet) => Err(EncryptError::NotReady),
      result => Ok(result?),
    }
  }

  /// End-to-end encrypt an opus packet.
  /// This is the shorthand for `encrypt(MediaType.AUDIO, Codec.OPUS, packet)`
  pub fn encrypt_opus<'a>(&mut self, packet: &'a [u8]) -> Result<Cow<'a, [u8]>, EncryptError> {
    self.encrypt(MediaType::AUDIO, Codec::OPUS, packet)
  }

  /// Get encryption stats.
  pub fn get_encryption_stats(&self, media_type: Option<MediaType>) -> Option<&EncryptionStats> {
    Some(&self.encryptor.stats[media_type.unwrap_or(MediaType::AUDIO) as usize])
  }

  /// Decrypt an end-to-end encrypted packet.
  pub fn decrypt(
    &mut self,
    user_id: u64,
    media_type: MediaType,
    packet: &[u8],
  ) -> Result<Vec<u8>, DecryptError> {
    let mut frame = vec![0u8; Decryptor::get_max_plaintext_byte_size(media_type, packet.len())];
    let frame_length = self.decrypt_into(user_id, media_type, packet, &mut frame)?;

    frame.truncate(frame_length);
    Ok(frame)
  }

  /// Decrypt an end-to-end encrypted packet into a provided buffer, returning the number of bytes written.
  /// To keep parity with libdave, this writes as much as the buffer allows,
  /// the provided buffer should at least be the length of the encrypted packet.
  pub fn decrypt_into(
    &mut self,
    user_id: u64,
    media_type: MediaType,
    packet: &[u8],
    frame: &mut [u8],
  ) -> Result<usize, DecryptError> {
    let Some(decryptor) = self.decryptors.get_mut(&user_id) else {
      return Err(DecryptError::NoDecryptorForUser);
    };

    Ok(decryptor.decrypt(media_type, packet, frame)?)
  }

  /// Get decryption stats.
  pub fn get_decryption_stats(
    &self,
    user_id: u64,
    media_type: MediaType,
  ) -> Result<Option<&DecryptionStats>, NoDecryptorForUser> {
    let Some(decryptor) = self.decryptors.get(&user_id) else {
      return Err(NoDecryptorForUser);
    };

    Ok(Some(&decryptor.stats[media_type as usize]))
  }

  /// Get the IDs of the users in the current group. None will be returned if there is no group.
  pub fn get_user_ids(&self) -> Option<Vec<u64>> {
    self.group.as_ref().map(|group| {
      group
        .members()
        .map(|member| {
          u64::from_be_bytes(
            member
              .credential
              .serialized_content()
              .try_into()
              .unwrap_or([0, 0, 0, 0, 0, 0, 0, 0]),
          )
        })
        .collect()
    })
  }

  /// Check whether a user's key ratchet is in passthrough mode
  pub fn can_passthrough(&self, user_id: u64) -> bool {
    let Some(decryptor) = self.decryptors.get(&user_id) else {
      return false;
    };

    decryptor.can_passthrough()
  }

  /// Set whether passthrough mode is enabled on all decryptors. The transition expiry (in seconds) when disabling passthrough mode defaults to 10 seconds
  /// Enabling passthrough mode allows unencrypted frames until it is disabled, and also applies to decryptors created afterwards.
  pub fn set_passthrough_mode(&mut self, passthrough_mode: bool, transition_expiry: Option<u32>) {
    self.passthrough_mode = passthrough_mode;
    for decryptor in self.decryptors.values_mut() {
      decryptor
        .transition_to_passthrough_mode(passthrough_mode, transition_expiry.unwrap_or(10) as usize);
    }
  }
}
