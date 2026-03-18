//! MCP 请求处理

use axum::extract::State;
use axum::Json;
use serde_json::Value;
use std::sync::Arc;

use super::types::*;
use crate::auto_unlock;
use crate::crypto::KdfParams;
use crate::state::VaultMode;
use crate::vault::VaultManager;
use crate::AppState;

pub async fn handle_health() -> &'static str {
    "OK"
}

pub async fn handle_mcp(
    State(state): State<Arc<AppState>>,
    Json(request): Json<McpRequest>,
) -> Json<McpResponse> {
    match request.method.as_str() {
        "initialize" => handle_initialize(request),
        "tools/list" => handle_tools_list(request),
        "tools/call" => handle_tools_call(state, request).await,
        _ => Json(McpResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id,
            result: None,
            error: Some(McpError {
                code: -32601,
                message: "Method not found".to_string(),
            }),
        }),
    }
}

/// 若 Vault 已锁且 args 带 _unlock_token，尝试自动解锁（思路 B）
async fn ensure_auto_unlock_if_locked(
    state: &Arc<AppState>,
    vault_key: &str,
    args: &Value,
) -> Result<(), Value> {
    let is_locked = {
        let vaults = state.vaults.read().await;
        vaults
            .get(vault_key)
            .map(|m| !m.is_unsealed())
            .unwrap_or(true)
    };
    if !is_locked {
        return Ok(());
    }
    let token = match args.get("_unlock_token").and_then(|v| v.as_str()) {
        Some(t) => t,
        None => return Err(serde_json::json!({ "status": "error", "error": "Vault is locked; provide passphrase (vault_unlock) or _unlock_token for auto-unlock" })),
    };
    auto_unlock::try_unlock_with_token(state, vault_key, token)
        .await
        .map_err(|e| serde_json::json!({ "status": "error", "error": e }))
}

/// 从 MCP 请求参数中提取 token，解析出 username
/// - server 模式：从 args._token 字段读取，验证 API Token
/// - local 模式：返回固定 key "_local"
async fn resolve_vault_key(state: &Arc<AppState>, args: &Value) -> Result<String, String> {
    match state.mode {
        VaultMode::Local => Ok(AppState::LOCAL_KEY.to_string()),
        VaultMode::Server => {
            let token = args.get("_token")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Authentication required: missing _token".to_string())?;

            let db_path = crate::users::db_path(&state.data_dir);
            let store = crate::users::UserStore::open(&db_path)
                .map_err(|e| format!("DB error: {}", e))?;
            store.find_user_by_token(token)
                .map_err(|e| format!("Token lookup failed: {}", e))?
                .ok_or_else(|| "Invalid or expired token".to_string())
        }
    }
}

fn handle_initialize(request: McpRequest) -> Json<McpResponse> {
    Json(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: request.id,
        result: Some(serde_json::json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "blingsec-daemon",
                "version": "0.1.0"
            }
        })),
        error: None,
    })
}

