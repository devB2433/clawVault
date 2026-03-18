# Blingsec Vault — 完整需求文档

**版本：** 1.0  
**最后更新：** 2026-03

---

## 一、项目定位

Blingsec Vault 是一个**本地优先的凭证管理网关**，定位为"本地版 Jentic"。

**核心理念：**
- API Key、账号密码等敏感凭证**加密存储在本地**（或自托管服务器），绝不上传第三方
- 对接 AI Agent 工具（OpenClaw），让 Agent 能安全获取凭证，调用各类服务 API，无需将密钥硬编码到配置文件或环境变量
- 零信任第三方：即使 Agent 框架/工具链被攻击，凭证依然安全

**两大使用场景：**

| 场景 | 模式 | 说明 |
|------|------|------|
| 个人开发者 | Local 模式 | 本机运行，单用户，vault 存 `~/.blingsec/vault.enc` |
| 团队/企业 | Server 模式 | 部署到 Linux 服务器，多租户，每用户独立 vault |

---

## 二、系统架构

### 2.1 组件概览

```
┌─────────────────────────────────────────────────────────────┐
│                     用户层（浏览器）                          │
│              Vue 3 前端   :50000                             │
└────────────────────┬────────────────────────────────────────┘
                     │ HTTP /api/*
┌────────────────────▼────────────────────────────────────────┐
│                  Go API 层   :50002                          │
│  Gin 框架 · JWT 认证 · 路由 · 审计日志                       │
└────────────────────┬────────────────────────────────────────┘
                     │ MCP JSON-RPC over HTTP :50001
┌────────────────────▼────────────────────────────────────────┐
│               Rust Daemon   :50001                           │
│  AES-256-GCM 加密 · Argon2id KDF · 保险库管理               │
│  MCP 接口层 · HTTP 代理层 · 用户账户系统（server 模式）       │
└─────────────────────────────────────────────────────────────┘

另有独立 CLI 工具：
┌─────────────────────────────────────────────────────────────┐
│            blingsec-resolver（Rust CLI）                     │
│  OpenClaw SecretRef exec provider                           │
│  直连 daemon（本地）或通过 API Token 连远程 daemon            │
└─────────────────────────────────────────────────────────────┘
```

### 2.2 端口分配

| 服务 | 端口 | 说明 |
|------|------|------|
| Frontend (Vite/nginx) | 50000 | 用户访问入口 |
| Go API | 50002 | REST API，由 nginx 反代（生产） |
| Rust Daemon (MCP) | 50001 | 内网专用，不对外暴露 |

### 2.3 通信协议

- **前端 ↔ API**：REST over HTTP，JWT Bearer Token 认证
- **API ↔ Daemon**：MCP JSON-RPC 2.0 over HTTP（`/mcp` 端点）
- **Resolver ↔ Daemon**：MCP JSON-RPC 2.0 over HTTP（`/mcp` 端点）
- **OpenClaw ↔ Resolver**：stdin/stdout JSON（OpenClaw SecretRef exec 协议）

---

## 三、双模式设计

### 3.1 环境变量切换

```
VAULT_MODE=local   # 默认，本地单用户模式
VAULT_MODE=server  # 服务端多租户模式
```

### 3.2 Local 模式

- vault 文件：`~/.blingsec/vault.enc`（或 `VAULT_DATA_DIR`）
- 登录流程：直接输入 Vault 主密码解锁，无账号系统
- 用户管理：无，单一用户
- Daemon 内部 vault key：固定为 `"_local"`

### 3.3 Server 模式

- vault 文件：`{VAULT_DATA_DIR}/{username}/vault.enc`
- 登录流程（两步）：
  1. 输入系统账号密码 → 获取 JWT（含 daemon_token）
  2. 输入 Vault 主密码 → 解锁该用户的 vault
- 用户管理：用户注册、账号密码认证（Argon2id 哈希）
- 用户数据库：`redb`（纯 Rust KV，无 C 依赖），存储在 `{VAULT_DATA_DIR}/users.db`
- Daemon 内部 vault key：username

