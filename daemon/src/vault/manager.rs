//! 保险库管理器

use std::path::PathBuf;

use super::format::Vault;
use crate::crypto::{decrypt, derive_key, encrypt, EncryptedData, KdfParams};
use crate::vault::storage::VaultStorage;

/// 保险库管理器
pub struct VaultManager {
    storage: VaultStorage,
    kdf_params: KdfParams,
    salt: Vec<u8>,
    derived_key: Option<[u8; 32]>,
}

impl VaultManager {
    /// 创建新的保险库管理器
    pub fn new(path: PathBuf, kdf_params: KdfParams) -> Self {
        Self {
            storage: VaultStorage::new(path),
            kdf_params,
            salt: Vec::new(),
            derived_key: None,
        }
    }

    /// 初始化新保险库
    pub fn init(&mut self, passphrase: &str) -> anyhow::Result<()> {
        // 生成盐值
        self.salt = (0..16).map(|_| rand::random::<u8>()).collect();

        // 派生密钥
        let key = derive_key(passphrase, &self.salt, &self.kdf_params)?;
        self.derived_key = Some(key);

        // 创建空保险库并加密
        let vault = Vault::default();
        let json = serde_json::to_string(&vault)?;
        let encrypted = encrypt(json.as_bytes(), &key)?;
        let encrypted_json = serde_json::to_string(&encrypted)?;
        
        self.storage.save(&encrypted_json, &self.salt)?;

        Ok(())
    }

    /// 解封保险库
    pub fn unseal(&mut self, passphrase: &str) -> anyhow::Result<()> {
        // 加载盐值
        self.salt = self.storage.load_salt()?;
        
        // 派生密钥
        let key = derive_key(passphrase, &self.salt, &self.kdf_params)?;
        self.derived_key = Some(key);
        
        // 验证密钥是否正确
        let _ = self.load_decrypted()?;
        
        Ok(())
    }

    /// 使用已派生的密钥解封（用于自动解锁 Token 流程）
    pub fn unseal_with_derived_key(&mut self, key: [u8; 32]) -> anyhow::Result<()> {
        self.salt = self.storage.load_salt()?;
        // 先验证 key 是否正确，再设置 derived_key，避免错误 key 导致 is_unsealed() 为 true
        let _ = self.load_decrypted_with_key(&key)?;
        self.derived_key = Some(key);
        Ok(())
    }

    /// 获取当前派生密钥（仅当已解封时；用于绑定自动解锁 Token）
    pub fn get_derived_key(&self) -> Option<[u8; 32]> {
        self.derived_key
    }

    /// 封锁保险库
    pub fn seal(&mut self) {
        self.derived_key = None;
    }

    /// 使用指定 key 加载并解密保险库（用于 unseal_with_derived_key 校验）
    fn load_decrypted_with_key(&self, key: &[u8; 32]) -> anyhow::Result<Vault> {
        let encrypted_json = self.storage.load()?;
        let encrypted: EncryptedData = serde_json::from_str(&encrypted_json)?;
        let plaintext = decrypt(&encrypted, key)?;
        let vault: Vault = serde_json::from_slice(&plaintext)?;
        Ok(vault)
    }

    /// 加载并解密保险库
    fn load_decrypted(&self) -> anyhow::Result<Vault> {
        let key = self.derived_key.ok_or_else(|| anyhow::anyhow!("Vault is sealed"))?;
        self.load_decrypted_with_key(&key)
    }

    /// 加载保险库
    pub fn load(&self) -> anyhow::Result<Vault> {
        self.load_decrypted()
    }

    /// 保存保险库
    pub fn save(&self, vault: &Vault) -> anyhow::Result<()> {
        let key = self.derived_key.ok_or_else(|| anyhow::anyhow!("Vault is sealed"))?;
        
        let json = serde_json::to_string(vault)?;
        let encrypted = encrypt(json.as_bytes(), &key)?;
        let encrypted_json = serde_json::to_string(&encrypted)?;
        
        self.storage.save(&encrypted_json, &self.salt)?;
        Ok(())
    }

    /// 检查保险库是否存在
    pub fn exists(&self) -> bool {
        self.storage.exists()
    }

    /// 检查是否已解封
    pub fn is_unsealed(&self) -> bool {
        self.derived_key.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn test_init_and_unseal() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_path_buf();
        
        // 删除临时文件，让 init 创建新文件
        drop(temp_file);
        
        let kdf_params = KdfParams {
            memory_cost: 4096, // 测试用较小的内存
            time_cost: 1,
            parallelism: 1,
        };
        
        let mut manager = VaultManager::new(path.clone(), kdf_params);
        
        // 初始化
        manager.init("test-password").unwrap();
        assert!(manager.is_unsealed());
        assert!(manager.exists());
        
        // 封锁
        manager.seal();
        assert!(!manager.is_unsealed());
        
        // 解封
        manager.unseal("test-password").unwrap();
        assert!(manager.is_unsealed());
        
        // 错误密码应该失败
        manager.seal();
        let result = manager.unseal("wrong-password");
        assert!(result.is_err());
    }

    #[test]
    fn test_save_and_load() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_path_buf();
        drop(temp_file);
        
        let kdf_params = KdfParams {
            memory_cost: 4096,
            time_cost: 1,
            parallelism: 1,
        };
        
        let mut manager = VaultManager::new(path, kdf_params);
        manager.init("test-password").unwrap();
        
        // 加载空保险库
        let vault = manager.load().unwrap();
        assert!(vault.providers.is_empty());
        
        // 保存并重新加载
        manager.save(&vault).unwrap();
        let vault2 = manager.load().unwrap();
        assert_eq!(vault.providers.len(), vault2.providers.len());
    }

    #[test]
    fn test_unseal_with_derived_key() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_path_buf();
        drop(temp_file);

        let kdf_params = KdfParams {
            memory_cost: 4096,
            time_cost: 1,
            parallelism: 1,
        };

        let mut manager = VaultManager::new(path, kdf_params);
        manager.init("test-password").unwrap();
        assert!(manager.is_unsealed());

        let derived_key = manager.get_derived_key().unwrap();
        manager.seal();
        assert!(!manager.is_unsealed());

        manager.unseal_with_derived_key(derived_key).unwrap();
        assert!(manager.is_unsealed());
        let vault = manager.load().unwrap();
        assert!(vault.providers.is_empty());
    }

    #[test]
    fn test_unseal_with_derived_key_wrong_key_fails() {
        let temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_path_buf();
        drop(temp_file);

        let kdf_params = KdfParams {
            memory_cost: 4096,
            time_cost: 1,
            parallelism: 1,
        };

        let mut manager = VaultManager::new(path, kdf_params);
        manager.init("test-password").unwrap();
        manager.seal();

        let wrong_key = [0u8; 32];
        let result = manager.unseal_with_derived_key(wrong_key);
        assert!(result.is_err());
        assert!(!manager.is_unsealed());
    }
}