fn handle_tools_list(request: McpRequest) -> Json<McpResponse> {
    Json(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: request.id,
        result: Some(serde_json::json!({
            "tools": [
                {
                    "name": "get_credential",
                    "description": "获取指定 Provider 的凭证",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "provider": {
                                "type": "string",
                                "description": "Provider 名称"
                            }
                        },
                        "required": ["provider"]
                    }
                },
                {
                    "name": "list_providers",
                    "description": "列出所有可用的 Provider",
                    "inputSchema": {
                        "type": "object",
                        "properties": {}
                    }
                },
                {
                    "name": "search_providers",
                    "description": "搜索可用的 Provider（按名称或描述模糊匹配）",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "query": {
                                "type": "string",
                                "description": "搜索关键词"
                            },
                            "max_results": {
                                "type": "integer",
                                "description": "最大结果数（默认10）"
                            }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "get_provider_info",
                    "description": "获取指定 Provider 的详情（不含凭证）",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "provider": {
                                "type": "string",
                                "description": "Provider 名称"
                            }
                        },
                        "required": ["provider"]
                    }
                },
                {
                    "name": "create_provider",
                    "description": "创建新的 Provider",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": {
                                "type": "string",
                                "description": "Provider 名称"
                            },
                            "type": {
                                "type": "string",
                                "description": "Provider 类型 (api_key, oauth2, basic, custom)"
                            },
                            "credential": {
                                "type": "string",
                                "description": "凭证内容"
                            },
                            "description": {
                                "type": "string",
                                "description": "描述"
                            }
                        },
                        "required": ["name", "type", "credential"]
                    }
                },
                {
                    "name": "delete_provider",
                    "description": "删除 Provider",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": {
                                "type": "string",
                                "description": "Provider 名称"
                            }
                        },
                        "required": ["name"]
                    }
                },
                {
                    "name": "update_provider",
                    "description": "更新 Provider 凭证或描述",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "name": {
                                "type": "string",
                                "description": "Provider 名称"
                            },
                            "credential": {
                                "type": "string",
                                "description": "新凭证（api_key 类型）"
                            },
                            "username": {
                                "type": "string",
                                "description": "新用户名（username_password 类型）"
                            },
                            "password": {
                                "type": "string",
                                "description": "新密码（username_password 类型）"
                            },
                            "description": {
                                "type": "string",
                                "description": "新描述"
                            }
                        },
                        "required": ["name"]
                    }
                },
                {
                    "name": "execute",
                    "description": "注入凭证并调用上游 API",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "provider": {
                                "type": "string",
                                "description": "Provider 名称"
                            },
                            "method": {
                                "type": "string",
                                "description": "HTTP 方法（默认 POST）"
                            },
                            "url": {
                                "type": "string",
                                "description": "目标 URL"
                            },
                            "headers": {
                                "type": "object",
                                "description": "额外请求头"
                            },
                            "body": {
                                "type": "string",
                                "description": "请求体（JSON 字符串）"
                            }
                        },
                        "required": ["provider", "url"]
                    }
                },
                {
                    "name": "vault_status",
                    "description": "获取保险库状态",
                    "inputSchema": {
                        "type": "object",
                        "properties": {}
                    }
                },
                {
                    "name": "vault_init",
                    "description": "初始化保险库",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "passphrase": {
                                "type": "string",
                                "description": "主密码（至少8位）"
                            }
                        },
                        "required": ["passphrase"]
                    }
                },
                {
                    "name": "vault_unlock",
                    "description": "解锁保险库",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "passphrase": {
                                "type": "string",
                                "description": "主密码"
                            }
                        },
                        "required": ["passphrase"]
                    }
                },
                {
                    "name": "vault_lock",
                    "description": "锁定保险库",
                    "inputSchema": {
                        "type": "object",
                        "properties": {}
                    }
                },
                {
                    "name": "shared_vault_status",
                    "description": "获取团队公用保险库状态（仅 server 模式）",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "shared_vault_init",
                    "description": "初始化团队公用保险库",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "passphrase": { "type": "string", "description": "主密码" } },
                        "required": ["passphrase"]
                    }
                },
                {
                    "name": "shared_vault_unlock",
                    "description": "解锁团队公用保险库",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "passphrase": { "type": "string" } },
                        "required": ["passphrase"]
                    }
                },
                {
                    "name": "shared_vault_lock",
                    "description": "锁定团队公用保险库",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "list_users",
                    "description": "列出所有用户（仅管理员）",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "set_admin",
                    "description": "设置用户是否为管理员（仅管理员可调）",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "username": { "type": "string" },
                            "is_admin": { "type": "boolean" }
                        },
                        "required": ["username", "is_admin"]
                    }
                },
                {
                    "name": "bind_auto_unlock_token",
                    "description": "绑定自动解锁 Token（Vault 须已解锁）；请求带 _unlock_token 时可自动解锁",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "token": { "type": "string", "description": "自动解锁 Token（至少8位）" } },
                        "required": ["token"]
                    }
                },
                {
                    "name": "rotate_auto_unlock_token",
                    "description": "轮换自动解锁 Token（Vault 须已解锁）；旧 Token 失效",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "new_token": { "type": "string", "description": "新 Token（至少8位）" } },
                        "required": ["new_token"]
                    }
                },
                {
                    "name": "revoke_auto_unlock",
                    "description": "撤销自动解锁，之后仅能用主密码解锁",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "auto_unlock_status",
                    "description": "是否已配置自动解锁",
                    "inputSchema": { "type": "object", "properties": {} }
                }
            ]
        })),
        error: None,
    })
}

async fn handle_tools_call(state: Arc<AppState>, request: McpRequest) -> Json<McpResponse> {
    let params: ToolCallParams = match request.params {
        Some(p) => serde_json::from_value(p).unwrap_or_default(),
        None => {
            return Json(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: request.id,
                result: None,
                error: Some(McpError {
                    code: -32602,
                    message: "Invalid params".to_string(),
                }),
            });
        }
    };

    let result = match params.name.as_str() {
        "get_credential" => handle_get_credential(state, params.arguments).await,
        "list_providers" => handle_list_providers(state, params.arguments).await,
        "search_providers" => handle_search_providers(state, params.arguments).await,
        "get_provider_info" => handle_get_provider_info(state, params.arguments).await,
        "create_provider" => handle_create_provider(state, params.arguments).await,
        "update_provider" => handle_update_provider(state, params.arguments).await,
        "delete_provider" => handle_delete_provider(state, params.arguments).await,
        "execute" => handle_execute(state, params.arguments).await,
        "vault_status" => handle_vault_status(state, params.arguments).await,
        "vault_init" => handle_vault_init(state, params.arguments).await,
        "vault_unlock" => handle_vault_unlock(state, params.arguments).await,
        "vault_lock" => handle_vault_lock(state, params.arguments).await,
        // server 模式专属工具
        "register_user" => handle_register_user(state, params.arguments).await,
        "system_login" => handle_system_login(state, params.arguments).await,
        "create_token" => handle_create_token(state, params.arguments).await,
        "list_tokens" => handle_list_tokens(state, params.arguments).await,
        "revoke_token" => handle_revoke_token(state, params.arguments).await,
        "shared_vault_status" => handle_shared_vault_status(state, params.arguments).await,
        "shared_vault_init" => handle_shared_vault_init(state, params.arguments).await,
        "shared_vault_unlock" => handle_shared_vault_unlock(state, params.arguments).await,
        "shared_vault_lock" => handle_shared_vault_lock(state, params.arguments).await,
        "list_users" => handle_list_users(state, params.arguments).await,
        "set_admin" => handle_set_admin(state, params.arguments).await,
        "bind_auto_unlock_token" => handle_bind_auto_unlock_token(state, params.arguments).await,
        "rotate_auto_unlock_token" => handle_rotate_auto_unlock_token(state, params.arguments).await,
        "revoke_auto_unlock" => handle_revoke_auto_unlock(state, params.arguments).await,
        "auto_unlock_status" => handle_auto_unlock_status(state, params.arguments).await,
        _ => serde_json::json!({
            "error": format!("Unknown tool: {}", params.name)
        }),
    };

    Json(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: request.id,
        result: Some(serde_json::json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string(&result).unwrap_or_default()
            }]
        })),
        error: None,
    })
}