**daemon_token 机制：**
- 用户系统登录后，Go API 调用 daemon 的 `system_login` → 获得一个短期 session token（daemon_token）
- daemon_token 存入 JWT 的 `daemon_token` 字段
- 所有后续 MCP 操作在 `arguments._token` 中传入此 token，daemon 用它验证用户身份并选择对应的 vault

---

## 四、Rust Daemon 详细设计

### 4.1 加密体系

| 组件 | 算法 | 参数 |
|------|------|------|
| 对称加密 | AES-256-GCM | 256-bit key，96-bit nonce |
| 密钥派生 | Argon2id | memory=65536, time=3, parallelism=4（可配置） |
| 密码哈希（用户系统） | Argon2id | 独立参数 |
| Token 哈希（API Token） | SHA-256 | 原始 token 仅显示一次 |

**vault.enc 文件格式：**
```
[8 bytes]   magic: "BLNGSEC1"
[4 bytes]   version: u32 LE
[4 bytes]   kdf_params_len: u32 LE
[N bytes]   kdf_params: JSON
[32 bytes]  salt
[12 bytes]  nonce
[M bytes]   ciphertext (AES-GCM)
[16 bytes]  GCM auth tag
```

### 4.2 MCP 工具接口（完整列表）

Daemon 在 `/mcp` 端点提供 JSON-RPC 2.0 接口，method 固定为 `tools/call`，`params.name` 指定工具：

**Vault 操作（local 和 server 模式通用）：**

| 工具名 | 参数 | 说明 |
|--------|------|------|
| `vault_init` | `passphrase` | 初始化 vault，生成加密文件 |
| `vault_unlock` | `passphrase` | 解锁 vault（加载密钥到内存） |
| `vault_lock` | — | 锁定 vault（清除内存密钥） |
| `vault_status` | — | 返回 `{initialized, unlocked, vault_path}` |
| `get_credential` | `provider` | 获取凭证 |
| `list_providers` | — | 列出所有 provider |
| `create_provider` | `name, type, ...` | 创建 provider |
| `update_provider` | `name, ...` | 更新 provider |
| `delete_provider` | `name` | 删除 provider |

**Server 模式专属工具：**

| 工具名 | 参数 | 说明 |
|--------|------|------|
| `register_user` | `username, password` | 注册新用户，创建 vault 目录 |
| `system_login` | `username, password` | 验证账号，返回 session token |
| `create_token` | `_token, name` | 生成长期 API Token |
| `list_tokens` | `_token` | 列出该用户的 API Token |
| `revoke_token` | `_token, token_id` | 撤销 API Token |

**Server 模式权限验证：**
所有 server 模式下的 vault 操作需要在 `arguments._token` 中携带有效的 daemon_token 或 API Token，daemon 通过 token 查找用户并选择对应 vault。

### 4.3 HTTP 代理（/proxy 端点）

daemon 还在 `/proxy` 端点提供透明 HTTP 代理：
- 请求头 `X-Blingsec-Provider: {name}` 指定 provider
- 请求头 `X-Blingsec-Target: {url}` 指定目标 API
- daemon 自动解密对应凭证，注入 Authorization 头后转发

适用于不支持 SecretRef 的 HTTP 客户端（直接换 baseURL 即可）。

### 4.4 用户账户系统（redb）

三张表：

| 表名 | Key | Value |
|------|-----|-------|
| `users` | username | JSON `{password_hash, created_at, vault_path}` |
| `api_tokens` | token_id | JSON `{user, name, token_hash, created_at, last_used_at}` |
| `token_hash_index` | SHA256(raw_token) | token_id |

---

## 五、Go API 层详细设计

### 5.1 路由表

**公开路由（无需认证）：**

