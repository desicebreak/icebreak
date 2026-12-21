#[cfg(feature = "napi")]
use napi_derive::napi;
use num_derive::FromPrimitive;
use openmls::{
  group::{ProcessMessageError, *},
  prelude::{hash_ref::ProposalRef, tls_codec::Serialize, *},
  schedule::EpochAuthenticator,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::storage::StorageProvider;
#[cfg(feature = "pyo3")]
use pyo3::prelude::*;
use std::{
  borrow::Cow,
  collections::{HashMap, HashSet},
  fmt::Debug,
  num::NonZeroU16,
  sync::PoisonError,
};
use tracing::{debug, trace, warn};
use zeroize::Zeroize;

use crate::{
  errors::*, generate_key_fingerprint, pairwise_fingerprints_internal,
  signing_key_pair::SigningKeyPair,
};

use super::{
  cryptor::{
    AES_GCM_128_KEY_BYTES, Codec, MediaType, OPUS_SILENCE_PACKET,
    decryptor::{DecryptionStats, Decryptor},
    encryptor::{EncryptionStats, Encryptor},
    hash_ratchet::HashRatchet,
  },
  generate_displayable_code_internal,
};

const USER_MEDIA_KEY_BASE_LABEL: &str = "Discord Secure Frames v0";

/// Gets the [`Ciphersuite`] for a dave protocol version.
fn dave_protocol_version_to_ciphersuite(
  protocol_version: NonZeroU16,
) -> Result<Ciphersuite, UnsupportedProtocolVersion> {
  match protocol_version.get() {
    1 => Ok(Ciphersuite::MLS_128_DHKEMP256_AES128GCM_SHA256_P256),
    _ => Err(UnsupportedProtocolVersion(protocol_version)),
  }
}

/// Gets the [`Capabilities`] for a [`DAVEProtocolVersion`].
fn dave_protocol_version_to_capabilities(
  protocol_version: NonZeroU16,
) -> Result<Capabilities, UnsupportedProtocolVersion> {
  match protocol_version.get() {
    1 => Ok(
      Capabilities::builder()
        .versions(vec![ProtocolVersion::Mls10])
        .ciphersuites(vec![dave_protocol_version_to_ciphersuite(
          protocol_version,
        )?])
        .extensions(vec![])
        .proposals(vec![])
        .credentials(vec![CredentialType::Basic])
        .build(),
    ),
    _ => Err(UnsupportedProtocolVersion(protocol_version)),
  }
}

/// The maximum supported version of the DAVE protocol.
#[cfg_attr(feature = "napi", napi)]
pub const DAVE_PROTOCOL_VERSION: u16 = 1;

/// The operation type of the proposals payload.
/// @see https://daveprotocol.com/#dave_mls_proposals-27
#[cfg_attr(feature = "napi", napi)]
#[cfg_attr(
  feature = "pyo3",
  pyclass(eq, eq_int, rename_all = "snake_case", from_py_object)
)]
#[derive(Clone, Copy, Debug, FromPrimitive, PartialEq, Eq)]
pub enum ProposalsOperationType {
  APPEND = 0,
  REVOKE = 1,
}

/// The status of the DAVE session.
#[cfg_attr(feature = "napi", napi)]
#[cfg_attr(
  feature = "pyo3",
  pyclass(eq, eq_int, rename_all = "snake_case", from_py_object)
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum SessionStatus {
  INACTIVE = 0,
  PENDING = 1,
  AWAITING_RESPONSE = 2,
  ACTIVE = 3,
}

/// Contains the commit and optional welcome for [dave_mls_commit_welcome (28)](https://daveprotocol.com/#dave_mls_commit_welcome-28).
pub struct CommitWelcome {
  pub commit: Vec<u8>,
  pub welcome: Option<Vec<u8>>,
}