fn credential_to_json(p: &crate::vault::Provider) -> Value {
    let cred_json = match &p.credential {
        crate::vault::CredentialData::Simple { value } => serde_json::json!({
            "type": "simple",
            "value": value
        }),
        crate::vault::CredentialData::UsernamePassword { username, password } => serde_json::json!({
            "type": "username_password",
            "username": username,
            "password": password
        }),
        crate::vault::CredentialData::Custom { fields } => serde_json::json!({
            "type": "custom",
            "fields": fields
        }),
    };
    serde_json::json!({
        "provider": p.name,
        "status": "ok",
        "credential": cred_json
    })
}

async fn handle_get_credential(state: Arc<AppState>, args: Value) -> Value {
    let provider_name = args.get("provider").and_then(|v| v.as_str()).unwrap_or("");

    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "provider": provider_name, "status": "error", "error": e }),
    };

    if let Err(e) = ensure_auto_unlock_if_locked(&state, &vault_key, &args).await {
        return serde_json::json!({ "provider": provider_name, "status": "error", "error": e.get("error").and_then(|v| v.as_str()).unwrap_or("Vault is locked") });
    }

    let vaults = state.vaults.read().await;
    // 1) 先查个人 vault
    if let Some(manager) = vaults.get(&vault_key) {
        if manager.is_unsealed() {
            if let Ok(vault_data) = manager.load() {
                if let Some(p) = vault_data.providers.iter().find(|p| p.name == provider_name) {
                    return credential_to_json(p);
                }
                if !state.mode.is_server() {
                    return serde_json::json!({
                        "provider": provider_name,
                        "status": "error",
                        "error": "Provider not found"
                    });
                }
            }
        } else {
            return serde_json::json!({
                "provider": provider_name,
                "status": "error",
                "error": "Vault is locked or not initialized"
            });
        }
    } else if !state.mode.is_server() {
        return serde_json::json!({
            "provider": provider_name,
            "status": "error",
            "error": "Vault is locked or not initialized"
        });
    }

    // 2) Server 模式：个人未找到时查共享 vault
    if state.mode.is_server() {
        let shared_key = AppState::SHARED_KEY.to_string();
        if let Some(manager) = vaults.get(&shared_key) {
            if manager.is_unsealed() {
                if let Ok(vault_data) = manager.load() {
                    if let Some(p) = vault_data.providers.iter().find(|p| p.name == provider_name) {
                        return credential_to_json(p);
                    }
                }
            }
        }
    }

    serde_json::json!({
        "provider": provider_name,
        "status": "error",
        "error": "Provider not found"
    })
}

fn provider_to_json(p: &crate::vault::Provider, scope: &str) -> Value {
    serde_json::json!({
        "name": p.name,
        "type": match p.provider_type {
            crate::vault::ProviderType::ApiKey => "api_key",
            crate::vault::ProviderType::OAuth2 => "oauth2",
            crate::vault::ProviderType::Basic => "basic",
            crate::vault::ProviderType::UsernamePassword => "username_password",
            crate::vault::ProviderType::Custom => "custom",
        },
        "description": p.metadata.description,
        "base_url": p.metadata.base_url,
        "tags": p.metadata.tags,
        "created_at": p.metadata.created_at,
        "updated_at": p.metadata.updated_at,
        "scope": scope,
    })
}

async fn handle_list_providers(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "providers": [], "status": "error", "error": e }),
    };

    let vaults = state.vaults.read().await;
    let mut providers: Vec<Value> = vec![];

    if let Some(manager) = vaults.get(&vault_key) {
        if manager.is_unsealed() {
            if let Ok(vault_data) = manager.load() {
                for p in &vault_data.providers {
                    providers.push(provider_to_json(p, "personal"));
                }
            }
        }
    }

    if state.mode.is_server() {
        let shared_key = AppState::SHARED_KEY.to_string();
        if let Some(manager) = vaults.get(&shared_key) {
            if manager.is_unsealed() {
                if let Ok(vault_data) = manager.load() {
                    for p in &vault_data.providers {
                        providers.push(provider_to_json(p, "shared"));
                    }
                }
            }
        }
    }

    serde_json::json!({
        "providers": providers,
        "status": "ok"
    })
}

async fn handle_create_provider(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = if args.get("scope").and_then(|v| v.as_str()) == Some("shared") {
        if !state.mode.is_server() {
            return serde_json::json!({ "success": false, "error": "scope=shared is only available in server mode" });
        }
        let caller = match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        };
        let db_path = crate::users::db_path(&state.data_dir);
        if let Ok(store) = crate::users::UserStore::open(&db_path) {
            if !store.is_admin(&caller).unwrap_or(false) {
                return serde_json::json!({ "success": false, "error": "Only admin can create shared providers" });
            }
        }
        AppState::SHARED_KEY.to_string()
    } else {
        match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        }
    };

    let name = match args.get("name").and_then(|v| v.as_str()) {
        Some(n) => n.to_string(),
        None => return serde_json::json!({ "success": false, "error": "Provider name is required" }),
    };

    let provider_type_str = args.get("type").and_then(|v| v.as_str()).unwrap_or("api_key");
    let description = args.get("description").and_then(|v| v.as_str()).map(|s| s.to_string());
    let base_url = args.get("base_url").and_then(|v| v.as_str()).map(|s| s.to_string());

    let provider_type = match provider_type_str {
        "api_key" => crate::vault::ProviderType::ApiKey,
        "oauth2" => crate::vault::ProviderType::OAuth2,
        "basic" => crate::vault::ProviderType::Basic,
        "username_password" => crate::vault::ProviderType::UsernamePassword,
        "custom" => crate::vault::ProviderType::Custom,
        _ => crate::vault::ProviderType::ApiKey,
    };

    let credential = match provider_type {
        crate::vault::ProviderType::UsernamePassword | crate::vault::ProviderType::Basic => {
            let username = args.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let password = args.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if username.is_empty() || password.is_empty() {
                return serde_json::json!({
                    "success": false,
                    "error": "username and password are required for this provider type"
                });
            }
            crate::vault::CredentialData::UsernamePassword { username, password }
        }
        _ => {
            let value = args.get("credential").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if value.is_empty() {
                return serde_json::json!({ "success": false, "error": "credential is required" });
            }
            crate::vault::CredentialData::Simple { value }
        }
    };

    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&vault_key) {
        Some(manager) if manager.is_unsealed() => {
            match manager.load() {
                Ok(mut vault_data) => {
                    if vault_data.providers.iter().any(|p| p.name == name) {
                        return serde_json::json!({
                            "success": false,
                            "error": format!("Provider '{}' already exists", name)
                        });
                    }
                    let now = chrono::Utc::now().to_rfc3339();
                    let provider = crate::vault::Provider {
                        name: name.clone(),
                        provider_type,
                        credential,
                        metadata: crate::vault::ProviderMetadata {
                            description,
                            base_url,
                            tags: vec![],
                            created_at: Some(now.clone()),
                            updated_at: Some(now),
                        },
                    };
                    vault_data.providers.push(provider);
                    match manager.save(&vault_data) {
                        Ok(()) => serde_json::json!({
                            "success": true,
                            "message": format!("Provider '{}' created successfully", name),
                            "name": name
                        }),
                        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to save provider: {}", e) })
                    }
                }
                Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to load vault: {}", e) })
            }
        }
        _ => serde_json::json!({ "success": false, "error": "Vault is locked or not initialized" })
    }
}