| Method | Path | 说明 |
|--------|------|------|
| GET | `/health` | 健康检查 |
| GET | `/ready` | 就绪检查（验证 daemon 连接） |
| POST | `/api/auth/login` | 登录（local 模式：passphrase；server 模式：username+password） |
| POST | `/api/auth/logout` | 登出 |
| POST | `/api/auth/register` | 注册（**仅 server 模式**） |
| GET | `/api/vault/status` | vault 状态（server 模式会读取用户 token 查询对应 vault） |
| POST | `/api/vault/init` | 初始化 vault（server 模式需 Authorization header） |
| POST | `/api/vault/unlock` | 解锁 vault（server 模式需 Authorization header） |

**需要认证（JWT Bearer）：**

| Method | Path | 说明 |
|--------|------|------|
| GET | `/api/auth/verify` | 验证 token 有效性 |
| POST | `/api/vault/lock` | 锁定 vault |
| GET | `/api/providers` | 列出 provider |
| POST | `/api/providers` | 创建 provider |
| GET | `/api/providers/:name` | 获取 provider 详情 |
| PUT | `/api/providers/:name` | 更新 provider |
| DELETE | `/api/providers/:name` | 删除 provider |
| GET | `/api/audit` | 审计日志 |
| POST | `/api/auth/tokens` | 生成 API Token（**仅 server 模式**） |
| GET | `/api/auth/tokens` | 列出 API Token（**仅 server 模式**） |
| DELETE | `/api/auth/tokens/:id` | 撤销 API Token（**仅 server 模式**） |
| GET | `/api/users/me` | 当前用户信息（**仅 server 模式**） |

### 5.2 JWT Claims 结构

```json
{
  "session_id": "uuid",
  "username": "admin",          // server 模式有值，local 模式为空
  "daemon_token": "xxx",        // server 模式有值，local 模式为空
  "iss": "blingsec-vault",
  "exp": 1234567890,
  "iat": 1234567890
}
```

JWT 密钥：环境变量 `BLINGSEC_JWT_SECRET`（未设置则随机生成，重启后 session 失效）。

### 5.3 审计日志

操作日志存储于 `~/.blingsec/audit.db`（SQLite），记录：
- 操作时间、操作类型、Provider 名称、请求 IP
- 支持 `GET /api/audit` 分页查询

---

## 六、Provider 系统

### 6.1 凭证类型

| 类型 | type 值 | 字段 |
|------|---------|------|
| API Key | `api_key` | `value` (string) |
| 用户名密码 | `username_password` | `username`, `password` |
| Basic Auth | `basic` | `username`, `password` |
| OAuth2 | `oauth2` | `client_id`, `client_secret`, `token_url`, ... |
| 自定义 | `custom` | 任意 key-value map |

### 6.2 base_url 字段

除 `custom` 类型外，所有 provider **必须**填写 `base_url`（目标服务的域名/根 URL），供 HTTP 代理注入使用和 OpenClaw 配置生成。

### 6.3 数据存储

凭证加密存储在 vault.enc 文件中（AES-256-GCM），使用 Vault 主密码派生密钥。Vault 未解锁时，所有读写操作返回错误。

---

## 七、Resolver（blingsec-resolver）

### 7.1 定位

`blingsec-resolver` 是一个 Rust 编写的命令行工具，作为 OpenClaw 的 SecretRef exec provider，通过 stdin/stdout JSON 与 OpenClaw 通信，内部转发 MCP 请求到 daemon。

### 7.2 命令行参数

| 参数 | 环境变量 | 默认值 | 说明 |
|------|---------|--------|------|
| `--daemon-url` | `BLINGSEC_DAEMON_URL` | `http://127.0.0.1:50001` | daemon 地址 |
| `--token` | `BLINGSEC_TOKEN` | — | API Token（server 模式） |
| `--timeout` | `BLINGSEC_TIMEOUT` | `30` | 请求超时（秒） |

### 7.3 凭证 ID 语法

| ID 格式 | 含义 | 适用类型 |
|---------|------|---------|
| `provider_name` | 整个凭证 | Simple → 返回 value；UsernamePassword → 返回 JSON 对象 |
| `provider_name#username` | 只取用户名 | UsernamePassword |
| `provider_name#password` | 只取密码 | UsernamePassword |
| `provider_name#field` | 取指定字段 | Custom |

