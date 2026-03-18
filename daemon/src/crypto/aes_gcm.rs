//! AES-256-GCM 加解密

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 加密错误
#[derive(Debug, Error)]
pub enum EncryptError {
    #[error("Encryption failed: {0}")]
    AeadError(String),
}

/// 解密错误
#[derive(Debug, Error)]
pub enum DecryptError {
    #[error("Decryption failed: {0}")]
    AeadError(String),
    #[error("Invalid ciphertext format")]
    InvalidFormat,
    #[error("Base64 decode error: {0}")]
    Base64Error(#[from] base64::DecodeError),
}

/// 加密结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedData {
    /// Base64 编码的 nonce
    pub nonce: String,
    /// Base64 编码的密文
    pub ciphertext: String,
}

/// AES-256-GCM 加密
///
/// # Arguments
/// * `plaintext` - 明文
/// * `key` - 32 字节密钥
///
/// # Returns
/// * `Ok(EncryptedData)` - 加密结果
/// * `Err(EncryptError)` - 加密错误
pub fn encrypt(plaintext: &[u8], key: &[u8]) -> Result<EncryptedData, EncryptError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| EncryptError::AeadError(e.to_string()))?;

    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|e| EncryptError::AeadError(e.to_string()))?;

    Ok(EncryptedData {
        nonce: BASE64.encode(nonce_bytes),
        ciphertext: BASE64.encode(ciphertext),
    })
}

/// AES-256-GCM 解密
///
/// # Arguments
/// * `data` - 加密数据
/// * `key` - 32 字节密钥
///
/// # Returns
/// * `Ok(Vec<u8>)` - 明文
/// * `Err(DecryptError)` - 解密错误
pub fn decrypt(data: &EncryptedData, key: &[u8]) -> Result<Vec<u8>, DecryptError> {
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|e| DecryptError::AeadError(e.to_string()))?;

    let nonce_bytes = BASE64.decode(&data.nonce)?;
    let ciphertext = BASE64.decode(&data.ciphertext)?;

    if nonce_bytes.len() != 12 {
        return Err(DecryptError::InvalidFormat);
    }

    let nonce = Nonce::from_slice(&nonce_bytes);

    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|e| DecryptError::AeadError(e.to_string()))?;

    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt() {
        let key = [0u8; 32]; // 测试用全零密钥
        let plaintext = b"Hello, Blingsec Vault!";

        let encrypted = encrypt(plaintext, &key).unwrap();
        let decrypted = decrypt(&encrypted, &key).unwrap();

        assert_eq!(plaintext.as_slice(), decrypted.as_slice());
    }

    #[test]
    fn test_different_nonce() {
        let key = [0u8; 32];
        let plaintext = b"Same plaintext";

        let encrypted1 = encrypt(plaintext, &key).unwrap();
        let encrypted2 = encrypt(plaintext, &key).unwrap();

        // 相同明文，不同 nonce，密文应该不同
        assert_ne!(encrypted1.ciphertext, encrypted2.ciphertext);
        assert_ne!(encrypted1.nonce, encrypted2.nonce);
    }
}