async fn handle_delete_provider(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = if args.get("scope").and_then(|v| v.as_str()) == Some("shared") {
        if !state.mode.is_server() {
            return serde_json::json!({ "success": false, "error": "scope=shared is only available in server mode" });
        }
        let caller = match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        };
        let db_path = crate::users::db_path(&state.data_dir);
        if let Ok(store) = crate::users::UserStore::open(&db_path) {
            if !store.is_admin(&caller).unwrap_or(false) {
                return serde_json::json!({ "success": false, "error": "Only admin can delete shared providers" });
            }
        }
        AppState::SHARED_KEY.to_string()
    } else {
        match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        }
    };

    let name = match args.get("name").and_then(|v| v.as_str()) {
        Some(n) => n,
        None => return serde_json::json!({ "success": false, "error": "Provider name is required" }),
    };

    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&vault_key) {
        Some(manager) if manager.is_unsealed() => {
            match manager.load() {
                Ok(mut vault_data) => {
                    let initial_len = vault_data.providers.len();
                    vault_data.providers.retain(|p| p.name != name);
                    if vault_data.providers.len() == initial_len {
                        return serde_json::json!({
                            "success": false,
                            "error": format!("Provider '{}' not found", name)
                        });
                    }
                    match manager.save(&vault_data) {
                        Ok(()) => serde_json::json!({
                            "success": true,
                            "message": format!("Provider '{}' deleted successfully", name)
                        }),
                        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to save vault: {}", e) })
                    }
                }
                Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to load vault: {}", e) })
            }
        }
        _ => serde_json::json!({ "success": false, "error": "Vault is locked or not initialized" })
    }
}

async fn handle_vault_status(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(_) => {
            // status 接口即使未认证也返回基本信息
            return serde_json::json!({
                "initialized": false,
                "unlocked": false,
                "mode": match state.mode { crate::state::VaultMode::Server => "server", _ => "local" }
            });
        }
    };

    let vault_path = state.vault_path_for_user(&vault_key);
    let vault_path_str = vault_path.to_string_lossy().to_string();
    let vaults = state.vaults.read().await;
    let mode_str = match state.mode {
        crate::state::VaultMode::Server => "server",
        _ => "local",
    };
    match vaults.get(&vault_key) {
        Some(manager) => serde_json::json!({
            "initialized": manager.exists(),
            "unlocked": manager.is_unsealed(),
            "vault_path": vault_path_str,
            "mode": mode_str
        }),
        None => serde_json::json!({
            "initialized": false,
            "unlocked": false,
            "vault_path": vault_path_str,
            "mode": mode_str
        })
    }
}

async fn handle_vault_init(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };

    let passphrase = match args.get("passphrase").and_then(|v| v.as_str()) {
        Some(p) if p.len() >= 8 => p.to_string(),
        Some(_) => return serde_json::json!({ "success": false, "error": "Passphrase must be at least 8 characters" }),
        None => return serde_json::json!({ "success": false, "error": "Passphrase is required" }),
    };

    // 构建 vault 路径
    let vault_path = if state.mode.is_server() {
        state.data_dir.join(&vault_key).join("vault.enc")
    } else {
        state.data_dir.join("vault.enc")
    };

    if let Some(parent) = vault_path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return serde_json::json!({ "success": false, "error": format!("Failed to create vault directory: {}", e) });
        }
    }

    let kdf_params = KdfParams {
        memory_cost: state.config.security.kdf.memory_cost,
        time_cost: state.config.security.kdf.time_cost,
        parallelism: state.config.security.kdf.parallelism,
    };

    let mut manager = VaultManager::new(vault_path.clone(), kdf_params);
    match manager.init(&passphrase) {
        Ok(()) => {
            let mut vaults = state.vaults.write().await;
            vaults.insert(vault_key, manager);
            serde_json::json!({
                "success": true,
                "message": "Vault initialized successfully",
                "vault_path": vault_path.to_string_lossy()
            })
        }
        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to initialize vault: {}", e) })
    }
}