### 7.4 OpenClaw 配置示例

**Local 模式（本机 daemon）：**
```json
{
  "secrets": {
    "providers": {
      "blingsec": {
        "source": "exec",
        "command": "/path/to/blingsec-resolver",
        "jsonOnly": true,
        "timeout": 30000
      }
    }
  },
  "models": {
    "providers": {
      "openai": {
        "apiKey": { "source": "exec", "provider": "blingsec", "id": "openai" }
      },
      "github": {
        "username": { "source": "exec", "provider": "blingsec", "id": "github#username" },
        "password": { "source": "exec", "provider": "blingsec", "id": "github#password" }
      }
    }
  }
}
```

**Server 模式（远程 daemon）：**
```json
{
  "secrets": {
    "providers": {
      "blingsec": {
        "source": "exec",
        "command": "blingsec-resolver --daemon-url https://vault.company.com:50001 --token YOUR_TOKEN",
        "jsonOnly": true,
        "timeout": 30000
      }
    }
  }
}
```

---

## 八、前端功能

### 8.1 页面列表

| 页面 | 路由 | 说明 |
|------|------|------|
| 登录/初始化 | `/login` | 双模式自适应 UI |
| 仪表盘 | `/` | vault 状态概览 |
| Provider 管理 | `/providers` | CRUD、类型筛选 |
| 设置 | `/settings` | vault 操作 + OpenClaw 配置生成 + API Token 管理（server） |

### 8.2 Login.vue 双模式逻辑

启动时调用 `/api/vault/status`，根据 `mode` 字段切换 UI：

**Local 模式：**
- vault 未初始化 → 显示设置主密码表单（初始化）
- vault 已初始化 → 显示解锁表单

**Server 模式：**
- 显示登录/注册 Tab
- 系统登录成功后 → 显示 vault 解锁或初始化表单
- vault 初始化 = 设置该用户的 vault 主密码（与系统登录密码独立）

### 8.3 Settings.vue 功能

- Vault 状态显示（锁定/解锁）
- 立即锁定按钮
- OpenClaw 配置自动生成（根据已有 Provider 生成完整 JSON）
- HTTP 代理使用示例
- **API Token 管理卡片（仅 server 模式显示）**
  - 查看已有 Token 列表（名称、创建时间、最后使用时间）
  - 生成新 Token（名称可自定义）
  - 撤销 Token
  - 新生成 Token 仅显示一次，提示用户立即复制

---

## 九、部署方案

### 9.1 Local 模式（开发/个人）

```bash
# 启动方式一：脚本（Linux/macOS）
./scripts/start-local.sh

# 启动方式二：手动（Windows PowerShell）
# 1. Daemon
$env:VAULT_MODE="local"; .\daemon\target\release\blingsec-daemon.exe --bind 127.0.0.1 --port 50001

# 2. API
$env:VAULT_MODE="local"; $env:DAEMON_URL="http://127.0.0.1:50001"; .\api\blingsec-api.exe

# 3. Frontend（开发服务器）
cd frontend; npm run dev
```

### 9.2 Server 模式（Docker Compose）

```bash
# 一键启动（自动生成 JWT_SECRET）
./scripts/start-server.sh

# 或手动
docker compose -f docker/docker-compose.yml up -d
```

**docker-compose.yml 服务架构：**
- `daemon`：Rust daemon，监听内网 127.0.0.1:50001，挂载 `vault_data` 卷
- `api`：Go API，通过内部网络访问 daemon
- `frontend`：nginx，反代 `/api/*` 到 api 服务，对外暴露 50000 端口

### 9.3 环境变量汇总

