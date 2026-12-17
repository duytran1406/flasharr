//! The secret key and AES-256-GCM encryption of secret values (`adr/0006`).

use std::{
    fmt,
    fs::OpenOptions,
    io::{ErrorKind, Read, Write},
    path::Path,
};

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use flasharr_core::domain::CoreError;
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};

const KEY_ENV: &str = "FLASHARR_SECRET_KEY";
const KEY_FILE: &str = "secret.key";
const KEY_LEN: usize = 32;
pub(crate) const NONCE_LEN: usize = 12;

/// The 32-byte key that encrypts secrets at rest. `Debug` never shows it.
#[derive(Clone)]
pub struct SecretKey([u8; KEY_LEN]);

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(<redacted>)")
    }
}

impl SecretKey {
    /// Reads the key from `FLASHARR_SECRET_KEY` (64 hex characters) if set,
    /// otherwise from `data_dir/secret.key`, creating that file with 32 random
    /// bytes and mode 0600 on first start.
    pub fn load(data_dir: &Path) -> Result<Self, CoreError> {
        Self::load_with(data_dir, std::env::var(KEY_ENV).ok())
    }

    /// [`SecretKey::load`] with the environment value passed in. For tests.
    pub fn load_with(data_dir: &Path, env_value: Option<String>) -> Result<Self, CoreError> {
        match env_value.filter(|value| !value.trim().is_empty()) {
            Some(value) => Self::from_hex(value.trim()),
            None => Self::from_file(&data_dir.join(KEY_FILE)),
        }
    }

    /// A key from raw bytes. For tests.
    pub fn from_bytes(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    fn from_hex(value: &str) -> Result<Self, CoreError> {
        let invalid = || CoreError::invalid(format!("{KEY_ENV} must be 64 hex characters"));
        if value.len() != KEY_LEN * 2 || !value.is_ascii() {
            return Err(invalid());
        }
        let mut key = [0u8; KEY_LEN];
        for (index, byte) in key.iter_mut().enumerate() {
            let pair = value.get(index * 2..index * 2 + 2).ok_or_else(invalid)?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
        }
        Ok(Self(key))
    }

    fn from_file(path: &Path) -> Result<Self, CoreError> {
        match OpenOptions::new().read(true).open(path) {
            Ok(mut file) => {
                let mut bytes = Vec::with_capacity(KEY_LEN);
                file.read_to_end(&mut bytes)
                    .map_err(|error| key_file_error(path, &error))?;
                let key: [u8; KEY_LEN] = bytes.as_slice().try_into().map_err(|_| {
                    CoreError::permanent(format!(
                        "{} has {} bytes, expected {KEY_LEN}; refusing to start",
                        path.display(),
                        bytes.len()
                    ))
                })?;
                Ok(Self(key))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Self::create_file(path),
            Err(error) => Err(key_file_error(path, &error)),
        }
    }

    fn create_file(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| key_file_error(path, &error))?;
        }
        let mut key = [0u8; KEY_LEN];
        OsRng.fill_bytes(&mut key);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(path)
            .map_err(|error| key_file_error(path, &error))?;
        file.write_all(&key)
            .map_err(|error| key_file_error(path, &error))?;
        file.sync_all()
            .map_err(|error| key_file_error(path, &error))?;
        tracing::info!(path = %path.display(), "created a new secret key file");
        Ok(Self(key))
    }

    fn cipher(&self) -> Result<Aes256Gcm, CoreError> {
        Aes256Gcm::new_from_slice(&self.0).map_err(|_| CoreError::permanent("invalid secret key"))
    }