async fn handle_vault_unlock(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };

    let passphrase = match args.get("passphrase").and_then(|v| v.as_str()) {
        Some(p) => p.to_string(),
        None => return serde_json::json!({ "success": false, "error": "Passphrase is required" }),
    };

    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&vault_key) {
        Some(manager) => match manager.unseal(&passphrase) {
            Ok(()) => serde_json::json!({ "success": true, "message": "Vault unlocked successfully" }),
            Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to unlock vault: {}", e) }),
        },
        None => serde_json::json!({ "success": false, "error": "Vault not initialized" })
    }
}

async fn handle_vault_lock(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };

    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&vault_key) {
        Some(manager) => {
            manager.seal();
            serde_json::json!({ "success": true, "message": "Vault locked" })
        }
        None => serde_json::json!({ "success": false, "error": "Vault not initialized" })
    }
}

async fn handle_bind_auto_unlock_token(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let token = match args.get("token").and_then(|v| v.as_str()) {
        Some(t) => t,
        None => return serde_json::json!({ "success": false, "error": "token is required" }),
    };
    match auto_unlock::bind_auto_unlock_token(&state, &vault_key, token).await {
        Ok(()) => serde_json::json!({ "success": true, "message": "Auto-unlock token bound" }),
        Err(e) => serde_json::json!({ "success": false, "error": e }),
    }
}

async fn handle_rotate_auto_unlock_token(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let new_token = match args.get("new_token").and_then(|v| v.as_str()) {
        Some(t) => t,
        None => return serde_json::json!({ "success": false, "error": "new_token is required" }),
    };
    match auto_unlock::rotate_auto_unlock_token(&state, &vault_key, new_token).await {
        Ok(()) => serde_json::json!({ "success": true, "message": "Auto-unlock token rotated" }),
        Err(e) => serde_json::json!({ "success": false, "error": e }),
    }
}

async fn handle_revoke_auto_unlock(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    match auto_unlock::revoke_auto_unlock(&state, &vault_key) {
        Ok(()) => serde_json::json!({ "success": true, "message": "Auto-unlock revoked" }),
        Err(e) => serde_json::json!({ "success": false, "error": e }),
    }
}

async fn handle_auto_unlock_status(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "configured": false, "error": e }),
    };
    let configured = auto_unlock::has_auto_unlock(&state, &vault_key);
    serde_json::json!({ "configured": configured })
}

async fn handle_shared_vault_status(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "initialized": false, "unlocked": false, "error": "shared vault is only available in server mode" });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "initialized": false, "unlocked": false, "error": e }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "initialized": false, "unlocked": false, "error": "DB error" }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "initialized": false, "unlocked": false, "error": "Only admin can access shared vault status" });
    }
    let key = AppState::SHARED_KEY.to_string();
    let vaults = state.vaults.read().await;
    let path = state.shared_vault_path();
    let path_str = path.to_string_lossy().to_string();
    match vaults.get(&key) {
        Some(m) => serde_json::json!({
            "initialized": m.exists(),
            "unlocked": m.is_unsealed(),
            "vault_path": path_str,
        }),
        None => serde_json::json!({
            "initialized": false,
            "unlocked": false,
            "vault_path": path_str,
        }),
    }
}

async fn handle_shared_vault_init(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "shared vault is only available in server mode" });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "success": false, "error": "DB error" }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "success": false, "error": "Only admin can initialize shared vault" });
    }
    let passphrase = match args.get("passphrase").and_then(|v| v.as_str()) {
        Some(p) if p.len() >= 8 => p.to_string(),
        Some(_) => return serde_json::json!({ "success": false, "error": "Passphrase must be at least 8 characters" }),
        None => return serde_json::json!({ "success": false, "error": "Passphrase is required" }),
    };
    let path = state.shared_vault_path();
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return serde_json::json!({ "success": false, "error": format!("Failed to create directory: {}", e) });
        }
    }
    let kdf_params = KdfParams {
        memory_cost: state.config.security.kdf.memory_cost,
        time_cost: state.config.security.kdf.time_cost,
        parallelism: state.config.security.kdf.parallelism,
    };
    let mut manager = VaultManager::new(path.clone(), kdf_params);
    match manager.init(&passphrase) {
        Ok(()) => {
            let key = AppState::SHARED_KEY.to_string();
            let mut vaults = state.vaults.write().await;
            vaults.insert(key, manager);
            serde_json::json!({
                "success": true,
                "message": "Shared vault initialized",
                "vault_path": path.to_string_lossy()
            })
        }
        Err(e) => serde_json::json!({ "success": false, "error": format!("{}", e) }),
    }
}

async fn handle_shared_vault_unlock(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "shared vault is only available in server mode" });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "success": false, "error": "DB error" }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "success": false, "error": "Only admin can unlock shared vault" });
    }
    let passphrase = match args.get("passphrase").and_then(|v| v.as_str()) {
        Some(p) => p.to_string(),
        None => return serde_json::json!({ "success": false, "error": "Passphrase is required" }),
    };
    let key = AppState::SHARED_KEY.to_string();
    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&key) {
        Some(m) => match m.unseal(&passphrase) {
            Ok(()) => serde_json::json!({ "success": true, "message": "Shared vault unlocked" }),
            Err(e) => serde_json::json!({ "success": false, "error": format!("{}", e) }),
        },
        None => serde_json::json!({ "success": false, "error": "Shared vault not initialized" }),
    }
}

async fn handle_shared_vault_lock(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "shared vault is only available in server mode" });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "success": false, "error": "DB error" }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "success": false, "error": "Only admin can lock shared vault" });
    }
    let key = AppState::SHARED_KEY.to_string();
    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&key) {
        Some(m) => {
            m.seal();
            serde_json::json!({ "success": true, "message": "Shared vault locked" })
        }
        None => serde_json::json!({ "success": false, "error": "Shared vault not initialized" }),
    }
}

