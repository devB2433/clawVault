# Go-Rust 内部通信协议

本文档定义 Go API 服务与 Rust Daemon 之间的内部通信协议。

## 概述

- **通信方式**: HTTP over localhost
- **端点**: `http://127.0.0.1:50001/internal`
- **内容类型**: `application/json`
- **认证**: 可选的 shared secret

## 认证

内部通信可通过 shared secret 进行认证：

```http
X-Internal-Secret: <shared-secret>
```

Shared secret 在 `daemon.json` 中配置：

```json
{
  "internal": {
    "secret": "your-shared-secret"
  }
}
```

## API 端点

### 1. GET /internal/status

获取保险库状态。

**响应**:

```json
{
  "initialized": true,
  "unlocked": true,
  "providers_count": 5,
  "session_expires_at": "2024-01-01T12:00:00Z"
}
```

### 2. POST /internal/init

初始化保险库。

**请求**:

```json
{
  "passphrase": "master-password",
  "totp_seed": "JBSWY3DPEHPK3PXP"
}
```

**响应**:

```json
{
  "success": true,
  "totp_qr_code": "otpauth://totp/Blingsec:user?secret=JBSWY3DPEHPK3PXP&issuer=Blingsec"
}
```

### 3. POST /internal/unseal

解封保险库。

**请求**:

```json
{
  "passphrase": "master-password",
  "totp": "123456"
}
```

**响应**:

```json
{
  "success": true,
  "session_id": "sess-xxxxxxxx"
}
```

### 4. POST /internal/seal

锁定保险库。

**请求**: 无

**响应**:

```json
{
  "success": true
}
```

### 5. GET /internal/providers

列出所有 Provider。

**响应**:

```json
{
  "providers": [
    {
      "name": "openai",
      "type": "api_key",
      "metadata": {
        "description": "OpenAI API",
        "tags": ["ai", "llm"],
        "created_at": "2024-01-01T00:00:00Z",
        "updated_at": "2024-01-01T00:00:00Z"
      }
    }
  ]
}
```

### 6. GET /internal/providers/:name

获取单个 Provider 元数据（不含凭证）。

**响应**:

```json
{
  "name": "openai",
  "type": "api_key",
  "metadata": {
    "description": "OpenAI API",
    "tags": ["ai", "llm"]
  }
}
```

### 7. POST /internal/providers

创建 Provider。

**请求**:

```json
{
  "name": "openai",
  "type": "api_key",
  "credential": "sk-xxxxxxxxxxxxxxxx",
  "metadata": {
    "description": "OpenAI API",
    "tags": ["ai", "llm"]
  }
}
```

**响应**:

```json
{
  "success": true,
  "name": "openai"
}
```

### 8. PUT /internal/providers/:name

更新 Provider。

**请求**:

```json
{
  "credential": "sk-new-key",
  "metadata": {
    "description": "Updated description"
  }
}
```

**响应**:

```json
{
  "success": true
}
```

### 9. DELETE /internal/providers/:name

删除 Provider。

**响应**:

```json
{
  "success": true
}
```

### 10. GET /internal/providers/:name/credential

获取 Provider 凭证（明文）。

**响应**:

```json
{
  "credential": "sk-xxxxxxxxxxxxxxxx"
}
```

### 11. POST /internal/proxy

代理请求并注入凭证。

**请求**:

```json
{
  "provider": "openai",
  "method": "POST",
  "url": "https://api.openai.com/v1/chat/completions",
  "headers": {
    "Content-Type": "application/json"
  },
  "body": "{\"model\":\"gpt-4\",\"messages\":[{\"role\":\"user\",\"content\":\"Hello\"}]}"
}
```

**响应**:

```json
{
  "status": 200,
  "headers": {
    "Content-Type": "application/json"
  },
  "body": "{\"choices\":[{\"message\":{\"role\":\"assistant\",\"content\":\"Hello!\"}}]}"
}
```

## 错误响应

所有错误遵循统一格式：

```json
{
  "error": {
    "code": "VAULT_LOCKED",
    "message": "Vault is locked, please unseal first"
  }
}
```

