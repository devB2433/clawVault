# Blingsec Vault

本地自托管的凭证管理网关，对标 Jentic，支持 OpenClaw SecretRef 集成。

## 项目结构

```
blingsec-vault/
├── frontend/     # Vue 3 管理端
├── api/          # Go API 服务
├── daemon/       # Rust Daemon
├── resolver/     # blingsec-resolver (OpenClaw SecretRef)
├── scripts/      # Shell 脚本
├── docs/         # 文档
└── docker/       # Docker 配置
```

## 核心特性

- 完全自托管，零信任第三方
- AES-256-GCM 加密存储
- 支持 OpenClaw SecretRef exec provider
- MCP 兼容接口
- HTTP 代理自动注入凭证
- 可选 TOTP 双因子认证

## 快速开始

### 构建

```bash
# 构建 Daemon
cd daemon && cargo build --release

# 构建 API
cd api && go build -o blingsec-api ./cmd/api

# 构建 Resolver
cd resolver && cargo build --release

# 构建前端
cd frontend && npm install && npm run build
```

### 运行

```bash
# 启动 Daemon
./daemon/target/release/blingsec-daemon

# 启动 API
./api/blingsec-api

# 访问管理端
open http://localhost:50000
```

## 文档

- [设计文档](../Blingsec-Vault-Design.md)
- [MCP 接口规范](docs/mcp-api.md)
- [SecretRef 协议](docs/secretref-protocol.md)
- [内部 API](docs/internal-api.md)

## 许可证

MIT