| 变量 | 服务 | 说明 |
|------|------|------|
| `VAULT_MODE` | daemon, api | `local`（默认）或 `server` |
| `VAULT_DATA_DIR` | daemon | vault 数据目录，默认 `~/.blingsec` |
| `DAEMON_URL` | api | daemon 地址，默认 `http://127.0.0.1:50001` |
| `BLINGSEC_JWT_SECRET` | api | JWT 签名密钥（生产必填） |
| `RUST_LOG` | daemon | 日志级别，如 `info`, `debug` |
| `BLINGSEC_DAEMON_URL` | resolver | daemon 地址（远程模式） |
| `BLINGSEC_TOKEN` | resolver | API Token（server 远程模式） |

---

## 十、GitHub Actions 自动发布

触发条件：推送 `v*.*.*` 格式 tag

构建矩阵（5 平台）：

| 平台 | Target | Runner |
|------|--------|--------|
| Windows x86_64 | `x86_64-pc-windows-msvc` | windows-latest |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | ubuntu-latest |
| Linux aarch64 | `aarch64-unknown-linux-gnu` | ubuntu-latest (cross) |
| macOS x86_64 | `x86_64-apple-darwin` | macos-latest |
| macOS Apple Silicon | `aarch64-apple-darwin` | macos-latest |

发布产物：各平台 `blingsec-resolver` 二进制 + `SHA256SUMS.txt`

---

## 十一、技术栈

| 层 | 技术 | 说明 |
|----|------|------|
| Daemon | Rust 1.70+, tokio, axum, aes-gcm, argon2, redb, sha2 | 核心加密存储网关 |
| API | Go 1.23+, Gin, golang-jwt | REST API 层 |
| Frontend | Vue 3, Vite, Element Plus, Pinia, Axios | 管理界面 |
| Resolver | Rust, clap, reqwest (blocking), serde_json | CLI exec provider |
| 容器化 | Docker, Docker Compose, nginx | 生产部署 |
| CI/CD | GitHub Actions | 多平台二进制自动发布 |

---

## 十二、安全设计原则

1. **密钥不落盘**：Vault 主密码仅在内存中持有，用于解密，绝不存储
2. **最小暴露面**：daemon 只监听内网（127.0.0.1），不对外暴露；外部只能通过 API 层访问
3. **会话隔离**：server 模式每个用户有独立 vault 文件和 daemon_token，互不影响
4. **API Token 单次展示**：生成后仅显示一次原始 token，之后存储 SHA-256 哈希，无法找回
5. **密码哈希**：用户系统密码使用 Argon2id（内存困难算法），抵抗暴力破解
6. **加密认证**：AES-GCM 提供加密 + 完整性认证，任何篡改都会导致解密失败

---

## 十三、团队版公用凭证（Server 模式扩展）

**适用**：仅 `VAULT_MODE=server` 时生效。

### 13.1 目标

- **公用凭证**：团队内所有人登录后均可**查看**和**使用**（list、get_credential、proxy、Resolver）；由具备权限的人或通过“共享库”密码维护。
- **个人凭证**：每个用户自己维护，仅本人可见、可用（保持现有每用户 vault 行为）。

### 13.2 存储与范围

| 范围 | 存储位置 | 可见/可用 |
|------|----------|-----------|
| 个人 | `{VAULT_DATA_DIR}/{username}/vault.enc` | 仅该用户 |
| 公用 | `{VAULT_DATA_DIR}/_shared/vault.enc` | 所有已登录用户 |

### 13.3 行为约定

- **list_providers**：返回当前用户个人 providers + 已解锁的共享 vault 的 providers；每条带来源标识（如 `scope: "personal"` / `scope: "shared"`）。
- **get_credential(provider)**：先查个人 vault，若无再查共享 vault（若已解锁）；同名时个人优先。
- **create/update/delete**：支持参数 `scope: "personal" | "shared"`；shared 仅允许具备“共享库”权限的用户（如管理员或持有共享库解锁权限的 token）。

### 13.4 权限与解锁

- 共享 vault 独立主密码，由管理员或首次创建者设置；仅授权用户可解锁/锁定/初始化共享库。
- 具体权限模型（如 redb 中 `is_admin`、或“共享库管理员”角色）在实现时确定，见 `docs/PLAN.md` Phase 1。