async fn handle_search_providers(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "status": "error", "error": e, "providers": [] }),
    };

    let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(10) as usize;

    let vaults = state.vaults.read().await;
    match vaults.get(&vault_key) {
        Some(manager) if manager.is_unsealed() => {
            match manager.load() {
                Ok(vault_data) => {
                    let providers: Vec<Value> = vault_data.providers.iter()
                        .filter(|p| {
                            if query.is_empty() { return true; }
                            p.name.to_lowercase().contains(&query)
                                || p.metadata.description.as_deref()
                                    .unwrap_or("")
                                    .to_lowercase()
                                    .contains(&query)
                        })
                        .take(max_results)
                        .map(|p| serde_json::json!({
                            "name": p.name,
                            "type": match p.provider_type {
                                crate::vault::ProviderType::ApiKey => "api_key",
                                crate::vault::ProviderType::OAuth2 => "oauth2",
                                crate::vault::ProviderType::Basic => "basic",
                                crate::vault::ProviderType::UsernamePassword => "username_password",
                                crate::vault::ProviderType::Custom => "custom",
                            },
                            "description": p.metadata.description,
                            "base_url": p.metadata.base_url,
                        }))
                        .collect();
                    let total = providers.len();
                    serde_json::json!({
                        "providers": providers,
                        "status": "ok",
                        "total": total
                    })
                }
                Err(e) => serde_json::json!({ "status": "error", "error": e.to_string(), "providers": [] })
            }
        }
        _ => serde_json::json!({ "status": "error", "error": "Vault is locked", "providers": [] })
    }
}

async fn handle_get_provider_info(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "status": "error", "error": e }),
    };

    let provider_name = args.get("provider").and_then(|v| v.as_str()).unwrap_or("");

    let vaults = state.vaults.read().await;
    if let Some(manager) = vaults.get(&vault_key) {
        if manager.is_unsealed() {
            if let Ok(vault_data) = manager.load() {
                if let Some(p) = vault_data.providers.iter().find(|p| p.name == provider_name) {
                    return serde_json::json!({
                        "status": "ok",
                        "name": p.name,
                        "type": match p.provider_type {
                            crate::vault::ProviderType::ApiKey => "api_key",
                            crate::vault::ProviderType::OAuth2 => "oauth2",
                            crate::vault::ProviderType::Basic => "basic",
                            crate::vault::ProviderType::UsernamePassword => "username_password",
                            crate::vault::ProviderType::Custom => "custom",
                        },
                        "description": p.metadata.description,
                        "base_url": p.metadata.base_url,
                        "tags": p.metadata.tags,
                        "created_at": p.metadata.created_at,
                        "updated_at": p.metadata.updated_at,
                        "scope": "personal",
                    });
                }
            }
        }
    }

    if state.mode.is_server() {
        let shared_key = AppState::SHARED_KEY.to_string();
        if let Some(manager) = vaults.get(&shared_key) {
            if manager.is_unsealed() {
                if let Ok(vault_data) = manager.load() {
                    if let Some(p) = vault_data.providers.iter().find(|p| p.name == provider_name) {
                        return serde_json::json!({
                            "status": "ok",
                            "name": p.name,
                            "type": match p.provider_type {
                                crate::vault::ProviderType::ApiKey => "api_key",
                                crate::vault::ProviderType::OAuth2 => "oauth2",
                                crate::vault::ProviderType::Basic => "basic",
                                crate::vault::ProviderType::UsernamePassword => "username_password",
                                crate::vault::ProviderType::Custom => "custom",
                            },
                            "description": p.metadata.description,
                            "base_url": p.metadata.base_url,
                            "tags": p.metadata.tags,
                            "created_at": p.metadata.created_at,
                            "updated_at": p.metadata.updated_at,
                            "scope": "shared",
                        });
                    }
                }
            }
        }
    }

    serde_json::json!({
        "status": "error",
        "error": format!("Provider '{}' not found", provider_name)
    })
}

async fn handle_update_provider(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = if args.get("scope").and_then(|v| v.as_str()) == Some("shared") {
        if !state.mode.is_server() {
            return serde_json::json!({ "success": false, "error": "scope=shared is only available in server mode" });
        }
        let caller = match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        };
        let db_path = crate::users::db_path(&state.data_dir);
        if let Ok(store) = crate::users::UserStore::open(&db_path) {
            if !store.is_admin(&caller).unwrap_or(false) {
                return serde_json::json!({ "success": false, "error": "Only admin can update shared providers" });
            }
        }
        AppState::SHARED_KEY.to_string()
    } else {
        match resolve_vault_key(&state, &args).await {
            Ok(k) => k,
            Err(e) => return serde_json::json!({ "success": false, "error": e }),
        }
    };

    let name = match args.get("name").and_then(|v| v.as_str()) {
        Some(n) => n.to_string(),
        None => return serde_json::json!({ "success": false, "error": "Provider name is required" }),
    };

    let mut vaults = state.vaults.write().await;
    match vaults.get_mut(&vault_key) {
        Some(manager) if manager.is_unsealed() => {
            match manager.load() {
                Ok(mut vault_data) => {
                    match vault_data.providers.iter_mut().find(|p| p.name == name) {
                        Some(p) => {
                            if let Some(desc) = args.get("description").and_then(|v| v.as_str()) {
                                p.metadata.description = Some(desc.to_string());
                            }
                            if let Some(url) = args.get("base_url").and_then(|v| v.as_str()) {
                                p.metadata.base_url = Some(url.to_string());
                            }
                            let has_credential = args.get("credential").and_then(|v| v.as_str()).is_some();
                            let has_username = args.get("username").and_then(|v| v.as_str()).is_some();
                            if has_credential {
                                let value = args.get("credential").and_then(|v| v.as_str()).unwrap().to_string();
                                p.credential = crate::vault::CredentialData::Simple { value };
                            } else if has_username {
                                let username = args.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let password = args.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                p.credential = crate::vault::CredentialData::UsernamePassword { username, password };
                            }
                            p.metadata.updated_at = Some(chrono::Utc::now().to_rfc3339());
                            match manager.save(&vault_data) {
                                Ok(()) => serde_json::json!({
                                    "success": true,
                                    "message": format!("Provider '{}' updated successfully", name)
                                }),
                                Err(e) => serde_json::json!({ "success": false, "error": e.to_string() })
                            }
                        }
                        None => serde_json::json!({
                            "success": false,
                            "error": format!("Provider '{}' not found", name)
                        })
                    }
                }
                Err(e) => serde_json::json!({ "success": false, "error": e.to_string() })
            }
        }
        _ => serde_json::json!({ "success": false, "error": "Vault is locked or not initialized" })
    }
}

