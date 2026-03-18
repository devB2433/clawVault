//! Blingsec Resolver
//!
//! OpenClaw SecretRef exec provider
//!
//! 用法：
//!   本地模式：blingsec-resolver（连接 127.0.0.1:50001）
//!   远程模式：blingsec-resolver --daemon-url https://vault.company.com:50001 --token YOUR_TOKEN

use anyhow::Result;
use clap::Parser;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::time::Duration;

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about = "Blingsec Resolver — OpenClaw SecretRef exec provider",
    long_about = None
)]
struct Args {
    /// Vault daemon URL（本地默认 http://127.0.0.1:50001，远程填服务器地址）
    #[arg(long, env = "BLINGSEC_DAEMON_URL", default_value = "http://127.0.0.1:50001")]
    daemon_url: String,

    /// API Token（server 模式必填，或从 BLINGSEC_TOKEN 环境变量读取）
    #[arg(long, env = "BLINGSEC_TOKEN")]
    token: Option<String>,

    /// 自动解锁 Token（Vault 已锁时带此参数可触发 Daemon 自动解锁）
    #[arg(long, env = "BLINGSEC_UNLOCK_TOKEN")]
    unlock_token: Option<String>,

    /// 请求超时（秒）
    #[arg(long, env = "BLINGSEC_TIMEOUT", default_value = "30")]
    timeout: u64,
}

/// SecretRef 请求（OpenClaw 协议）
#[derive(Debug, Deserialize)]
struct SecretRequest {
    #[serde(rename = "protocolVersion", alias = "protocol_version")]
    protocol_version: u32,
    provider: String,
    ids: Vec<String>,
}

/// SecretRef 响应（OpenClaw 协议）
#[derive(Debug, Serialize)]
struct SecretResponse {
    #[serde(rename = "protocolVersion")]
    protocol_version: u32,
    values: HashMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    errors: Option<HashMap<String, ErrorInfo>>,
}

/// 错误信息
#[derive(Debug, Serialize)]
struct ErrorInfo {
    message: String,
}

/// MCP 请求
#[derive(Debug, Serialize)]
struct McpRequest {
    jsonrpc: String,
    id: String,
    method: String,
    params: McpParams,
}

#[derive(Debug, Serialize)]
struct McpParams {
    name: String,
    arguments: HashMap<String, Value>,
}

/// MCP 响应
#[derive(Debug, Deserialize)]
struct McpResponse {
    result: Option<McpResult>,
    error: Option<McpError>,
}

#[derive(Debug, Deserialize)]
struct McpResult {
    content: Vec<ContentItem>,
}

#[derive(Debug, Deserialize)]
struct ContentItem {
    text: String,
}

#[derive(Debug, Deserialize)]
struct McpError {
    message: String,
}

/// Daemon get_credential 返回结构
#[derive(Debug, Deserialize)]
struct CredentialResult {
    status: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    credential: Option<Value>,
}

/// 凭证类型
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum CredentialValue {
    Simple { value: String },
    UsernamePassword { username: String, password: String },
    Custom { fields: HashMap<String, String> },
}

/// 解析后的 credential ID
/// 支持格式（优先 `/` 以符合 OpenClaw id 校验 ^[A-Za-z0-9][A-Za-z0-9._:/-]{0,255}$）：
///   "provider_name"            → 整个凭证
///   "provider_name/username"    → 只取 username 字段（推荐）
///   "provider_name/password"    → 只取 password 字段（推荐）
///   "provider_name/field"       → Custom 类型取指定 field
///   "provider_name#username"   → 同上（兼容旧配置，OpenClaw 可能拒绝 #）
struct ParsedId {
    provider: String,
    subfield: Option<String>,
    original: String,
}

impl ParsedId {
    fn parse(id: &str) -> Self {
        // 优先 `/`：符合 OpenClaw；最后一段为 subfield
        let parts: Vec<&str> = id.split('/').collect();
        if parts.len() >= 2 {
            let sub = parts[parts.len() - 1];
            let prov = parts[..parts.len() - 1].join("/");
            return ParsedId {
                provider: prov,
                subfield: if sub.is_empty() { None } else { Some(sub.to_string()) },
                original: id.to_string(),
            };
        }
        // 兼容 `#` 分隔符
        if let Some(pos) = id.find('#') {
            let (provider, rest) = id.split_at(pos);
            let subfield = rest[1..].to_string();
            return ParsedId {
                provider: provider.to_string(),
                subfield: if subfield.is_empty() { None } else { Some(subfield) },
                original: id.to_string(),
            };
        }
        ParsedId {
            provider: id.to_string(),
            subfield: None,
            original: id.to_string(),
        }
    }
}

