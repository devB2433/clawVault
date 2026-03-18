//! HTTP 代理处理
//!
//! 两种用法：
//! 1. POST /proxy + 头 X-Blingsec-Provider、X-Blingsec-Target：按头指定目标 URL，自动注入凭证。
//! 2. ANY /proxy/:provider/... ：路径式代理，根据 Provider 的 base_url 自动拼目标 URL，密钥不出 Daemon，适合 OpenClaw 等不拿密钥、只改 baseUrl 的场景。

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use std::sync::Arc;

use crate::auto_unlock;
use crate::AppState;

/// POST /proxy (any method)
///
/// Headers:
///   X-Blingsec-Provider: <provider-name>   必须，指定使用哪个 Provider 的凭证
///   X-Blingsec-Target:   <url>              必须，转发目标 URL
///   X-Blingsec-Inject:   <header-name>      可选，注入到哪个请求头（默认 Authorization）
///
/// Body: 原样转发到目标 URL
pub async fn handle_proxy(
    State(state): State<Arc<AppState>>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let headers = &parts.headers;

    // 读取必须的头
    let provider_name = match headers.get("x-blingsec-provider").and_then(|v| v.to_str().ok()) {
        Some(p) => p.to_string(),
        None => {
            return (StatusCode::BAD_REQUEST, "Missing X-Blingsec-Provider header").into_response();
        }
    };

    let target_url = match headers.get("x-blingsec-target").and_then(|v| v.to_str().ok()) {
        Some(u) => u.to_string(),
        None => {
            return (StatusCode::BAD_REQUEST, "Missing X-Blingsec-Target header").into_response();
        }
    };

    // 注入到哪个请求头（默认 Authorization）
    let inject_header = headers
        .get("x-blingsec-inject")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("Authorization")
        .to_string();

    let method = parts.method.clone();

    // 解析 vault_key：server 模式从 X-Blingsec-Token 解析用户，local 模式用 _local
    let vault_key = match state.mode {
        crate::state::VaultMode::Local => crate::AppState::LOCAL_KEY.to_string(),
        crate::state::VaultMode::Server => {
            let token = headers
                .get("x-blingsec-token")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            match token {
                Some(t) => {
                    let db_path = crate::users::db_path(&state.data_dir);
                    match crate::users::UserStore::open(&db_path) {
                        Ok(store) => match store.find_user_by_token(&t) {
                            Ok(Some(u)) => u,
                            _ => {
                                return (StatusCode::UNAUTHORIZED, "Invalid or expired X-Blingsec-Token").into_response();
                            }
                        },
                        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "User store unavailable").into_response(),
                    }
                }
                None => {
                    return (StatusCode::UNAUTHORIZED, "Missing X-Blingsec-Token header (required in server mode)").into_response();
                }
            }
        }
    };

    // 若 Vault 已锁且请求带 X-Blingsec-Unlock-Token，尝试自动解锁
    {
        let is_locked = {
            let vaults = state.vaults.read().await;
            vaults.get(&vault_key).map(|m| !m.is_unsealed()).unwrap_or(true)
        };
        if is_locked {
            if let Some(token) = headers.get("x-blingsec-unlock-token").and_then(|v| v.to_str().ok()) {
                let _ = auto_unlock::try_unlock_with_token(&state, &vault_key, token).await;
            }
        }
    }

    let cred_value = {
        let vaults = state.vaults.read().await;
        match vaults.get(&vault_key) {
            Some(manager) if manager.is_unsealed() => match manager.load() {
                Ok(vault_data) => {
                    match vault_data.providers.iter().find(|p| p.name == provider_name) {
                        Some(p) => p.credential.clone(),
                        None => {
                            return (
                                StatusCode::NOT_FOUND,
                                format!("Provider '{}' not found", provider_name),
                            ).into_response();
                        }
                    }
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        format!("Failed to load vault: {}", e),
                    ).into_response();
                }
            },
            _ => {
                return (StatusCode::UNAUTHORIZED, "Vault is locked or not initialized").into_response();
            }
        }
    };

    // 根据凭证类型构建注入头的值
    let auth_value = match &cred_value {
        crate::vault::CredentialData::Simple { value } => {
            format!("Bearer {}", value)
        }
        crate::vault::CredentialData::UsernamePassword { username, password } => {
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

    // 读取请求体
    let body_bytes = match axum::body::to_bytes(body, usize::MAX).await {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("Failed to read request body: {}", e)).into_response();
        }
    };

    // 构建 reqwest HeaderMap（reqwest 0.12 与 axum 共用 http 1.x）
    let mut fwd_headers = reqwest::header::HeaderMap::new();

    // 复制原始请求头（排除 Blingsec 专用头和 host）
    for (name, value) in headers.iter() {
        let lower = name.as_str().to_lowercase();
        if lower.starts_with("x-blingsec-") || lower == "host" {
            continue;
        }
        // axum 和 reqwest 0.12 共用 http 1.x，HeaderName/HeaderValue 可直接使用
        fwd_headers.insert(name.clone(), value.clone());
    }

    // 注入凭证头
    if let (Ok(hname), Ok(hval)) = (
        reqwest::header::HeaderName::from_bytes(inject_header.as_bytes()),
        reqwest::header::HeaderValue::from_str(&auth_value),
    ) {
        fwd_headers.insert(hname, hval);
    }

    // 发送请求
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .unwrap();

    let upstream_result = client
        .request(
            reqwest::Method::from_bytes(method.as_str().as_bytes()).unwrap(),
            &target_url,
        )
        .headers(fwd_headers)
        .body(body_bytes.to_vec())
        .send()
        .await;

    match upstream_result {
        Ok(upstream_resp) => {
            let status = upstream_resp.status();
            let resp_headers = upstream_resp.headers().clone();
            let resp_body = upstream_resp.bytes().await.unwrap_or_default();

            let mut builder = axum::response::Response::builder().status(status.as_u16());

            for (name, value) in resp_headers.iter() {
                // 跳过传输编码头，让 axum 自行处理
                if name == reqwest::header::TRANSFER_ENCODING {
                    continue;
                }
                builder = builder.header(name.as_str(), value.as_bytes());
            }

            builder
                .body(axum::body::Body::from(resp_body))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            format!("Failed to forward request: {}", e),
        ).into_response(),
    }
}