pub struct DaveSession {
  protocol_version: NonZeroU16,
  provider: OpenMlsRustCrypto,
  ciphersuite: Ciphersuite,
  group_id: GroupId,
  signer: SignatureKeyPair,
  credential_with_key: CredentialWithKey,

  external_sender: Option<ExternalSender>,
  join_key_package_ref: Option<KeyPackageRef>,
  group: Option<MlsGroup>,
  pending_commit_bytes: Option<Vec<u8>>,
  status: SessionStatus,
  is_ready: bool,

  privacy_code: String,
  encryptor: Encryptor,
  decryptors: HashMap<u64, Decryptor>,
  /// Pending transition IDs mapped to their protocol version
  pending_transitions: HashMap<u16, u16>,
  passthrough_mode: bool,
}

impl DaveSession {
  /// Creates a DAVE session. If no key pair is passed, one will be generated automatically.
  pub fn new(
    protocol_version: NonZeroU16,
    user_id: u64,
    channel_id: u64,
    key_pair: Option<&SigningKeyPair>,
  ) -> Result<Self, InitError> {
    let (ciphersuite, group_id, signer, credential_with_key) =
      Self::common_init(protocol_version, user_id, channel_id, key_pair)?;

    Ok(DaveSession {
      protocol_version,
      ciphersuite,
      provider: OpenMlsRustCrypto::default(),
      group_id,
      signer,
      credential_with_key,
      external_sender: None,
      join_key_package_ref: None,
      group: None,
      pending_commit_bytes: None,
      status: SessionStatus::INACTIVE,
      is_ready: false,
      privacy_code: String::new(),
      encryptor: Encryptor::new(),
      decryptors: HashMap::new(),
      pending_transitions: HashMap::new(),
      passthrough_mode: false,
    })
  }

  /// Resets and re-initializes the session.
  /// Encryption and decryption keys are kept until the next transition.
  pub fn reinit(
    &mut self,
    protocol_version: NonZeroU16,
    user_id: u64,
    channel_id: u64,
    key_pair: Option<&SigningKeyPair>,
  ) -> Result<(), ReinitError> {
    let same_identity = user_id == self.user_id() && channel_id == self.channel_id();
    self.reset()?;

    let (ciphersuite, group_id, signer, credential_with_key) =
      Self::common_init(protocol_version, user_id, channel_id, key_pair)?;

    self.protocol_version = protocol_version;
    self.ciphersuite = ciphersuite;
    self.group_id = group_id;
    self.signer = signer;
    self.credential_with_key = credential_with_key;
    self.privacy_code.clear();
    if !same_identity {
      self.encryptor = Encryptor::new();
      self.decryptors.clear();
      self.passthrough_mode = false;
      self.is_ready = false;
    }

    if self.external_sender.is_some() {
      self.create_pending_group()?;
    }

    Ok(())
  }

  fn common_init(
    protocol_version: NonZeroU16,
    user_id: u64,
    channel_id: u64,
    key_pair: Option<&SigningKeyPair>,
  ) -> Result<(Ciphersuite, GroupId, SignatureKeyPair, CredentialWithKey), InitError> {
    let ciphersuite = dave_protocol_version_to_ciphersuite(protocol_version)?;
    let credential = BasicCredential::new(user_id.to_be_bytes().into());
    let group_id = GroupId::from_slice(&channel_id.to_be_bytes());
    let signer = if let Some(key_pair) = key_pair {
      SignatureKeyPair::from_raw(
        ciphersuite.signature_algorithm(),
        key_pair.private.clone(),
        key_pair.public.clone(),
      )
    } else {
      SignatureKeyPair::new(ciphersuite.signature_algorithm())?
    };
    let credential_with_key = CredentialWithKey {
      credential: credential.into(),
      signature_key: signer.public().into(),
    };

    Ok((ciphersuite, group_id, signer, credential_with_key))
  }