fn main() -> Result<()> {
    let args = Args::parse();

    // 读取 token（命令行 > 环境变量）
    let token = args.token.clone();

    // 读取 stdin
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;

    // 解析 SecretRef 请求
    let request: SecretRequest = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(e) => {
            let response = SecretResponse {
                protocol_version: 1,
                values: HashMap::new(),
                errors: Some(HashMap::from([(
                    "_parse".to_string(),
                    ErrorInfo {
                        message: format!("Failed to parse request: {}", e),
                    },
                )])),
            };
            println!("{}", serde_json::to_string(&response)?);
            return Ok(());
        }
    };

    // 逐个获取凭证
    let mut values = HashMap::new();
    let mut errors = HashMap::new();

    for id in &request.ids {
        let parsed = ParsedId::parse(id);
        match get_credential(
            &args.daemon_url,
            &parsed,
            token.as_deref(),
            args.unlock_token.as_deref(),
            args.timeout,
        ) {
            Ok(cred) => {
                values.insert(id.clone(), cred);
            }
            Err(e) => {
                errors.insert(id.clone(), ErrorInfo { message: e.to_string() });
            }
        }
    }

    let response = SecretResponse {
        protocol_version: request.protocol_version,
        values,
        errors: if errors.is_empty() { None } else { Some(errors) },
    };
    println!("{}", serde_json::to_string(&response)?);

    Ok(())
}

/// 从 Daemon 获取凭证
fn get_credential(
    daemon_url: &str,
    parsed: &ParsedId,
    token: Option<&str>,
    unlock_token: Option<&str>,
    timeout: u64,
) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout))
        .build()?;

    let mut arguments: HashMap<String, Value> = HashMap::new();
    arguments.insert("provider".to_string(), Value::String(parsed.provider.clone()));

    // server 模式：注入 _token
    if let Some(t) = token {
        arguments.insert("_token".to_string(), Value::String(t.to_string()));
    }
    // 自动解锁：Vault 已锁时 Daemon 用此 token 自动解锁
    if let Some(u) = unlock_token {
        arguments.insert("_unlock_token".to_string(), Value::String(u.to_string()));
    }

    let mcp_request = McpRequest {
        jsonrpc: "2.0".to_string(),
        id: "1".to_string(),
        method: "tools/call".to_string(),
        params: McpParams {
            name: "get_credential".to_string(),
            arguments,
        },
    };

    let resp = client
        .post(format!("{}/mcp", daemon_url))
        .json(&mcp_request)
        .send()?;

    if !resp.status().is_success() {
        anyhow::bail!("HTTP error: {}", resp.status());
    }

    let mcp_response: McpResponse = resp.json()?;

    if let Some(err) = mcp_response.error {
        anyhow::bail!("MCP error: {}", err.message);
    }

    let result = mcp_response.result
        .ok_or_else(|| anyhow::anyhow!("Empty MCP result"))?;
    let content = result.content.first()
        .ok_or_else(|| anyhow::anyhow!("No content in MCP result"))?;

    let cred_result: CredentialResult = serde_json::from_str(&content.text)
        .map_err(|e| anyhow::anyhow!("Failed to parse credential result: {}", e))?;

    if cred_result.status != "ok" {
        anyhow::bail!("{}", cred_result.error);
    }

    let cred_value = cred_result.credential
        .ok_or_else(|| anyhow::anyhow!("No credential in response"))?;

    let typed: CredentialValue = serde_json::from_value(cred_value)
        .map_err(|e| anyhow::anyhow!("Failed to parse credential type: {}", e))?;

    // 根据子字段语法提取值
    extract_credential_value(typed, parsed.subfield.as_deref())
}

/// 从凭证中提取指定子字段（或全量）
fn extract_credential_value(cred: CredentialValue, subfield: Option<&str>) -> Result<String> {
    match cred {
        CredentialValue::Simple { value } => {
            if let Some(field) = subfield {
                anyhow::bail!(
                    "Simple credential does not support subfield '{}' (it has no named fields)",
                    field
                );
            }
            Ok(value)
        }
        CredentialValue::UsernamePassword { username, password } => {
            match subfield {
                None => {
                    // 无子字段：返回 JSON 对象
                    Ok(serde_json::json!({
                        "username": username,
                        "password": password
                    }).to_string())
                }
                Some("username") => Ok(username),
                Some("password") => Ok(password),
                Some(other) => anyhow::bail!(
                    "UsernamePassword credential has no field '{}' (available: username, password)",
                    other
                ),
            }
        }
        CredentialValue::Custom { fields } => {
            match subfield {
                None => Ok(serde_json::to_string(&fields)?),
                Some(field) => {
                    fields.get(field)
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!(
                            "Custom credential has no field '{}' (available: {})",
                            field,
                            fields.keys().cloned().collect::<Vec<_>>().join(", ")
                        ))
                }
            }
        }
    }
}