    /// Encrypts `plaintext` bound to `scope` and `name`. Returns (nonce, ciphertext).
    pub(crate) fn encrypt(
        &self,
        scope: &str,
        name: &str,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, Vec<u8>), CoreError> {
        let mut nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let aad = associated_data(scope, name);
        let ciphertext = self
            .cipher()?
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext,
                    aad: &aad,
                },
            )
            .map_err(|_| CoreError::permanent("could not encrypt a secret"))?;
        Ok((nonce.to_vec(), ciphertext))
    }

    /// Decrypts a value stored for `scope` and `name`. `None` when the key is
    /// wrong, the value was tampered with, or it belongs to another field.
    pub(crate) fn decrypt(
        &self,
        scope: &str,
        name: &str,
        nonce: &[u8],
        ciphertext: &[u8],
    ) -> Option<Vec<u8>> {
        if nonce.len() != NONCE_LEN {
            return None;
        }
        let aad = associated_data(scope, name);
        self.cipher()
            .ok()?
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .ok()
    }

    /// Derives a domain-separated RFC 2104 HMAC-SHA256 hex token for read-only
    /// scoped feeds such as `/api/discovery/calendar.ics` (ADR 0020 P0.5).
    pub fn derive_scoped_token(&self, purpose: &str) -> String {
        const BLOCK_LEN: usize = 64;
        let mut ipad = [0x36u8; BLOCK_LEN];
        let mut opad = [0x5cu8; BLOCK_LEN];
        for (idx, &byte) in self.0.iter().enumerate() {
            ipad[idx] ^= byte;
            opad[idx] ^= byte;
        }
        let mut inner = Sha256::new();
        inner.update(ipad);
        inner.update(purpose.as_bytes());
        let inner_hash = inner.finalize();

        let mut outer = Sha256::new();
        outer.update(opad);
        outer.update(inner_hash);
        let mac = outer.finalize();
        mac.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Constant-time verification of a scoped token derived by [`SecretKey::derive_scoped_token`].
    pub fn verify_scoped_token(&self, purpose: &str, candidate: &str) -> bool {
        let expected = self.derive_scoped_token(purpose);
        let exp_bytes = expected.as_bytes();
        let cand_bytes = candidate.trim().as_bytes();
        if exp_bytes.len() != cand_bytes.len() {
            return false;
        }
        let mut diff = 0u8;
        for (&a, &b) in exp_bytes.iter().zip(cand_bytes.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    }
}

/// `scope`, a zero byte, then `name`: a ciphertext cannot be moved to another field.
fn associated_data(scope: &str, name: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(scope.len() + name.len() + 1);
    aad.extend_from_slice(scope.as_bytes());
    aad.push(0);
    aad.extend_from_slice(name.as_bytes());
    aad
}

fn key_file_error(path: &Path, error: &std::io::Error) -> CoreError {
    tracing::error!(%error, path = %path.display(), "secret key file error");
    CoreError::permanent(format!("cannot use the secret key file {}", path.display()))
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ErrorClass;

    use super::*;

    const HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn the_environment_key_wins_and_must_be_64_hex_characters() {
        let dir = tempfile::tempdir().unwrap();
        let key = SecretKey::load_with(dir.path(), Some(HEX.to_owned())).unwrap();
        assert_eq!(key.0[31], 0x1f);
        assert!(!dir.path().join(KEY_FILE).exists());
        for bad in ["abc", &HEX[..62], &format!("{}zz", &HEX[..62])] {
            let error = SecretKey::load_with(dir.path(), Some(bad.to_owned())).unwrap_err();
            assert_eq!(error.class(), &ErrorClass::Invalid);
            assert!(
                !error.message().contains(bad),
                "the message must not echo the value"
            );
        }
    }

    #[test]
    fn the_key_file_is_created_once_with_owner_only_access() {
        let dir = tempfile::tempdir().unwrap();
        let first = SecretKey::load_with(dir.path(), None).unwrap();
        let second = SecretKey::load_with(dir.path(), Some("  ".to_owned())).unwrap();
        assert_eq!(first.0, second.0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_key_file_of_the_wrong_length_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(KEY_FILE), [1u8; 31]).unwrap();
        let error = SecretKey::load_with(dir.path(), None).unwrap_err();
        assert!(error.message().contains("refusing to start"), "{error}");
    }

    #[test]
    fn debug_hides_the_key() {
        assert_eq!(
            format!("{:?}", SecretKey::from_bytes([7; 32])),
            "SecretKey(<redacted>)"
        );
    }

    #[test]
    fn decrypt_needs_the_same_key_scope_and_name() {
        let key = SecretKey::from_bytes([7; 32]);
        let (nonce, ciphertext) = key.encrypt("qbit-1", "password", b"hunter2").unwrap();
        assert_eq!(
            key.decrypt("qbit-1", "password", &nonce, &ciphertext)
                .unwrap(),
            b"hunter2"
        );
        assert_eq!(key.decrypt("qbit-2", "password", &nonce, &ciphertext), None);
        assert_eq!(key.decrypt("qbit-1", "api_key", &nonce, &ciphertext), None);
        let other = SecretKey::from_bytes([8; 32]);
        assert_eq!(
            other.decrypt("qbit-1", "password", &nonce, &ciphertext),
            None
        );
        let mut tampered = ciphertext.clone();
        tampered[0] ^= 1;
        assert_eq!(key.decrypt("qbit-1", "password", &nonce, &tampered), None);
    }

    #[test]
    fn every_write_uses_a_new_nonce() {
        let key = SecretKey::from_bytes([7; 32]);
        let (first, _) = key.encrypt("s", "n", b"v").unwrap();
        let (second, _) = key.encrypt("s", "n", b"v").unwrap();
        assert_ne!(first, second);
    }

    #[test]
    fn scoped_hmac_token_is_domain_separated_and_verified_in_constant_time() {
        let key = SecretKey::from_bytes([9; 32]);
        let cal_tok = key.derive_scoped_token("calendar-ics-v1");
        let other_tok = key.derive_scoped_token("other-scope-v1");
        assert_eq!(cal_tok.len(), 64);
        assert_ne!(cal_tok, other_tok);
        assert!(key.verify_scoped_token("calendar-ics-v1", &cal_tok));
        assert!(!key.verify_scoped_token("calendar-ics-v1", &other_tok));
        assert!(!key.verify_scoped_token("calendar-ics-v1", "short"));
    }
}