  /// Resets the session by deleting the group and clearing the storage.
  /// Encryption and decryption keys are kept.
  /// If you want to re-initialize the session, use [Self::reinit].
  pub fn reset(&mut self) -> Result<(), ResetError> {
    debug!("Resetting MLS session");

    // Delete group, its stored state goes with the storage
    self.group = None;
    self.wipe_storage();

    self.join_key_package_ref = None;
    self.pending_commit_bytes = None;
    self.pending_transitions.clear();
    self.status = SessionStatus::INACTIVE;

    Ok(())
  }

  /// Clears the storage, wiping the stored group secrets from memory first.
  fn wipe_storage(&self) {
    let mut values = self
      .provider
      .storage()
      .values
      .write()
      .unwrap_or_else(PoisonError::into_inner);
    for value in values.values_mut() {
      value.zeroize();
    }
    values.clear();
  }

  /// The DAVE protocol version used for this session.
  pub fn protocol_version(&self) -> NonZeroU16 {
    self.protocol_version
  }

  /// The user ID for this session.
  pub fn user_id(&self) -> u64 {
    u64::from_be_bytes(
      self
        .credential_with_key
        .credential
        .serialized_content()
        .try_into()
        .expect("Failed to convert our user id"),
    )
  }

  /// The channel ID (group ID in MLS standards) for this session.
  pub fn channel_id(&self) -> u64 {
    u64::from_be_bytes(
      self
        .group_id
        .as_slice()
        .try_into()
        .expect("failed to convert channel id"),
    )
  }

  /// Icebreak: moves the session to another group id while keeping its signing
  /// key and the key packages it has made, so a welcome built from a key
  /// package already sent still opens. A joined group keeps its identity; a
  /// pending one starts again under the new id.
  pub fn set_channel_id(&mut self, channel_id: u64) -> Result<(), ReinitError> {
    if self.status == SessionStatus::ACTIVE {
      return Ok(());
    }
    if let Some(mut group) = self.group.take() {
      group
        .delete(self.provider.storage())
        .map_err(ResetError::from)?;
    }
    self.group_id = GroupId::from_slice(&channel_id.to_be_bytes());
    self.pending_commit_bytes = None;
    self.status = SessionStatus::INACTIVE;
    if self.external_sender.is_some() {
      self.create_pending_group()?;
    }
    Ok(())
  }

  /// The group of this session.
  pub fn group(&self) -> Option<&MlsGroup> {
    self.group.as_ref()
  }

  /// The epoch for the current group.
  pub fn epoch(&self) -> Option<GroupEpoch> {
    self.group.as_ref().map(|group| group.epoch())
  }

  /// Your own leaf index for the current group.
  pub fn own_leaf_index(&self) -> Option<LeafNodeIndex> {
    self.group.as_ref().map(|group| group.own_leaf_index())
  }

  /// The ciphersuite being used in this session.
  pub fn ciphersuite(&self) -> Ciphersuite {
    self.ciphersuite
  }

  /// The status of this session.
  pub fn status(&self) -> SessionStatus {
    self.status
  }

  /// Whether this session is ready to encrypt/decrypt frames.
  pub fn is_ready(&self) -> bool {
    self.is_ready
  }

  /// Whether this session has a key to encrypt frames with.
  pub fn can_encrypt(&self) -> bool {
    self.is_ready && self.encryptor.has_key_ratchet()
  }

  /// Get the epoch authenticator of this session's group.
  pub fn get_epoch_authenticator(&self) -> Option<&EpochAuthenticator> {
    self.group.as_ref().map(|group| group.epoch_authenticator())
  }

  /// Get the voice privacy code of this session's group.
  /// A new privacy code is created and cached each time a new transition is executed.
  /// See [Displayable Codes](https://daveprotocol.com/#displayable-codes)
  pub fn voice_privacy_code(&self) -> Option<&str> {
    (!self.privacy_code.is_empty()).then_some(&self.privacy_code)
  }

