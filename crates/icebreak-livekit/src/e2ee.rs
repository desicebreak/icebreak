//! LiveKit's end-to-end frame encryption, as its GCM frame cryptor does it,
//! so peers on libwebrtc or in a browser decrypt what this side sends.
//!
//! Each frame keeps its codec header in the clear (one byte for Opus) and
//! authenticates it; the rest is AES-128-GCM ciphertext and tag, followed by
//! the 12-byte IV, the IV's length and the key index. Keys are imported as
//! material and derived with HKDF-SHA256 (salt `LKFrameEncryptionKey`, 128
//! zero bytes of info), as MSC4195 asks of MatrixRTC's per-participant keys.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use aes_gcm::aead::{AeadInOut, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce, Tag};

use crate::room::lock;

mod sps;
mod verdict;
mod video;
pub use verdict::EncryptionState;
pub(crate) use verdict::Verdict;
pub(crate) use video::{decrypt_video_into, encrypts};

const SALT: &[u8] = b"LKFrameEncryptionKey";
const IV_LENGTH: usize = 12;
/// Opus frames keep their TOC byte in the clear.
const AUDIO_CLEAR_BYTES: usize = 1;
/// IV, its length and the key index.
const TRAILER: usize = IV_LENGTH + 2;
const TAG: usize = 16;

/// The keys a room encrypts and decrypts frames with: one ring of up to 256
/// per participant identity, or one shared key for everyone. Clone the
/// `Arc` the room was given to import keys while it runs.
pub struct KeyRing {
    keys: Mutex<HashMap<String, HashMap<u8, Arc<Aes128Gcm>>>>,
    shared: Mutex<HashMap<u8, Arc<Aes128Gcm>>>,
    local_identity: Mutex<String>,
    /// The index this side encrypts with.
    local_index: AtomicU8,
}

impl Default for KeyRing {
    fn default() -> Self {
        Self {
            keys: Mutex::new(HashMap::new()),
            shared: Mutex::new(HashMap::new()),
            local_identity: Mutex::new(String::new()),
            local_index: AtomicU8::new(0),
        }
    }
}

impl KeyRing {
    /// Imports `material` as `identity`'s key at `index`. Our own identity's
    /// key is the one frames are sent with.
    pub fn set_key(&self, identity: &str, index: u8, material: &[u8]) {
        lock(&self.keys)
            .entry(identity.to_owned())
            .or_default()
            .insert(index, derive(material));
    }

    /// Imports a key everyone uses, for rooms with one shared secret.
    pub fn set_shared_key(&self, index: u8, material: &[u8]) {
        lock(&self.shared).insert(index, derive(material));
    }

    /// Switches the key frames are sent with.
    pub fn set_local_index(&self, index: u8) {
        self.local_index.store(index, Ordering::Release);
    }

    pub(crate) fn set_local_identity(&self, identity: &str) {
        identity.clone_into(&mut lock(&self.local_identity));
    }

    fn local_index(&self) -> u8 {
        self.local_index.load(Ordering::Acquire)
    }

    fn key(&self, identity: &str, index: u8) -> Option<Arc<Aes128Gcm>> {
        if let Some(key) = lock(&self.keys)
            .get(identity)
            .and_then(|ring| ring.get(&index))
        {
            return Some(Arc::clone(key));
        }
        lock(&self.shared).get(&index).map(Arc::clone)
    }

    fn local_key(&self, index: u8) -> Option<Arc<Aes128Gcm>> {
        // Lock order matches `key`: `local_identity` -> `keys` -> `shared`.
        let identity = lock(&self.local_identity);
        if let Some(key) = lock(&self.keys)
            .get(identity.as_str())
            .and_then(|ring| ring.get(&index))
        {
            return Some(Arc::clone(key));
        }
        drop(identity);
        lock(&self.shared).get(&index).map(Arc::clone)
    }
}

fn derive(material: &[u8]) -> Arc<Aes128Gcm> {
    let mut key = [0; 16];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(SALT), material)
        .expand(&[0; 128], &mut key)
        .expect("16 bytes is a valid HKDF-SHA256 length");
    Arc::new(Aes128Gcm::new_from_slice(&key).expect("a 16-byte key"))
}

/// Encrypts one publication's frames.
pub(crate) struct FrameEncryptor {
    /// Stands in the IV where libwebrtc puts the SSRC: only uniqueness
    /// matters, and the receiver reads the IV from the frame.
    stream: u32,
    count: AtomicU32,
}

impl FrameEncryptor {
    pub(crate) fn new() -> Self {
        Self {
            stream: uuid::Uuid::new_v4().as_u128() as u32,
            count: AtomicU32::new(uuid::Uuid::new_v4().as_u128() as u32 % 0xFFFF),
        }
    }

    /// Encrypts an audio frame sent at RTP time `timestamp`. `MissingKey`
    /// while there's no key to send with: the frame is dropped, not sent in
    /// the clear.
    pub(crate) fn encrypt_audio(
        &self,
        keys: &KeyRing,
        timestamp: u32,
        frame: &[u8],
    ) -> Result<Vec<u8>, EncryptionState> {
        let iv = self.iv(timestamp);
        self.seal(keys, frame, AUDIO_CLEAR_BYTES.min(frame.len()), iv)
    }

    /// The next frame's IV, as libwebrtc's cryptor makes it: the stream,
    /// the RTP time, and the RTP time less a count.
    fn iv(&self, timestamp: u32) -> [u8; IV_LENGTH] {
        let count = self.count.fetch_add(1, Ordering::Relaxed);
        let mut iv = [0; IV_LENGTH];
        iv[..4].copy_from_slice(&self.stream.to_be_bytes());
        iv[4..8].copy_from_slice(&timestamp.to_be_bytes());
        iv[8..].copy_from_slice(&timestamp.wrapping_sub(count % 0xFFFF).to_be_bytes());
        iv
    }

