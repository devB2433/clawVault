//! 保险库存储

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// 存储文件头
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StorageHeader {
    /// 版本
    version: String,
    /// 盐值 (Base64)
    salt: String,
    /// 加密数据
    data: String,
}

/// 保险库存储
pub struct VaultStorage {
    path: PathBuf,
}

impl VaultStorage {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// 检查保险库是否存在
    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// 加载保险库（加密数据）
    pub fn load(&self) -> Result<String> {
        let mut file = fs::File::open(&self.path)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        
        let header: StorageHeader = serde_json::from_str(&content)?;
        Ok(header.data)
    }

    /// 加载盐值
    pub fn load_salt(&self) -> Result<Vec<u8>> {
        let mut file = fs::File::open(&self.path)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        
        let header: StorageHeader = serde_json::from_str(&content)?;
        use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
        let salt = BASE64.decode(&header.salt)?;
        Ok(salt)
    }

    /// 保存保险库（加密数据）
    pub fn save(&self, content: &str, salt: &[u8]) -> Result<()> {
        // 确保目录存在
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
        let header = StorageHeader {
            version: "1.0".to_string(),
            salt: BASE64.encode(salt),
            data: content.to_string(),
        };

        let json = serde_json::to_string(&header)?;
        let mut file = fs::File::create(&self.path)?;
        file.write_all(json.as_bytes())?;

        // 设置文件权限（仅 Unix）
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600))?;
        }

        Ok(())
    }
}
