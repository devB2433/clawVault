# MCP 接口规范

本文档定义 Blingsec Daemon 的 MCP (Model Context Protocol) 接口规范。

## 概述

- **协议版本**: 2024-11-05
- **传输层**: HTTP
- **端点**: `POST /mcp`
- **内容类型**: `application/json`

## 请求格式

所有请求遵循 JSON-RPC 2.0 格式：

```json
{
  "jsonrpc": "2.0",
  "id": "<request_id>",
  "method": "<method_name>",
  "params": { ... }
}
```

## 响应格式

### 成功响应

```json
{
  "jsonrpc": "2.0",
  "id": "<request_id>",
  "result": { ... }
}
```

### 错误响应

```json
{
  "jsonrpc": "2.0",
  "id": "<request_id>",
  "error": {
    "code": <error_code>,
    "message": "<error_message>"
  }
}
```

## 方法列表

### 1. initialize

初始化 MCP 会话。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "1",
  "method": "initialize",
  "params": {
    "protocolVersion": "2024-11-05",
    "capabilities": {
      "tools": {}
    },
    "clientInfo": {
      "name": "openclaw",
      "version": "1.0.0"
    }
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "1",
  "result": {
    "protocolVersion": "2024-11-05",
    "capabilities": {
      "tools": {}
    },
    "serverInfo": {
      "name": "blingsec-daemon",
      "version": "0.1.0"
    }
  }
}
```

### 2. tools/call

调用工具。

#### 2.1 search_providers

搜索可用的 Provider。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "2",
  "method": "tools/call",
  "params": {
    "name": "search_providers",
    "arguments": {
      "query": "openai",
      "max_results": 5
    }
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "2",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"providers\":[{\"name\":\"openai\",\"type\":\"api_key\",\"description\":\"OpenAI API\"}]}"
      }
    ]
  }
}
```

#### 2.2 list_providers

列出所有 Provider。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "3",
  "method": "tools/call",
  "params": {
    "name": "list_providers",
    "arguments": {}
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "3",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"providers\":[\"openai\",\"anthropic\",\"gmail\"]}"
      }
    ]
  }
}
```

#### 2.3 get_provider_info

获取 Provider 详情。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "4",
  "method": "tools/call",
  "params": {
    "name": "get_provider_info",
    "arguments": {
      "provider": "openai"
    }
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "4",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"name\":\"openai\",\"type\":\"api_key\",\"description\":\"OpenAI API\",\"metadata\":{\"tags\":[\"ai\",\"llm\"]}}"
      }
    ]
  }
}
```

#### 2.4 execute

执行操作（注入凭证并调用上游 API）。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "5",
  "method": "tools/call",
  "params": {
    "name": "execute",
    "arguments": {
      "provider": "openai",
      "operation": "chat",
      "inputs": {
        "model": "gpt-4",
        "messages": [{"role": "user", "content": "Hello"}]
      }
    }
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "5",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"choices\":[{\"message\":{\"role\":\"assistant\",\"content\":\"Hello! How can I help you?\"}}]}"
      }
    ]
  }
}
```

#### 2.5 unseal

解封保险库。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "6",
  "method": "tools/call",
  "params": {
    "name": "unseal",
    "arguments": {
      "passphrase": "master-password",
      "totp": "123456"
    }
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "6",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"success\":true,\"session_id\":\"sess-xxx\"}"
      }
    ]
  }
}
```

#### 2.6 seal

锁定保险库。

**请求**:

```json
{
  "jsonrpc": "2.0",
  "id": "7",
  "method": "tools/call",
  "params": {
    "name": "seal",
    "arguments": {}
  }
}
```

**响应**:

```json
{
  "jsonrpc": "2.0",
  "id": "7",
  "result": {
    "content": [
      {
        "type": "text",
        "text": "{\"success\":true}"
      }
    ]
  }
}
```

## 错误码

| 错误码 | 说明 |
|--------|------|
| -32700 | JSON 解析错误 |
| -32600 | 无效请求 |
| -32601 | 方法不存在 |
| -32602 | 无效参数 |
| -32603 | 内部错误 |
| -32001 | 保险库未初始化 |
| -32002 | 保险库已锁定 |
| -32003 | Provider 不存在 |
| -32004 | 认证失败 |
| -32005 | TOTP 验证失败 |

## 会话管理

### 会话 ID

解封成功后，响应中包含 `session_id`。后续请求需通过以下方式之一传递：

1. **HTTP Header**: `X-Session-Id: <session_id>`
2. **Cookie**: `session_id=<session_id>`

### 会话超时

- 默认超时: 30 分钟
- 最大空闲时间: 10 分钟
- 超时后自动锁库

## 示例：完整工作流

```bash
# 1. 初始化会话
curl -X POST http://127.0.0.1:50001/mcp \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":"1","method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"clientInfo":{"name":"cli","version":"1.0.0"}}}'

# 2. 解封保险库
curl -X POST http://127.0.0.1:50001/mcp \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":"2","method":"tools/call","params":{"name":"unseal","arguments":{"passphrase":"my-master-password"}}}'

# 3. 列出 Provider
curl -X POST http://127.0.0.1:50001/mcp \
  -H "Content-Type: application/json" \
  -H "X-Session-Id: sess-xxx" \
  -d '{"jsonrpc":"2.0","id":"3","method":"tools/call","params":{"name":"list_providers","arguments":{}}}'

# 4. 执行操作
curl -X POST http://127.0.0.1:50001/mcp \
  -H "Content-Type: application/json" \
  -H "X-Session-Id: sess-xxx" \
  -d '{"jsonrpc":"2.0","id":"4","method":"tools/call","params":{"name":"execute","arguments":{"provider":"openai","operation":"chat","inputs":{"prompt":"Hello"}}}}'

# 5. 锁定保险库
curl -X POST http://127.0.0.1:50001/mcp \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":"5","method":"tools/call","params":{"name":"seal","arguments":{}}}'
```

## 自动解锁（思路 B）

Vault 已锁时，可在请求中带 **`_unlock_token`**（MCP 参数）或 **`X-Blingsec-Unlock-Token`**（HTTP 头），Daemon 校验通过后自动解锁，无需用户在前端输入主密码。Token 需先在 Vault 已解锁时通过 `bind_auto_unlock_token` 绑定。

### 工具

- **bind_auto_unlock_token**：绑定自动解锁 Token（Vault 须已解锁）。参数：`token`（至少 8 位）；server 模式需传 `_token`。
- **rotate_auto_unlock_token**：轮换 Token（Vault 须已解锁）。参数：`new_token`；旧 Token 立即失效。
- **revoke_auto_unlock**：撤销自动解锁，删除存储后仅能用主密码解锁。
- **auto_unlock_status**：返回 `configured: true/false` 表示是否已配置自动解锁。

### 使用方式

- **MCP**：在 `get_credential`、`execute` 等工具的 `arguments` 中增加 `_unlock_token: "<自动解锁 Token>"`，当 Vault 已锁时 Daemon 会先尝试用该 Token 解锁再执行。
- **HTTP 代理**：请求头增加 `X-Blingsec-Unlock-Token: <自动解锁 Token>`。
- **Resolver**：命令行 `--unlock-token <Token>` 或环境变量 `BLINGSEC_UNLOCK_TOKEN`，Resolver 会在调用 Daemon 时传入 `_unlock_token`。
