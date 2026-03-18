//! 配置模块

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonConfig {
    /// 主密钥配置
    #[serde(default)]
    pub master_key: MasterKeyConfig,

    /// TOTP 配置
    #[serde(default)]
    pub totp: TotpConfig,

    /// 会话配置
    #[serde(default)]
    pub session: SessionConfig,

    /// 安全配置
    #[serde(default)]
    pub security: SecurityConfig,

    /// 路径配置
    #[serde(default)]
    pub paths: PathsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterKeyConfig {
    /// 来源: env, file, interactive
    #[serde(default = "default_master_key_source")]
    pub source: String,

    /// 环境变量名
    #[serde(default = "default_env_var")]
    pub env_var: String,

    /// 文件路径
    pub path: Option<String>,
}

fn default_master_key_source() -> String {
    "interactive".to_string()
}

fn default_env_var() -> String {
    "BLINGSEC_MASTER_PASSWORD".to_string()
}

impl Default for MasterKeyConfig {
    fn default() -> Self {
        Self {
            source: default_master_key_source(),
            env_var: default_env_var(),
            path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TotpConfig {
    /// 是否启用 TOTP
    #[serde(default)]
    pub enabled: bool,

    /// 是否强制启用
    #[serde(default)]
    pub required: bool,

    /// 时间步长（秒）
    #[serde(default = "default_totp_time_step")]
    pub time_step: u32,

    /// 验证码位数
    #[serde(default = "default_totp_digits")]
    pub digits: u32,

    /// 允许的时间偏差
    #[serde(default = "default_totp_drift")]
    pub allowed_drift: u32,
}

fn default_totp_time_step() -> u32 { 30 }
fn default_totp_digits() -> u32 { 6 }
fn default_totp_drift() -> u32 { 1 }

impl Default for TotpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            required: false,
            time_step: default_totp_time_step(),
            digits: default_totp_digits(),
            allowed_drift: default_totp_drift(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    /// 会话模式: transient, persistent
    #[serde(default = "default_session_mode")]
    pub mode: String,

    /// 会话超时（秒）
    #[serde(default = "default_session_timeout")]
    pub timeout: u64,

    /// 最大空闲时间（秒）
    #[serde(default = "default_max_idle")]
    pub max_idle: u64,

    /// 是否自动锁库
    #[serde(default = "default_auto_lock")]
    pub auto_lock: bool,
}

fn default_session_mode() -> String { "transient".to_string() }
fn default_session_timeout() -> u64 { 1800 }
fn default_max_idle() -> u64 { 600 }
fn default_auto_lock() -> bool { true }

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            mode: default_session_mode(),
            timeout: default_session_timeout(),
            max_idle: default_max_idle(),
            auto_lock: default_auto_lock(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    /// 是否启用内存锁定
    #[serde(default = "default_mlock")]
    pub mlock: bool,

    /// 是否启用安全清零
    #[serde(default = "default_secure_zero")]
    pub secure_zero: bool,

    /// KDF 参数
    #[serde(default)]
    pub kdf: KdfConfig,
}

fn default_mlock() -> bool { true }
fn default_secure_zero() -> bool { true }

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            mlock: default_mlock(),
            secure_zero: default_secure_zero(),
            kdf: KdfConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KdfConfig {
    /// 算法: argon2id
    #[serde(default = "default_kdf_algorithm")]
    pub algorithm: String,

    /// 内存成本（KB）
    #[serde(default = "default_kdf_memory")]
    pub memory_cost: u32,

    /// 时间成本
    #[serde(default = "default_kdf_time")]
    pub time_cost: u32,

    /// 并行度
    #[serde(default = "default_kdf_parallelism")]
    pub parallelism: u32,
}

fn default_kdf_algorithm() -> String { "argon2id".to_string() }
fn default_kdf_memory() -> u32 { 65536 }
fn default_kdf_time() -> u32 { 3 }
fn default_kdf_parallelism() -> u32 { 4 }

impl Default for KdfConfig {
    fn default() -> Self {
        Self {
            algorithm: default_kdf_algorithm(),
            memory_cost: default_kdf_memory(),
            time_cost: default_kdf_time(),
            parallelism: default_kdf_parallelism(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathsConfig {
    /// 保险库文件路径
    #[serde(default = "default_vault_path")]
    pub vault: String,

    /// 审计数据库路径
    #[serde(default = "default_audit_path")]
    pub audit: String,
}

fn default_vault_path() -> String { "~/.blingsec/vault.enc".to_string() }
fn default_audit_path() -> String { "~/.blingsec/audit.db".to_string() }

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            vault: default_vault_path(),
            audit: default_audit_path(),
        }
    }
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            master_key: MasterKeyConfig::default(),
            totp: TotpConfig::default(),
            session: SessionConfig::default(),
            security: SecurityConfig::default(),
            paths: PathsConfig::default(),
        }
    }
}

/// 加载配置文件
pub fn load(path: &Path) -> Result<DaemonConfig> {
    if !path.exists() {
        return Ok(DaemonConfig::default());
    }

    let content = std::fs::read_to_string(path)?;
    let config: DaemonConfig = json5::from_str(&content).unwrap_or_default();
    Ok(config)
}
