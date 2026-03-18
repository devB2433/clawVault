//! 自动解锁（思路 B）：Token 仅作验证，用 token 派生 key 加密 vault 主 key 后存储。
//! 请求带 _unlock_token 时校验 token，解密出 derived_key 后解锁 Vault。
//! 支持 Token 定期更换（轮换后旧 token 失效）。

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;

use crate::crypto::{decrypt, encrypt, EncryptedData};
use crate::state::AppState;

const HKDF_INFO: &[u8] = b"blingsec-auto-unlock-v1";

/// 自动解锁存储格式（落盘 JSON）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoUnlockStore {
    /// Token 的 SHA-256 十六进制，用于校验请求带来的 token
    pub token_hash_hex: String,
    /// HKDF 用盐（Base64）
    pub salt_base64: String,
    /// 用 token 派生 key 加密的 derived_key（32 字节），EncryptedData JSON
    pub encrypted_derived_key: EncryptedData,
}

/// 从 token 派生 32 字节 key（HKDF-SHA256）
fn derive_key_from_token(token: &str, salt: &[u8]) -> [u8; 32] {
    let hk = Hkdf::<sha2::Sha256>::new(Some(salt), token.as_bytes());
    let mut out = [0u8; 32];
    hk.expand(HKDF_INFO, &mut out).expect("32 bytes");
    out
}

/// Token 的 SHA-256 十六进制（用于存储与校验，不存明文）
fn token_hash_hex(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    hex::encode(h.finalize())
}

