//! 应用状态定义

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::config::DaemonConfig;
use crate::vault::VaultManager;

/// 运行模式
#[derive(Debug, Clone, PartialEq)]
pub enum VaultMode {
    /// 本地单用户模式（默认）
    Local,
    /// 服务端多租户模式
    Server,
}

impl VaultMode {
    pub fn from_env() -> Self {
        match std::env::var("VAULT_MODE").as_deref() {
            Ok("server") => VaultMode::Server,
            _ => VaultMode::Local,
        }
    }

    pub fn is_server(&self) -> bool {
        matches!(self, VaultMode::Server)
    }
}

/// 应用状态
pub struct AppState {
    pub config: DaemonConfig,
    /// 多用户 vault map
    /// - local 模式：key 固定为 "_local"
    /// - server 模式：key 为 username
    pub vaults: Arc<RwLock<HashMap<String, VaultManager>>>,
    /// 运行模式
    pub mode: VaultMode,
    /// vault 数据根目录（server 模式下每用户子目录）
    pub data_dir: PathBuf,
}

impl AppState {
    /// local 模式 key
    pub const LOCAL_KEY: &'static str = "_local";
    /// server 模式：团队公用 vault key
    pub const SHARED_KEY: &'static str = "_shared";

    /// 获取指定 key 的 vault（辅助方法，供 handler 使用）
    pub fn vault_key_for_user(mode: &VaultMode, username: Option<&str>) -> String {
        match mode {
            VaultMode::Local => Self::LOCAL_KEY.to_string(),
            VaultMode::Server => username
                .unwrap_or(Self::LOCAL_KEY)
                .to_string(),
        }
    }

    /// 构建用户的 vault 文件路径
    pub fn vault_path_for_user(&self, username: &str) -> PathBuf {
        match self.mode {
            VaultMode::Local => self.data_dir.join("vault.enc"),
            VaultMode::Server => self
                .data_dir
                .join(username)
                .join("vault.enc"),
        }
    }

    /// 共享 vault 路径（仅 server 模式）
    pub fn shared_vault_path(&self) -> PathBuf {
        self.data_dir.join(Self::SHARED_KEY).join("vault.enc")
    }

    /// 自动解锁存储路径（思路 B：token 验证 + 绑定 key）
    /// - Local: data_dir/auto_unlock.json
    /// - Server: data_dir/{vault_key}/auto_unlock.json
    pub fn auto_unlock_path(&self, vault_key: &str) -> PathBuf {
        match self.mode {
            VaultMode::Local => self.data_dir.join("auto_unlock.json"),
            VaultMode::Server => self.data_dir.join(vault_key).join("auto_unlock.json"),
        }
    }
}