async fn handle_execute(state: Arc<AppState>, args: Value) -> Value {
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "status": "error", "error": e }),
    };

    if let Err(e) = ensure_auto_unlock_if_locked(&state, &vault_key, &args).await {
        return e;
    }

    let provider_name = match args.get("provider").and_then(|v| v.as_str()) {
        Some(p) => p.to_string(),
        None => return serde_json::json!({ "status": "error", "error": "provider is required" }),
    };
    let url = match args.get("url").and_then(|v| v.as_str()) {
        Some(u) => u.to_string(),
        None => return serde_json::json!({ "status": "error", "error": "url is required" }),
    };
    let method = args.get("method").and_then(|v| v.as_str()).unwrap_or("POST").to_string();
    let body = args.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let cred_value = {
        let vaults = state.vaults.read().await;
        match vaults.get(&vault_key) {
            Some(manager) if manager.is_unsealed() => {
                match manager.load() {
                    Ok(vault_data) => {
                        match vault_data.providers.iter().find(|p| p.name == provider_name) {
                            Some(p) => p.credential.clone(),
                            None => return serde_json::json!({
                                "status": "error",
                                "error": format!("Provider '{}' not found", provider_name)
                            }),
                        }
                    }
                    Err(e) => return serde_json::json!({ "status": "error", "error": e.to_string() }),
                }
            }
            _ => return serde_json::json!({ "status": "error", "error": "Vault is locked" }),
        }
    };

    let auth_value = match &cred_value {
        crate::vault::CredentialData::Simple { value } => format!("Bearer {}", value),
        crate::vault::CredentialData::UsernamePassword { username, password } => {
            use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
            let encoded = BASE64.encode(format!("{}:{}", username, password));
            format!("Basic {}", encoded)
        }
        crate::vault::CredentialData::Custom { fields } => {
            if let Some(token) = fields.get("token").or_else(|| fields.get("api_key")) {
                format!("Bearer {}", token)
            } else {
                serde_json::to_string(fields).unwrap_or_default()
            }
        }
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .unwrap();

    let mut request = client
        .request(
            reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::POST),
            &url,
        )
        .header(reqwest::header::AUTHORIZATION, &auth_value);

    if let Some(headers_obj) = args.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in headers_obj {
            if let Some(val) = v.as_str() {
                if let (Ok(name), Ok(value)) = (
                    reqwest::header::HeaderName::from_bytes(k.as_bytes()),
                    reqwest::header::HeaderValue::from_str(val),
                ) {
                    request = request.header(name, value);
                }
            }
        }
    }

    if !body.is_empty() {
        request = request
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
    }

    match request.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let body_text = resp.text().await.unwrap_or_default();
            let body_json: Value = serde_json::from_str(&body_text)
                .unwrap_or_else(|_| serde_json::json!(body_text));
            serde_json::json!({
                "status": "ok",
                "http_status": status,
                "body": body_json
            })
        }
        Err(e) => serde_json::json!({
            "status": "error",
            "error": format!("Request failed: {}", e)
        }),
    }
}

// ─── Server 模式专属 Handler ─────────────────────────────────────────────────

/// 注册新用户（仅 server 模式）
async fn handle_register_user(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "register_user is only available in server mode" });
    }

    let username = match args.get("username").and_then(|v| v.as_str()) {
        Some(u) if !u.is_empty() => u.to_string(),
        _ => return serde_json::json!({ "success": false, "error": "username is required" }),
    };
    let password = match args.get("password").and_then(|v| v.as_str()) {
        Some(p) if p.len() >= 6 => p.to_string(),
        Some(_) => return serde_json::json!({ "success": false, "error": "Password must be at least 6 characters" }),
        None => return serde_json::json!({ "success": false, "error": "password is required" }),
    };

    // 用户名只允许字母数字下划线横线
    if !username.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return serde_json::json!({ "success": false, "error": "username may only contain letters, digits, underscores and hyphens" });
    }

    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e) }),
    };

    match store.user_exists(&username) {
        Ok(true) => return serde_json::json!({ "success": false, "error": format!("User '{}' already exists", username) }),
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e) }),
        _ => {}
    }

    let vault_path = state.data_dir.join(&username).join("vault.enc");
    let vault_path_str = vault_path.to_string_lossy().to_string();

    // 创建用户目录
    if let Err(e) = std::fs::create_dir_all(state.data_dir.join(&username)) {
        return serde_json::json!({ "success": false, "error": format!("Failed to create user directory: {}", e) });
    }

    match store.register_user(&username, &password, &vault_path_str) {
        Ok(()) => serde_json::json!({
            "success": true,
            "message": format!("User '{}' registered successfully", username),
            "username": username
        }),
        Err(e) => serde_json::json!({ "success": false, "error": format!("Registration failed: {}", e) }),
    }
}