/// 绑定自动解锁 Token：Vault 必须已解锁；将当前 derived_key 用 token 派生 key 加密后存储。
pub async fn bind_auto_unlock_token(
    state: &Arc<AppState>,
    vault_key: &str,
    token: &str,
) -> Result<(), String> {
    if token.len() < 8 {
        return Err("Token must be at least 8 characters".to_string());
    }
    let derived_key = {
        let vaults = state.vaults.read().await;
        let manager = vaults.get(vault_key).ok_or("Vault not found")?;
        manager
            .get_derived_key()
            .ok_or("Vault must be unlocked first to bind auto-unlock token")?
    };

    let salt: [u8; 16] = rand::random();
    let key = derive_key_from_token(token, &salt);
    let encrypted = encrypt(derived_key.as_slice(), &key).map_err(|e| e.to_string())?;

    let store = AutoUnlockStore {
        token_hash_hex: token_hash_hex(token),
        salt_base64: BASE64.encode(&salt),
        encrypted_derived_key: encrypted,
    };
    let path = state.auto_unlock_path(vault_key);
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string(&store).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 尝试用 token 解锁指定 vault：校验 token，解密 derived_key，调用 manager.unseal_with_derived_key。
pub async fn try_unlock_with_token(
    state: &Arc<AppState>,
    vault_key: &str,
    token: &str,
) -> Result<(), String> {
    let path = state.auto_unlock_path(vault_key);
    if !path.exists() {
        return Err("Auto-unlock not configured for this vault".to_string());
    }
    let json = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let store: AutoUnlockStore = serde_json::from_str(&json).map_err(|e| e.to_string())?;

    if token_hash_hex(token) != store.token_hash_hex {
        return Err("Invalid auto-unlock token".to_string());
    }

    let salt = BASE64.decode(&store.salt_base64).map_err(|e| e.to_string())?;
    let key = derive_key_from_token(token, &salt);
    let derived_key_bytes =
        decrypt(&store.encrypted_derived_key, &key).map_err(|e| e.to_string())?;
    if derived_key_bytes.len() != 32 {
        return Err("Invalid stored key length".to_string());
    }
    let mut key_arr = [0u8; 32];
    key_arr.copy_from_slice(&derived_key_bytes);

    let mut vaults = state.vaults.write().await;
    let manager = vaults
        .get_mut(vault_key)
        .ok_or("Vault not found")?;
    manager
        .unseal_with_derived_key(key_arr)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 轮换自动解锁 Token：当前 token 或主密码已解锁时，绑定新 token，旧 token 失效。
pub async fn rotate_auto_unlock_token(
    state: &Arc<AppState>,
    vault_key: &str,
    new_token: &str,
) -> Result<(), String> {
    if new_token.len() < 8 {
        return Err("New token must be at least 8 characters".to_string());
    }
    let vaults = state.vaults.read().await;
    let manager = vaults.get(vault_key).ok_or("Vault not found")?;
    let derived_key = manager
        .get_derived_key()
        .ok_or("Vault must be unlocked first (use current token or passphrase) to rotate")?;
    drop(vaults);

    let salt: [u8; 16] = rand::random();
    let key = derive_key_from_token(new_token, &salt);
    let encrypted = encrypt(derived_key.as_slice(), &key).map_err(|e| e.to_string())?;

    let store = AutoUnlockStore {
        token_hash_hex: token_hash_hex(new_token),
        salt_base64: BASE64.encode(&salt),
        encrypted_derived_key: encrypted,
    };
    let path = state.auto_unlock_path(vault_key);
    let json = serde_json::to_string(&store).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(())
}

/// 撤销自动解锁：删除存储文件，之后仅能用主密码解锁。
pub fn revoke_auto_unlock(state: &Arc<AppState>, vault_key: &str) -> Result<(), String> {
    let path = state.auto_unlock_path(vault_key);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 检查是否已配置自动解锁
pub fn has_auto_unlock(state: &AppState, vault_key: &str) -> bool {
    state.auto_unlock_path(vault_key).exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DaemonConfig;
    use crate::crypto::KdfParams;
    use crate::state::VaultMode;
    use crate::vault::VaultManager;
    use std::collections::HashMap;
    use tokio::sync::RwLock;

    fn test_kdf_params() -> KdfParams {
        KdfParams {
            memory_cost: 4096,
            time_cost: 1,
            parallelism: 1,
        }
    }

    /// 构建本地模式测试用 AppState：临时目录 + 已初始化并解锁的 _local vault
    async fn test_state_with_unsealed_vault() -> (Arc<AppState>, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().to_path_buf();
        let vault_path = data_dir.join("vault.enc");
        let kdf = test_kdf_params();
        let mut manager = VaultManager::new(vault_path, kdf);
        manager.init("master-pass").unwrap();
        assert!(manager.is_unsealed());

        let mut vaults = HashMap::new();
        vaults.insert(AppState::LOCAL_KEY.to_string(), manager);

        let state = Arc::new(AppState {
            config: DaemonConfig::default(),
            vaults: Arc::new(RwLock::new(vaults)),
            mode: VaultMode::Local,
            data_dir,
        });
        (state, temp)
    }

    #[tokio::test]
    async fn test_bind_token_too_short() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        let err = bind_auto_unlock_token(&state, AppState::LOCAL_KEY, "short")
            .await
            .unwrap_err();
        assert!(err.contains("at least 8 characters"));
    }

    #[tokio::test]
    async fn test_bind_token_vault_not_found() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        let err = bind_auto_unlock_token(&state, "nonexistent", "long-enough-token")
            .await
            .unwrap_err();
        assert!(err.contains("Vault not found"));
    }

    #[tokio::test]
    async fn test_bind_and_unlock_with_token() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        let token = "my-auto-unlock-token-12345";

        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, token)
            .await
            .unwrap();
        assert!(has_auto_unlock(state.as_ref(), AppState::LOCAL_KEY));

        // 锁定 vault
        {
            let mut vaults = state.vaults.write().await;
            let m = vaults.get_mut(AppState::LOCAL_KEY).unwrap();
            m.seal();
        }
        assert!(!state.vaults.read().await.get(AppState::LOCAL_KEY).unwrap().is_unsealed());

        try_unlock_with_token(&state, AppState::LOCAL_KEY, token)
            .await
            .unwrap();
        assert!(state.vaults.read().await.get(AppState::LOCAL_KEY).unwrap().is_unsealed());
    }

    #[tokio::test]
    async fn test_unlock_wrong_token_fails() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, "correct-token-12345")
            .await
            .unwrap();

        {
            let mut vaults = state.vaults.write().await;
            vaults.get_mut(AppState::LOCAL_KEY).unwrap().seal();
        }

        let err = try_unlock_with_token(&state, AppState::LOCAL_KEY, "wrong-token-12345")
            .await
            .unwrap_err();
        assert!(err.contains("Invalid auto-unlock token"));
    }

    #[tokio::test]
    async fn test_unlock_without_bind_fails() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        {
            let mut vaults = state.vaults.write().await;
            vaults.get_mut(AppState::LOCAL_KEY).unwrap().seal();
        }
        assert!(!has_auto_unlock(state.as_ref(), AppState::LOCAL_KEY));

        let err = try_unlock_with_token(&state, AppState::LOCAL_KEY, "any-token-12345")
            .await
            .unwrap_err();
        assert!(err.contains("Auto-unlock not configured"));
    }

    #[tokio::test]
    async fn test_rotate_token_old_invalid() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        let old_token = "old-token-12345678";
        let new_token = "new-token-87654321";

        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, old_token)
            .await
            .unwrap();

        rotate_auto_unlock_token(&state, AppState::LOCAL_KEY, new_token)
            .await
            .unwrap();

        {
            let mut vaults = state.vaults.write().await;
            vaults.get_mut(AppState::LOCAL_KEY).unwrap().seal();
        }

        let err_old = try_unlock_with_token(&state, AppState::LOCAL_KEY, old_token)
            .await
            .unwrap_err();
        assert!(err_old.contains("Invalid auto-unlock token"));

        try_unlock_with_token(&state, AppState::LOCAL_KEY, new_token)
            .await
            .unwrap();
        assert!(state.vaults.read().await.get(AppState::LOCAL_KEY).unwrap().is_unsealed());
    }

    #[tokio::test]
    async fn test_rotate_token_too_short() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, "old-token-12345678")
            .await
            .unwrap();

        let err = rotate_auto_unlock_token(&state, AppState::LOCAL_KEY, "short")
            .await
            .unwrap_err();
        assert!(err.contains("at least 8 characters"));
    }

    #[tokio::test]
    async fn test_revoke_auto_unlock() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, "token-12345678")
            .await
            .unwrap();
        assert!(has_auto_unlock(state.as_ref(), AppState::LOCAL_KEY));

        revoke_auto_unlock(&state, AppState::LOCAL_KEY).unwrap();
        assert!(!has_auto_unlock(state.as_ref(), AppState::LOCAL_KEY));

        {
            let mut vaults = state.vaults.write().await;
            vaults.get_mut(AppState::LOCAL_KEY).unwrap().seal();
        }
        let err = try_unlock_with_token(&state, AppState::LOCAL_KEY, "token-12345678")
            .await
            .unwrap_err();
        assert!(err.contains("Auto-unlock not configured"));
    }

    #[tokio::test]
    async fn test_bind_when_vault_locked_fails() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        {
            let mut vaults = state.vaults.write().await;
            vaults.get_mut(AppState::LOCAL_KEY).unwrap().seal();
        }

        let err = bind_auto_unlock_token(&state, AppState::LOCAL_KEY, "token-12345678")
            .await
            .unwrap_err();
        assert!(err.contains("unlocked first"));
    }

    #[tokio::test]
    async fn test_auto_unlock_store_roundtrip() {
        let (state, _temp) = test_state_with_unsealed_vault().await;
        let token = "roundtrip-token-123";
        bind_auto_unlock_token(&state, AppState::LOCAL_KEY, token)
            .await
            .unwrap();

        let path = state.auto_unlock_path(AppState::LOCAL_KEY);
        let json = std::fs::read_to_string(&path).unwrap();
        let store: AutoUnlockStore = serde_json::from_str(&json).unwrap();
        assert_eq!(store.token_hash_hex.len(), 64);
        assert!(!store.salt_base64.is_empty());
    }
}