### 错误码

| 错误码 | HTTP 状态码 | 说明 |
|--------|-------------|------|
| `VAULT_NOT_INITIALIZED` | 400 | 保险库未初始化 |
| `VAULT_LOCKED` | 403 | 保险库已锁定 |
| `INVALID_PASSPHRASE` | 401 | 主密码错误 |
| `INVALID_TOTP` | 401 | TOTP 验证失败 |
| `PROVIDER_NOT_FOUND` | 404 | Provider 不存在 |
| `PROVIDER_EXISTS` | 409 | Provider 已存在 |
| `SESSION_EXPIRED` | 401 | 会话已过期 |
| `INTERNAL_ERROR` | 500 | 内部错误 |

## Go 客户端示例

```go
package daemon

import (
    "bytes"
    "encoding/json"
    "fmt"
    "net/http"
)

type Client struct {
    baseURL string
    secret   string
}

func NewClient(baseURL, secret string) *Client {
    return &Client{
        baseURL: baseURL,
        secret:   secret,
    }
}

func (c *Client) Unseal(passphrase, totp string) error {
    req := map[string]string{
        "passphrase": passphrase,
        "totp":       totp,
    }
    
    var resp struct {
        Success bool `json:"success"`
    }
    
    return c.post("/internal/unseal", req, &resp)
}

func (c *Client) ListProviders() ([]Provider, error) {
    var resp struct {
        Providers []Provider `json:"providers"`
    }
    
    err := c.get("/internal/providers", &resp)
    return resp.Providers, err
}

func (c *Client) PutProvider(name, providerType, credential string, metadata map[string]interface{}) error {
    req := map[string]interface{}{
        "name":       name,
        "type":       providerType,
        "credential": credential,
        "metadata":   metadata,
    }
    
    var resp struct {
        Success bool `json:"success"`
    }
    
    return c.post("/internal/providers", req, &resp)
}

func (c *Client) DeleteProvider(name string) error {
    return c.delete("/internal/providers/" + name)
}

func (c *Client) get(path string, out interface{}) error {
    req, _ := http.NewRequest("GET", c.baseURL+path, nil)
    req.Header.Set("X-Internal-Secret", c.secret)
    
    resp, err := http.DefaultClient.Do(req)
    if err != nil {
        return err
    }
    defer resp.Body.Close()
    
    return json.NewDecoder(resp.Body).Decode(out)
}

func (c *Client) post(path string, body interface{}, out interface{}) error {
    data, _ := json.Marshal(body)
    
    req, _ := http.NewRequest("POST", c.baseURL+path, bytes.NewReader(data))
    req.Header.Set("Content-Type", "application/json")
    req.Header.Set("X-Internal-Secret", c.secret)
    
    resp, err := http.DefaultClient.Do(req)
    if err != nil {
        return err
    }
    defer resp.Body.Close()
    
    return json.NewDecoder(resp.Body).Decode(out)
}

func (c *Client) delete(path string) error {
    req, _ := http.NewRequest("DELETE", c.baseURL+path, nil)
    req.Header.Set("X-Internal-Secret", c.secret)
    
    resp, err := http.DefaultClient.Do(req)
    if err != nil {
        return err
    }
    defer resp.Body.Close()
    
    return nil
}
```

## 会话管理

### 会话 ID 传递

Go API 可以通过以下方式传递会话 ID：

1. **HTTP Header**: `X-Session-Id: <session_id>`
2. **自动管理**: Go API 自行管理会话，不暴露给外部

### 会话生命周期

```
Unseal → 创建会话 → 使用凭证 → 超时/Seal → 销毁会话
```

## 审计事件

所有内部 API 调用都会记录审计事件：

| 事件 | 记录内容 |
|------|----------|
| `unseal` | user_id, client_ip, timestamp |
| `seal` | user_id, timestamp |
| `get_credential` | user_id, provider, timestamp |
| `put_provider` | user_id, provider, timestamp |
| `delete_provider` | user_id, provider, timestamp |
| `proxy_request` | user_id, provider, upstream_url, timestamp |