/// ANY /proxy/:provider/... 路径式代理：密钥不出 Daemon，由代理自动注入。
/// 请求路径 /proxy/openai/v1/chat/completions → 转发到 Provider "openai" 的 base_url + /v1/chat/completions，并注入该 Provider 的凭证。
/// 本地模式：无需头。Server 模式：需 X-Blingsec-Token。
pub async fn handle_proxy_path(
    State(state): State<Arc<AppState>>,
    Path(path): Path<String>,
    req: Request,
) -> Response {
    let (provider_name, tail) = match path.split_once('/') {
        Some((p, t)) if !p.is_empty() => (p.to_string(), t.to_string()),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "Path must be /proxy/<provider_name>/<path>, e.g. /proxy/openai/v1/chat/completions",
            )
                .into_response();
        }
    };

    let (parts, body) = req.into_parts();
    let headers = &parts.headers;

    let vault_key = match state.mode {
        crate::state::VaultMode::Local => crate::AppState::LOCAL_KEY.to_string(),
        crate::state::VaultMode::Server => {
            let token = headers
                .get("x-blingsec-token")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            match token {
                Some(t) => {
                    let db_path = crate::users::db_path(&state.data_dir);
                    match crate::users::UserStore::open(&db_path) {
                        Ok(store) => match store.find_user_by_token(&t) {
                            Ok(Some(u)) => u,
                            _ => {
                                return (StatusCode::UNAUTHORIZED, "Invalid or expired X-Blingsec-Token").into_response();
                            }
                        },
                        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "User store unavailable").into_response(),
                    }
                }
                None => {
                    return (StatusCode::UNAUTHORIZED, "Missing X-Blingsec-Token header (required in server mode)").into_response();
                }
            }
        }
    };

    // 若 Vault 已锁且请求带 X-Blingsec-Unlock-Token，尝试自动解锁
    {
        let is_locked = {
            let vaults = state.vaults.read().await;
            vaults.get(&vault_key).map(|m| !m.is_unsealed()).unwrap_or(true)
        };
        if is_locked {
            if let Some(token) = headers.get("x-blingsec-unlock-token").and_then(|v| v.to_str().ok()) {
                let _ = auto_unlock::try_unlock_with_token(&state, &vault_key, token).await;
            }
        }
    }

    let (target_url, auth_value) = {
        let vaults = state.vaults.read().await;
        match vaults.get(&vault_key) {
            Some(manager) if manager.is_unsealed() => match manager.load() {
                Ok(vault_data) => {
                    match vault_data.providers.iter().find(|p| p.name == provider_name) {
                        Some(p) => {
                            let base = p.metadata.base_url.as_deref().unwrap_or("").trim_end_matches('/');
                            if base.is_empty() {
                                return (
                                    StatusCode::BAD_REQUEST,
                                    format!("Provider '{}' has no base_url; set it in Blingsec to use path-based proxy", provider_name),
                                )
                                    .into_response();
                            }
                            let target = format!("{}/{}", base, tail);
                            let auth = match &p.credential {
                                crate::vault::CredentialData::Simple { value } => format!("Bearer {}", value),
                                crate::vault::CredentialData::UsernamePassword { username, password } => {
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
                            (target, auth)
                        }
                        None => {
                            return (
                                StatusCode::NOT_FOUND,
                                format!("Provider '{}' not found", provider_name),
                            )
                                .into_response();
                        }
                    }
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        format!("Failed to load vault: {}", e),
                    )
                        .into_response();
                }
            },
            _ => {
                return (StatusCode::UNAUTHORIZED, "Vault is locked or not initialized").into_response();
            }
        }
    };

    let method = parts.method.clone();
    let body_bytes = match axum::body::to_bytes(body, usize::MAX).await {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, format!("Failed to read body: {}", e)).into_response();
        }
    };

    let mut fwd_headers = reqwest::header::HeaderMap::new();
    for (name, value) in headers.iter() {
        let lower = name.as_str().to_lowercase();
        if lower.starts_with("x-blingsec-") || lower == "host" {
            continue;
        }
        fwd_headers.insert(name.clone(), value.clone());
    }
    let hname = reqwest::header::HeaderName::from_static("authorization");
    if let Ok(hval) = reqwest::header::HeaderValue::from_str(&auth_value) {
        fwd_headers.insert(hname, hval);
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .unwrap();

    let req_method = reqwest::Method::from_bytes(method.as_str().as_bytes()).unwrap_or(reqwest::Method::GET);
    let upstream_result = client
        .request(
            req_method,
            &target_url,
        )
        .headers(fwd_headers)
        .body(body_bytes.to_vec())
        .send()
        .await;

    match upstream_result {
        Ok(upstream_resp) => {
            let status = upstream_resp.status();
            let resp_headers = upstream_resp.headers().clone();
            let resp_body = upstream_resp.bytes().await.unwrap_or_default();
            let mut builder = axum::response::Response::builder().status(status.as_u16());
            for (name, value) in resp_headers.iter() {
                if name == reqwest::header::TRANSFER_ENCODING {
                    continue;
                }
                builder = builder.header(name.as_str(), value.as_bytes());
            }
            builder
                .body(axum::body::Body::from(resp_body))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            format!("Forward failed: {}", e),
        )
            .into_response(),
    }
}