  /// Set the external sender this session will recieve from.
  /// See [dave_mls_external_sender_package (25)](https://daveprotocol.com/#dave_mls_external_sender_package-25).
  pub fn set_external_sender(
    &mut self,
    external_sender_data: &[u8],
  ) -> Result<(), SetExternalSenderError> {
    if self.has_established_group() {
      return Err(SetExternalSenderError::AlreadyInGroup);
    }

    // Delete group to avoid clashing
    if let Some(mut group) = self.group.take() {
      group.delete(self.provider.storage())?;
    }
    self.pending_commit_bytes = None;

    let external_sender = ExternalSender::tls_deserialize_exact_bytes(external_sender_data)?;

    self.external_sender = Some(external_sender);
    debug!("External sender set.");

    self.create_pending_group()?;

    Ok(())
  }

  /// Create, store, and return the serialized key package.
  /// Key packages are not meant to be reused, and will be recreated on each call of this function.
  /// See [dave_mls_key_package (26)](https://daveprotocol.com/#dave_mls_key_package-26)
  pub fn create_key_package(&mut self) -> Result<Vec<u8>, CreateKeyPackageError> {
    // Set lifetime to max time span: https://daveprotocol.com/#validation
    let lifetime = {
      const MAX_TIMESPAN_LIFETIME: [u8; 0x10] = [
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // not_before
        0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, // not_after
      ];
      Lifetime::tls_deserialize_exact_bytes(&MAX_TIMESPAN_LIFETIME)
        .expect("failed to deserialize statically defined lifetime")
    };

    // This key package is stored in the provider for later
    let key_package = KeyPackage::builder()
      .key_package_extensions(Extensions::empty())
      .leaf_node_capabilities(dave_protocol_version_to_capabilities(self.protocol_version).unwrap())
      .key_package_lifetime(lifetime)
      .build(
        self.ciphersuite,
        &self.provider,
        &self.signer,
        self.credential_with_key.clone(),
      )?;

    // Only the latest key package can be used to join, so delete the previous one
    if let Some(old_ref) = self.join_key_package_ref.take() {
      self
        .provider
        .storage()
        .delete_key_package(&old_ref)
        .map_err(|_| KeyPackageNewError::StorageError)?;
    }
    self.join_key_package_ref = Some(
      key_package
        .key_package()
        .hash_ref(self.provider.crypto())
        .map_err(KeyPackageNewError::LibraryError)?,
    );

    let buffer = key_package
      .key_package()
      .tls_serialize_detached()
      .expect("failed to serialize key package");

    debug!("Created key package for channel {}", self.channel_id());

    Ok(buffer)
  }

  fn create_pending_group(&mut self) -> Result<(), PendingGroupError> {
    let Some(external_sender) = &self.external_sender else {
      return Err(PendingGroupError::NoExternalSender);
    };

    let mls_group_create_config = MlsGroupCreateConfig::builder()
      .with_group_context_extensions(Extensions::single(Extension::ExternalSenders(vec![
        external_sender.clone(),
      ]))?)
      .ciphersuite(self.ciphersuite)
      .capabilities(dave_protocol_version_to_capabilities(self.protocol_version).unwrap())
      .use_ratchet_tree_extension(true)
      .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
      .build();

    let group = MlsGroup::new_with_group_id(
      &self.provider,
      &self.signer,
      &mls_group_create_config,
      self.group_id.clone(),
      self.credential_with_key.clone(),
    )?;

    self.group = Some(group);
    self.status = SessionStatus::PENDING;

    debug!("Created pending group for channel {}", self.channel_id());

    Ok(())
  }

}

mod media;
mod membership;

impl Debug for DaveSession {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("DaveSession")
      .field("protocol_version", &self.protocol_version)
      .field("user_id", &self.user_id())
      .field("channel_id", &self.channel_id())
      .field("is_ready", &self.is_ready)
      .field("status", &self.status)
      .finish()
  }
}

impl Drop for DaveSession {
  fn drop(&mut self) {
    self.wipe_storage();
  }
}
