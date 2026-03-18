//! Argon2id 密钥派生

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// KDF 错误
#[derive(Debug, Error)]
pub enum KdfError {
    #[error("KDF error: {0}")]
    Argon2Error(String),
    #[error("Invalid key length")]
    InvalidKeyLength,
}

impl From<argon2::Error> for KdfError {
    fn from(e: argon2::Error) -> Self {
        KdfError::Argon2Error(e.to_string())
    }
}

/// KDF 参数
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KdfParams {
    /// 内存成本（KB）
    pub memory_cost: u32,
    /// 时间成本
    pub time_cost: u32,
    /// 并行度
    pub parallelism: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            memory_cost: 65536,  // 64 MB
            time_cost: 3,
            parallelism: 4,
        }
    }
}

/// 使用 Argon2id 派生密钥
///
/// # Arguments
/// * `passphrase` - 主密码
/// * `salt` - 盐值（至少 8 字节）
/// * `params` - KDF 参数
///
/// # Returns
/// * `Ok([u8; 32])` - 32 字节派生密钥
/// * `Err(KdfError)` - 派生错误
pub fn derive_key(
    passphrase: &str,
    salt: &[u8],
    params: &KdfParams,
) -> Result<[u8; 32], KdfError> {
    let params = Params::new(
        params.memory_cost,
        params.time_cost,
        params.parallelism,
        Some(32), // 输出 32 字节
    )?;

    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut key = [0u8; 32];
    argon2.hash_password_into(passphrase.as_bytes(), salt, &mut key)?;

    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_derive_key() {
        let passphrase = "test-master-password";
        let salt = b"test-salt-123";
        let params = KdfParams::default();

        let key = derive_key(passphrase, salt, &params).unwrap();
        assert_eq!(key.len(), 32);

        // 相同输入应该产生相同输出
        let key2 = derive_key(passphrase, salt, &params).unwrap();
        assert_eq!(key, key2);
    }

    #[test]
    fn test_different_passphrase() {
        let salt = b"test-salt-123";
        let params = KdfParams::default();

        let key1 = derive_key("password1", salt, &params).unwrap();
        let key2 = derive_key("password2", salt, &params).unwrap();

        // 不同密码应该产生不同密钥
        assert_ne!(key1, key2);
    }
}