/// 系统登录：验证账号密码，返回登录凭证（系统 token，用于后续 vault 操作）
async fn handle_system_login(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "system_login is only available in server mode" });
    }

    let username = match args.get("username").and_then(|v| v.as_str()) {
        Some(u) => u.to_string(),
        None => return serde_json::json!({ "success": false, "error": "username is required" }),
    };
    let password = match args.get("password").and_then(|v| v.as_str()) {
        Some(p) => p.to_string(),
        None => return serde_json::json!({ "success": false, "error": "password is required" }),
    };

    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e) }),
    };

    match store.verify_user(&username, &password) {
        Ok(Some(user)) => {
            let token_name = format!("session-{}", chrono::Utc::now().timestamp());
            match store.create_token(&username, &token_name) {
                Ok((token_id, raw_token)) => serde_json::json!({
                    "success": true,
                    "username": username,
                    "token": raw_token,
                    "token_id": token_id,
                    "is_admin": user.is_admin,
                    "message": "Login successful. Use the token as _token in subsequent requests."
                }),
                Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to create session token: {}", e) }),
            }
        }
        Ok(None) => serde_json::json!({ "success": false, "error": "Invalid username or password" }),
        Err(e) => serde_json::json!({ "success": false, "error": format!("Login failed: {}", e) }),
    }
}

/// 创建长期 API Token（供 Resolver 使用）
async fn handle_create_token(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "create_token is only available in server mode" });
    }

    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };

    let token_name = args.get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("My Token")
        .to_string();

    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e) }),
    };

    match store.create_token(&vault_key, &token_name) {
        Ok((token_id, raw_token)) => serde_json::json!({
            "success": true,
            "token_id": token_id,
            "token": raw_token,
            "name": token_name,
            "message": "Token created. Save it now — it will not be shown again."
        }),
        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to create token: {}", e) }),
    }
}

/// 列出当前用户的所有 API Token
async fn handle_list_tokens(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "list_tokens is only available in server mode" });
    }

    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e, "tokens": [] }),
    };

    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e), "tokens": [] }),
    };

    match store.list_tokens(&vault_key) {
        Ok(tokens) => {
            let token_list: Vec<Value> = tokens.iter().map(|t| serde_json::json!({
                "id": t.id,
                "name": t.name,
                "created_at": t.created_at,
                "last_used_at": t.last_used_at,
            })).collect();
            serde_json::json!({
                "success": true,
                "tokens": token_list
            })
        }
        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to list tokens: {}", e), "tokens": [] }),
    }
}

/// 撤销指定 API Token
async fn handle_revoke_token(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "revoke_token is only available in server mode" });
    }

    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };

    let token_id = match args.get("token_id").and_then(|v| v.as_str()) {
        Some(id) => id.to_string(),
        None => return serde_json::json!({ "success": false, "error": "token_id is required" }),
    };

    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(e) => return serde_json::json!({ "success": false, "error": format!("DB error: {}", e) }),
    };

    match store.revoke_token(&vault_key, &token_id) {
        Ok(true) => serde_json::json!({
            "success": true,
            "message": format!("Token '{}' revoked successfully", token_id)
        }),
        Ok(false) => serde_json::json!({
            "success": false,
            "error": "Token not found or does not belong to current user"
        }),
        Err(e) => serde_json::json!({ "success": false, "error": format!("Failed to revoke token: {}", e) }),
    }
}

/// 列出所有用户（仅管理员）
async fn handle_list_users(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "list_users is only available in server mode", "users": [] });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e, "users": [] }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "success": false, "error": "DB error", "users": [] }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "success": false, "error": "Only admin can list users", "users": [] });
    }
    match store.list_users() {
        Ok(users) => {
            let list: Vec<Value> = users
                .into_iter()
                .map(|(u, a)| serde_json::json!({ "username": u, "is_admin": a }))
                .collect();
            serde_json::json!({ "success": true, "users": list })
        }
        Err(e) => serde_json::json!({ "success": false, "error": format!("{}", e), "users": [] }),
    }
}

/// 设置用户是否为管理员（仅管理员可调）
async fn handle_set_admin(state: Arc<AppState>, args: Value) -> Value {
    if !state.mode.is_server() {
        return serde_json::json!({ "success": false, "error": "set_admin is only available in server mode" });
    }
    let vault_key = match resolve_vault_key(&state, &args).await {
        Ok(k) => k,
        Err(e) => return serde_json::json!({ "success": false, "error": e }),
    };
    let db_path = crate::users::db_path(&state.data_dir);
    let store = match crate::users::UserStore::open(&db_path) {
        Ok(s) => s,
        Err(_) => return serde_json::json!({ "success": false, "error": "DB error" }),
    };
    if !store.is_admin(&vault_key).unwrap_or(false) {
        return serde_json::json!({ "success": false, "error": "Only admin can set admin role" });
    }
    let username = match args.get("username").and_then(|v| v.as_str()) {
        Some(u) if !u.is_empty() => u.to_string(),
        _ => return serde_json::json!({ "success": false, "error": "username is required" }),
    };
    let is_admin = args.get("is_admin").and_then(|v| v.as_bool()).unwrap_or(false);
    match store.set_admin(&username, is_admin) {
        Ok(true) => serde_json::json!({
            "success": true,
            "message": format!("User '{}' admin set to {}", username, is_admin)
        }),
        Ok(false) => serde_json::json!({ "success": false, "error": "User not found" }),
        Err(e) => serde_json::json!({ "success": false, "error": format!("{}", e) }),
    }
}
