//! 保险库格式定义

use serde::{Deserialize, Serialize};

/// 保险库
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vault {
    /// 版本
    pub version: String,
    /// Provider 列表
    pub providers: Vec<Provider>,
    /// TOTP 配置
    #[serde(skip_serializing_if = "Option::is_none")]
    pub totp: Option<TotpConfig>,
}

/// Provider 类型
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderType {
    ApiKey,
    OAuth2,
    Basic,
    UsernamePassword,
    Custom,
}

/// 凭证数据（结构化，根据类型不同）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CredentialData {
    /// API Key / Token 等单一字符串凭证
    Simple { value: String },
    /// 用户名+密码凭证
    UsernamePassword { username: String, password: String },
    /// 自定义键值对凭证
    Custom { fields: std::collections::HashMap<String, String> },
}

impl Default for CredentialData {
    fn default() -> Self {
        CredentialData::Simple { value: String::new() }
    }
}

/// Provider
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    /// 名称
    pub name: String,
    /// 类型
    #[serde(rename = "type")]
    pub provider_type: ProviderType,
    /// 结构化凭证
    #[serde(default)]
    pub credential: CredentialData,
    /// 元数据
    #[serde(default)]
    pub metadata: ProviderMetadata,
}

/// Provider 元数据
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderMetadata {
    /// 描述
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// 服务基础 URL（用于 OpenClaw 配置生成及 HTTP 代理默认目标）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// 标签
    #[serde(default)]
    pub tags: Vec<String>,
    /// 创建时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// 更新时间
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// TOTP 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TotpConfig {
    /// 是否启用
    pub enabled: bool,
    /// 加密的种子
    pub secret: String,
    /// 算法
    #[serde(default = "default_totp_algorithm")]
    pub algorithm: String,
    /// 位数
    #[serde(default = "default_totp_digits")]
    pub digits: u32,
    /// 周期
    #[serde(default = "default_totp_period")]
    pub period: u32,
    /// 备用码
    #[serde(default)]
    pub backup_codes: Vec<String>,
}

fn default_totp_algorithm() -> String { "SHA1".to_string() }
fn default_totp_digits() -> u32 { 6 }
fn default_totp_period() -> u32 { 30 }

impl Default for Vault {
    fn default() -> Self {
        Self {
            version: "1.0".to_string(),
            providers: Vec::new(),
            totp: None,
        }
    }
}
