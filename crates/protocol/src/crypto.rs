//! Authenticated session encryption primitives (X25519 + SHA-256 + ChaCha20-Poly1305).
//!
//! Pure Rust with zero C dependencies so macOS, Windows, Linux, iOS, and
//! Android all share identical wire-level security.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use rand_core::OsRng;
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::ProtocolError;

/// Ephemeral X25519 keypair generated per session/connection
pub struct KeyExchange {
    secret: StaticSecret,
    public: PublicKey,
}

impl KeyExchange {
    pub fn generate() -> Self {
        let secret = StaticSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        Self { secret, public }
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        *self.public.as_bytes()
    }

    /// Derive a directional symmetric session cipher bound to `session_code`.
    pub fn derive_cipher(
        &self,
        peer_public: [u8; 32],
        session_code: &str,
        nonce_prefix: [u8; 4],
    ) -> SessionCipher {
        let shared = self.secret.diffie_hellman(&PublicKey::from(peer_public));
        let mut hasher = Sha256::new();
        hasher.update(b"syncspeaker-v3-session-key");
        hasher.update(shared.as_bytes());
        hasher.update(session_code.as_bytes());
        hasher.update(nonce_prefix);
        let key_bytes: [u8; 32] = hasher.finalize().into();
        SessionCipher::from_key(key_bytes, nonce_prefix)
    }
}

/// Symmetric AEAD cipher with monotonically increasing 64-bit packet nonce
pub struct SessionCipher {
    cipher: ChaCha20Poly1305,
    nonce_prefix: [u8; 4],
    tx_counter: u64,
}

impl SessionCipher {
    pub fn from_key(key: [u8; 32], nonce_prefix: [u8; 4]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new((&key).into()),
            nonce_prefix,
            tx_counter: 0,
        }
    }

    fn build_nonce(&self, seq: u64) -> Nonce {
        let mut bytes = [0u8; 12];
        bytes[..4].copy_from_slice(&self.nonce_prefix);
        bytes[4..].copy_from_slice(&seq.to_le_bytes());
        Nonce::from(bytes)
    }

    /// Encrypt `plaintext`, prepending the 8-byte sequence counter.
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, ProtocolError> {
        let seq = self.tx_counter;
        self.tx_counter = self.tx_counter.checked_add(1).ok_or_else(|| {
            ProtocolError::InvalidPayload("encryption nonce counter exhausted".into())
        })?;
        let nonce = self.build_nonce(seq);
        let ciphertext = self
            .cipher
            .encrypt(&nonce, plaintext)
            .map_err(|_| ProtocolError::InvalidPayload("encryption failed".into()))?;
        let mut out = Vec::with_capacity(8 + ciphertext.len());
        out.extend_from_slice(&seq.to_le_bytes());
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypt a frame produced by [`Self::encrypt`], rejecting any tampering.
    pub fn decrypt(&self, frame: &[u8]) -> Result<Vec<u8>, ProtocolError> {
        if frame.len() < 8 + 16 {
            return Err(ProtocolError::InvalidPayload("encrypted frame too short".into()));
        }
        let seq = u64::from_le_bytes(frame[..8].try_into().unwrap());
        let nonce = self.build_nonce(seq);
        self.cipher
            .decrypt(&nonce, &frame[8..])
            .map_err(|_| ProtocolError::InvalidPayload("authentication tag mismatch".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x25519_handshake_roundtrips_and_rejects_tampering() {
        let host = KeyExchange::generate();
        let client = KeyExchange::generate();
        let host_pub = host.public_bytes();
        let client_pub = client.public_bytes();

        let mut host_tx = host.derive_cipher(client_pub, "48213", *b"H->C");
        let client_rx = client.derive_cipher(host_pub, "48213", *b"H->C");

        let secret_audio = b"48kHz stereo PCM frame";
        let mut sealed = host_tx.encrypt(secret_audio).unwrap();
        assert_ne!(&sealed[8..], secret_audio);
        assert_eq!(client_rx.decrypt(&sealed).unwrap(), secret_audio);

        // Flip one byte -> AEAD tag check must reject it.
        let last = sealed.len() - 1;
        sealed[last] ^= 0xFF;
        assert!(client_rx.decrypt(&sealed).is_err());
    }

    #[test]
    fn wrong_session_code_fails_decryption() {
        let host = KeyExchange::generate();
        let client = KeyExchange::generate();
        let host_pub = host.public_bytes();
        let client_pub = client.public_bytes();

        let mut host_tx = host.derive_cipher(client_pub, "11111", *b"H->C");
        let wrong_rx = client.derive_cipher(host_pub, "22222", *b"H->C");

        let sealed = host_tx.encrypt(b"hello").unwrap();
        assert!(wrong_rx.decrypt(&sealed).is_err());
    }
}