    /// Encrypts all but the first `clear` bytes of a frame, which the
    /// ciphertext authenticates, and appends the trailer.
    fn seal(
        &self,
        keys: &KeyRing,
        frame: &[u8],
        clear: usize,
        iv: [u8; IV_LENGTH],
    ) -> Result<Vec<u8>, EncryptionState> {
        let mut out = Vec::with_capacity(frame.len() + TAG + TRAILER);
        let index = keys.local_index();
        let key = keys.local_key(index).ok_or(EncryptionState::MissingKey)?;
        self.seal_into_with_key(&key, index, frame, clear, iv, &mut out)?;
        Ok(out)
    }

    /// Encrypts `frame` into `out` in place using an already-fetched `key`,
    /// reusing `out`'s allocation without holding any [`KeyRing`] lock.
    fn seal_into_with_key(
        &self,
        key: &Aes128Gcm,
        index: u8,
        frame: &[u8],
        clear: usize,
        iv: [u8; IV_LENGTH],
        out: &mut Vec<u8>,
    ) -> Result<(), EncryptionState> {
        let (header, payload) = frame.split_at(clear);
        out.clear();
        out.reserve(frame.len() + TAG + TRAILER);
        out.extend_from_slice(header);
        out.extend_from_slice(payload);
        let tag = key
            .encrypt_inout_detached(&Nonce::from(iv), header, (&mut out[clear..]).into())
            .map_err(|_| EncryptionState::EncryptionFailed)?;
        out.extend_from_slice(tag.as_ref());
        out.extend_from_slice(&iv);
        out.extend_from_slice(&[IV_LENGTH as u8, index]);
        Ok(())
    }
}

/// Decrypts an audio frame from `identity`: `MissingKey` without a key at
/// its index, `DecryptionFailed` when it doesn't authenticate.
pub(crate) fn decrypt_audio(
    keys: &KeyRing,
    identity: &str,
    frame: &[u8],
) -> Result<Vec<u8>, EncryptionState> {
    let mut out = Vec::new();
    open_into(keys, identity, frame, AUDIO_CLEAR_BYTES, false, &mut out)?;
    Ok(out)
}

/// Decrypts a frame in place into `out`: its first `clear` bytes stay in the
/// clear, and its ciphertext is RBSP-unescaped if `escaped`, as H264's is.
fn open_into(
    keys: &KeyRing,
    identity: &str,
    frame: &[u8],
    clear: usize,
    escaped: bool,
    out: &mut Vec<u8>,
) -> Result<(), EncryptionState> {
    if frame.len() < clear + TAG + TRAILER {
        return Err(EncryptionState::DecryptionFailed);
    }
    let (rest, trailer) = frame.split_at(frame.len() - 2);
    let (iv_length, index) = (usize::from(trailer[0]), trailer[1]);
    if iv_length != IV_LENGTH {
        return Err(EncryptionState::DecryptionFailed);
    }
    let (rest, iv) = rest.split_at(rest.len() - IV_LENGTH);
    let (header, sealed) = rest.split_at(clear);
    let nonce = Nonce::try_from(iv).map_err(|_| EncryptionState::DecryptionFailed)?;
    let key = keys
        .key(identity, index)
        .ok_or(EncryptionState::MissingKey)?;
    out.clear();
    out.reserve(clear + sealed.len());
    out.extend_from_slice(header);
    if escaped {
        video::unescape_into(sealed, out);
    } else {
        out.extend_from_slice(sealed);
    }
    if out.len() < clear + TAG {
        return Err(EncryptionState::DecryptionFailed);
    }
    let tag_start = out.len() - TAG;
    let tag = Tag::try_from(&out[tag_start..]).map_err(|_| EncryptionState::DecryptionFailed)?;
    out.truncate(tag_start);
    let (aad, body) = out.split_at_mut(clear);
    key.decrypt_inout_detached(&nonce, aad, body.into(), &tag)
        .map_err(|_| EncryptionState::DecryptionFailed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_authenticates() {
        let keys = KeyRing::default();
        keys.set_local_identity("alice");
        keys.set_key("alice", 3, b"alice's key material");
        keys.set_local_index(3);
        let encryptor = FrameEncryptor::new();
        let frame = [0x78, 1, 2, 3, 4, 5];
        let sealed = encryptor.encrypt_audio(&keys, 960, &frame).unwrap();
        assert_eq!(sealed[0], 0x78, "the TOC byte stays in the clear");
        assert_eq!(&sealed[sealed.len() - 2..], &[12, 3]);
        assert_eq!(sealed.len(), frame.len() + TAG + TRAILER);
        assert_eq!(decrypt_audio(&keys, "alice", &sealed).unwrap(), frame);

        let mut tampered = sealed.clone();
        tampered[0] ^= 1;
        assert_eq!(
            decrypt_audio(&keys, "alice", &tampered),
            Err(EncryptionState::DecryptionFailed),
            "the header is authenticated"
        );
        assert_eq!(
            decrypt_audio(&keys, "bob", &sealed),
            Err(EncryptionState::MissingKey),
            "Bob has no key"
        );
    }

    #[test]
    fn never_sends_without_a_key() {
        let keys = KeyRing::default();
        keys.set_local_identity("alice");
        assert_eq!(
            FrameEncryptor::new().encrypt_audio(&keys, 0, &[1, 2]),
            Err(EncryptionState::MissingKey)
        );
        keys.set_shared_key(0, b"shared");
        assert!(
            FrameEncryptor::new()
                .encrypt_audio(&keys, 0, &[1, 2])
                .is_ok()
        );
    }
}
