# OpenClaw SecretRef 协议

本文档定义 Blingsec Resolver 的 SecretRef exec provider 协议，用于与 OpenClaw 集成。

## 概述

Blingsec Resolver 是一个命令行工具，实现 OpenClaw SecretRef exec provider 协议，作为 OpenClaw 与 Blingsec Daemon 之间的桥梁。

- **协议版本**: 1
- **通信方式**: stdin/stdout
- **数据格式**: JSON

## 安装

```bash
# 编译
cd resolver && cargo build --release

# 安装到系统路径
cp target/release/blingsec-resolver /usr/local/bin/
chmod 755 /usr/local/bin/blingsec-resolver
```

## 协议格式

### 输入 (stdin)

OpenClaw 通过 stdin 发送 JSON 请求：

```json
{
  "protocolVersion": 1,
  "provider": "blingsec",
  "ids": ["openai", "gmail"]
}
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `protocolVersion` | number | 协议版本，固定为 1 |
| `provider` | string | Provider 名称，用于标识 |
| `ids` | string[] | 需要获取的凭证 ID 列表 |

### 输出 (stdout)

Resolver 通过 stdout 返回 JSON 响应：

#### 成功响应

```json
{
  "protocolVersion": 1,
  "values": {
    "openai": "sk-xxxxxxxxxxxxxxxx",
    "gmail": "ya29.xxxxxxxxxxxxxxxx"
  }
}
```

#### 部分失败响应

```json
{
  "protocolVersion": 1,
  "values": {
    "openai": "sk-xxxxxxxxxxxxxxxx"
  },
  "errors": {
    "gmail": {
      "message": "provider not found"
    }
  }
}
```

#### 完全失败响应

```json
{
  "protocolVersion": 1,
  "values": {},
  "errors": {
    "openai": {
      "message": "vault is locked"
    },
    "gmail": {
      "message": "vault is locked"
    }
  }
}
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `protocolVersion` | number | 协议版本，固定为 1 |
| `values` | object | 凭证键值对，key 为 ID，value 为凭证值 |
| `errors` | object | 错误信息，key 为 ID，value 为错误对象 |

## 命令行参数

```bash
blingsec-resolver [OPTIONS]

OPTIONS:
      --daemon-url <URL>    Daemon 地址 [default: http://127.0.0.1:50001]
      --timeout <SECONDS>   超时时间 [default: 30]
  -h, --help                显示帮助信息
  -V, --version             显示版本信息
```

## 环境变量

| 变量名 | 说明 | 默认值 |
|--------|------|--------|
| `BLINGSEC_DAEMON_URL` | Daemon 地址 | `http://127.0.0.1:50001` |
| `BLINGSEC_TIMEOUT` | 超时时间（秒） | `30` |

## OpenClaw 配置

在 OpenClaw 的 `~/.openclaw/openclaw.json` 中配置：

```json5
{
  secrets: {
    providers: {
      blingsec: {
        source: "exec",
        command: "/usr/local/bin/blingsec-resolver",
        passEnv: ["BLINGSEC_DAEMON_URL"],
        jsonOnly: true,
        timeout: 30000
      }
    },
    defaults: {
      exec: "blingsec"
    }
  },
  
  models: {
    providers: {
      openai: {
        baseUrl: "https://api.openai.com/v1",
        models: [{ id: "gpt-4", name: "gpt-4" }],
        apiKey: { source: "exec", provider: "blingsec", id: "openai" }
      }
    }
  }
}
```

## 错误处理

### 常见错误

| 错误信息 | 原因 | 解决方案 |
|----------|------|----------|
| `Daemon not connected` | Daemon 未运行 | 启动 Daemon |
| `vault is locked` | 保险库未解锁 | 执行 unlock |
| `provider not found` | Provider 不存在 | 添加 Provider |
| `session expired` | 会话过期 | 重新解锁 |
| `timeout` | 请求超时 | 检查网络或增加超时 |

### OpenClaw 行为

OpenClaw 根据 `active-surface filtering` 规则处理错误：

- **活跃表面**: 未解析的 SecretRef 会阻止启动
- **非活跃表面**: 仅记录警告，不阻止启动

## 调试

### 手动测试

```bash
# 测试 resolver
echo '{"protocolVersion":1,"provider":"blingsec","ids":["openai"]}' | blingsec-resolver

# 预期输出
{"protocolVersion":1,"values":{},"errors":{"openai":{"message":"Daemon not connected"}}}
```

### 详细日志

```bash
# 设置环境变量启用日志
export RUST_LOG=debug
echo '{"protocolVersion":1,"provider":"blingsec","ids":["test"]}' | blingsec-resolver
```

## 安全考虑

1. **凭证不落地**: Resolver 仅在内存中处理凭证，不写入文件
2. **超时控制**: 防止长时间阻塞 OpenClaw 启动
3. **错误隔离**: 单个凭证获取失败不影响其他凭证
4. **本地通信**: Resolver 仅与本地 Daemon 通信

## 工作流程

```
OpenClaw Gateway
      │
      │ 1. stdin: {"protocolVersion":1,"ids":["openai"]}
      ▼
blingsec-resolver
      │
      │ 2. HTTP: GET /api/providers/openai/credential
      ▼
Blingsec Daemon
      │
      │ 3. 从 vault.enc 解密凭证
      ▼
blingsec-resolver
      │
      │ 4. stdout: {"protocolVersion":1,"values":{"openai":"sk-xxx"}}
      ▼
OpenClaw Gateway
```
