//! AES-256-GCM for authorized API envelopes. Keys supplied explicitly, never derived/discovered.
//! Envelope: hexadecimal nonce (12 bytes), ciphertext with appended 16-byte GCM tag; no AAD.
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use flasharr_core::domain::CoreError;
use serde_json::Value;

fn hex(raw: &str) -> Result<Vec<u8>, CoreError> {
    if !raw.len().is_multiple_of(2) || !raw.is_ascii() {
        return Err(CoreError::invalid("Invalid hexadecimal encoding"));
    }
    raw.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16);
            let low = (pair[1] as char).to_digit(16);
            match (high, low) {
                (Some(a), Some(b)) => Ok(((a << 4) | b) as u8),
                _ => Err(CoreError::invalid("Invalid hexadecimal encoding")),
            }
        })
        .collect()
}

pub fn validate_key(key: &str) -> Result<(), CoreError> {
    if key.len() != 64 || hex(key)?.len() != 32 {
        return Err(CoreError::invalid("AES key must be 32 hexadecimal bytes"));
    }
    Ok(())
}

pub fn decode(body: Value, key: Option<&str>) -> Result<Value, CoreError> {
    if body.get("ciphertext").is_none() {
        return Ok(body);
    }
    let key =
        key.ok_or_else(|| CoreError::auth("Encrypted API response requires supplied AES key"))?;
    validate_key(key)?;
    let nonce = body
        .get("nonce")
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::invalid("Missing AES nonce"))?;
    let ciphertext = body
        .get("ciphertext")
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::invalid("Missing AES ciphertext"))?;
    if nonce.len() != 24 || ciphertext.len() > 4 * 1024 * 1024 {
        return Err(CoreError::invalid("Invalid AES envelope size"));
    }
    let nonce = hex(nonce)?;
    let cipher =
        Aes256Gcm::new_from_slice(&hex(key)?).map_err(|_| CoreError::invalid("Invalid AES key"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&nonce), hex(ciphertext)?.as_ref())
        .map_err(|_| CoreError::auth("AES response authentication failed"))?;
    serde_json::from_slice(&plaintext).map_err(|_| CoreError::invalid("Invalid decrypted JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_key_roundtrip_and_tamper() {
        let key = "11".repeat(32);
        let nonce = [7_u8; 12];
        let cipher = Aes256Gcm::new_from_slice(&[0x11; 32]);
        assert!(cipher.is_ok());
        let Ok(cipher) = cipher else {
            return;
        };
        let encrypted = cipher.encrypt(Nonce::from_slice(&nonce), br#"{"streams":[]}"#.as_ref());
        assert!(encrypted.is_ok());
        let Ok(mut encrypted) = encrypted else {
            return;
        };
        let encode = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let envelope = serde_json::json!({"nonce":encode(&nonce),"ciphertext":encode(&encrypted)});
        assert_eq!(
            decode(envelope, Some(&key)).ok(),
            Some(serde_json::json!({"streams":[]}))
        );
        encrypted[0] ^= 1;
        assert!(
            decode(
                serde_json::json!({"nonce":encode(&nonce),"ciphertext":encode(&encrypted)}),
                Some(&key)
            )
            .is_err()
        );
    }
    #[test]
    fn rejects_missing_key_and_invalid_nonce() {
        assert!(decode(serde_json::json!({"ciphertext":"00","nonce":"00"}), None).is_err());
        assert!(
            decode(
                serde_json::json!({"ciphertext":"00","nonce":"00"}),
                Some(&"00".repeat(32))
            )
            .is_err()
        );
        assert_eq!(
            decode(serde_json::json!({"streams":[]}), None).ok(),
            Some(serde_json::json!({"streams":[]}))
        );
    }
}
