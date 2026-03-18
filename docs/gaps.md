# Blingsec Vault — 需求与实现差距报告

基于 `requirements.md` 与当前代码的对照结果。

---

## 一、Go API 层

### 1.1 Server 模式下未向 Daemon 传递用户身份（严重）

**需求**：Server 模式下，所有 MCP 操作需在 `arguments._token` 中携带有效的 daemon_token 或 API Token，Daemon 据此选择对应用户的 vault。

**现状**：

- 仅部分接口显式传 token：`GetVaultStatusWithToken`、`UnlockVaultWithToken`、`InitVaultWithToken`、`CreateAPIToken`、`ListAPITokens`、`RevokeAPIToken`。
- 以下接口仍使用共享 client，且**从未**设置 `apiToken`，导致在 server 模式下会以“无 token”调用 daemon，必然失败或被误判为 _local：
  - `ListProviders`
  - `GetProvider`
  - `CreateProvider`
  - `UpdateProvider`
  - `DeleteProvider`
  - `LockVault`

**建议**：在 server 模式下，所有会调用 daemon 的 handler 在发起请求前设置当前用户 token，例如：

- 在受保护路由的 handler 开头：`if s.serverMode { s.daemonClient.SetAPIToken(middleware.GetDaemonToken(c)) }`，或
- 为上述方法增加 `WithToken(userToken)` 版本，在 handler 中从 context 取 token 并传入。

同时需为 **LockVault** 增加“带 token”的调用路径（或先 SetAPIToken 再 LockVault），否则 server 模式下锁定的是错误 vault 或直接报错。

---

### 1.2 handleVerify 在 Server 模式下未按用户查 Vault 状态

**需求**：`GET /api/auth/verify` 验证 token 有效性，并应能反映“当前用户”的 vault 状态。

**现状**：`handleVerify` 固定调用 `GetVaultStatus()`，未传 token。在 server 模式下应使用当前用户的 daemon_token 查询该用户的 vault 状态。

**建议**：若 `s.serverMode`，则调用 `GetVaultStatusWithToken(middleware.GetDaemonToken(c))`（或等价方式），再根据该结果返回 `valid` 与 vault 状态。

---

### 1.3 GetProvider 解析 get_provider_info 响应字段不匹配

**需求**：Daemon 的 `get_provider_info` 返回 JSON 中含 `description`、`base_url` 等字段。

**现状**：`api/internal/daemon/client.go` 中解析响应的结构体使用 `Desc string`（无 `json` tag），Go 默认按字段名 `"Desc"` 反序列化，与 daemon 返回的 `"description"` 不一致，导致描述始终为空。

**建议**：为该结构体增加正确 tag，例如：`Description string \`json:"description"\``（或统一用 `json:"description"` 的字段名），并确保 `base_url` 等与 daemon 约定一致。

---

### 1.4 审计日志覆盖范围不足

**需求**：审计日志应记录“操作时间、操作类型、Provider 名称、请求 IP”等，并支持 `GET /api/audit` 分页查询。

**现状**：

- 仅对**登录成功/失败**调用 `audit.GetStore().Record`。
- Provider 的创建/更新/删除、vault 锁定、get_credential、proxy 等均未写入审计。

**建议**：在以下操作处补充 `audit.GetStore().Record`（并带上 provider、action、IP 等）：
- 创建/更新/删除 Provider
- 锁定 Vault
- 若将来 API 层代理 get_credential 或 proxy，也应记录相应操作类型与 provider。

---

## 二、Rust Daemon 层

### 2.1 vault.enc 文件格式与需求不一致

**需求**（requirements §4.1）：vault.enc 为**二进制**格式：

- `[8 bytes]` magic: `"BLNGSEC1"`
- `[4 bytes]` version: u32 LE
- `[4 bytes]` kdf_params_len
- `[N bytes]` kdf_params JSON
- `[32 bytes]` salt
- `[12 bytes]` nonce
- `[M bytes]` ciphertext (AES-GCM)
- `[16 bytes]` GCM auth tag

**现状**：

- `daemon/src/vault/storage.rs` 使用 **JSON 文本**格式：顶层为 `StorageHeader`（version、salt、data 等）的 JSON，其中 `data` 为加密内容的某种序列化（当前为 EncryptedData 的 JSON）。
- 未使用 magic、固定二进制布局、以及需求中的 nonce/tag 分离描述。

**建议**：按需求实现二进制 vault 格式（或在需求允许的前提下，在文档中明确“当前为 JSON 格式，后续迁移到二进制”并保留兼容策略）。

---

### 2.2 vault_status 返回的 vault_path 在 Server 模式下不准确

**需求**：`vault_status` 返回 `initialized, unlocked, vault_path`，且 server 模式下应按“当前用户”返回其 vault 路径。

**现状**：`handle_vault_status` 中统一使用 `state.config.paths.vault` 作为 `vault_path`。在 server 模式下，每个用户对应 `{VAULT_DATA_DIR}/{username}/vault.enc`，与全局 `paths.vault` 不一致。

**建议**：在已解析出 `vault_key`（local 为 `_local`，server 为 username）时，用 `state.vault_path_for_user(&vault_key)`（或从已存在的 `VaultManager` 取 path）作为 `vault_path` 返回，而不是 `state.config.paths.vault`。

---

### 2.3 /proxy 仅支持 Local 模式

**需求**：Daemon 在 `/proxy` 提供透明 HTTP 代理，通过请求头指定 provider 与目标 URL，并注入凭证。

**现状**：`daemon/src/proxy/handler.rs` 中写死使用 `AppState::LOCAL_KEY` 从 vault 取凭证，未读取任何 token 或用户标识。在 server 模式下多用户无法通过 /proxy 使用各自 vault 中的 provider。

**建议**：

- 在 server 模式下支持通过请求头（例如 `X-Blingsec-Token` 或现有 MCP 的 _token 语义）指定用户 token，用该 token 解析出 vault_key 再取凭证；或
- 在文档中明确“/proxy 仅用于 local 模式”，并在需求中相应收缩范围。

---

## 三、前端

### 3.1 需求符合度概览

- **登录/初始化**：Login.vue 已按双模式（local/server）、初始化/解锁流程区分，与需求 §8.2 基本一致。
- **仪表盘**：路由 `/` 对应 Dashboard，符合 §8.1。
- **Provider 管理**：`/providers`、Settings 中的 OpenClaw 配置生成与 HTTP 代理说明、API Token 管理卡片（仅 server 模式）已存在，与 §8.3 大致一致。
- **设置**：含 vault 状态、立即锁定、OpenClaw 配置、HTTP 代理示例、API Token 管理；TOTP/会话超时/自动锁库等为 UI 占位（disabled），需求未强制，可保留或后续实现。

### 3.2 小差异（可选）

- 需求未要求“重置保险库”按钮；当前 Settings 有危险操作区的“重置保险库”。若产品上不允许，可隐藏或改为需二次确认的流程。
- 注册表单：需求要求 server 模式“密码至少 6 位”，部分前端校验为 8 位（如 placeholder “至少8位”），建议与后端/需求统一（后端 register 为 min=6）。

---

## 四、Resolver（blingsec-resolver）

- 命令行参数：`--daemon-url`、`--token`、`--timeout` 及环境变量与需求 §7.2 一致。
- 凭证 ID 语法：`provider_name`、`provider_name#username`、`provider_name#password`、`provider_name#field` 已在 `ParsedId` 与 `extract_credential_value` 中实现，符合 §7.3。
- OpenClaw 配置示例在需求与 Settings 生成片段中一致，无缺口。

---

## 五、与 OpenClaw Secrets 文档的符合性

依据 [OpenClaw Secrets Management](https://docs.openclaw.ai/gateway/secrets) 的 exec provider 约定进行对照。

### 5.1 已符合的部分

| 项目 | OpenClaw 约定 | 当前实现 |
|------|----------------|----------|
| SecretRef 形状 | `{ source: "exec", provider: "...", id: "..." }` | 配置示例一致 |
| provider 名称 | 匹配 `^[a-z][a-z0-9_-]{0,63}$` | `blingsec` 符合 |
| 请求 stdin | `{ protocolVersion, provider, ids }` | `SecretRequest` 使用 `rename = "protocolVersion"` 及 `ids`，兼容 |
| 响应 stdout | `{ protocolVersion, values[, errors] }` | `SecretResponse` 含 `values`、可选 `errors`，格式一致 |
| errors 结构 | `{ "id": { "message": "..." } }` | `ErrorInfo { message }` 序列化符合 |
| jsonOnly | exec 支持 `jsonOnly: true` | 仅用 JSON 通信，兼容 |
| 超时 | exec 支持 timeout | resolver 有 `--timeout`，配置示例可配 `timeout: 30000` |

### 5.2 凭证 ID 字符集偏差（重要）

**OpenClaw 约定**（exec provider 校验）：

- `id` 必须匹配：`^[A-Za-z0-9][A-Za-z0-9._:/-]{0,255}$`
- `id` 不得包含以 `/` 分隔的路径段 `.` 或 `..`（如 `a/../b` 会被拒绝）

即允许的字符为：首字符字母或数字，后续可为字母、数字、`.`、`_`、`:`、`/`、`-`。**不包含 `#`**。

**当前实现与需求**：

- requirements §7.3 与 resolver 使用 **`#`** 作为子字段分隔符：`provider_name#username`、`provider_name#password`、`provider_name#field`。
- 因此带 `#` 的 id（如 `github#username`）会在 **OpenClaw 配置校验阶段被拒绝**，无法进入 resolver。

**建议**（二选一或兼容两种）：

1. **推荐**：增加以 **`/`** 为分隔符的语法，并与 `#` 并存；在文档与配置示例中**优先推荐** `/` 形式以符合 OpenClaw：
   - `provider_name/username`、`provider_name/password`、`provider_name/field`
   - 解析时若存在 `/`，则最后一段为 subfield，前面为 provider 名（注意 provider 名本身可含 `/` 时需约定是否允许，一般建议 provider 名不含 `/`，仅最后一段为 subfield）。
2. **或**：仅支持符合 OpenClaw 的 id（即不用 `#`），子字段统一改为 `/`，并更新 requirements §7.3 与前端 Settings 生成的示例（如 `github/username`、`github/password`）。

同时建议在 **requirements.md** 和 **Settings 生成的 OpenClaw 配置片段**中注明：为通过 OpenClaw 的 id 校验，子字段请使用 `/`（如 `openai`、`github/username`、`github/password`），避免使用 `#`。

### 5.3 其他说明

- **passEnv**：OpenClaw 可为 exec 配置 `passEnv`。若用户需要向 resolver 传 `BLINGSEC_DAEMON_URL`、`BLINGSEC_TOKEN`，可在 provider 配置中加上 `passEnv: ["BLINGSEC_DAEMON_URL", "BLINGSEC_TOKEN"]`。当前需求/示例未写，可在文档中补充为可选用法。
- **command 路径**：OpenClaw 要求 `command` 为绝对路径且默认不为符号链接；我们的示例使用 `/path/to/blingsec-resolver` 或带参数的 `blingsec-resolver`，与文档一致。若通过 Homebrew 等安装为符号链接，用户需按 OpenClaw 文档设置 `allowSymlinkCommand` 和 `trustedDirs`。

---

## 六、文档与协议

### 6.1 mcp-api.md / internal-api.md 与 requirements 不一致

- **requirements**：API ↔ Daemon 仅通过 **MCP JSON-RPC over HTTP (`/mcp`)** 通信；工具名包括 `vault_init`、`vault_unlock`、`vault_lock`、`vault_status`、`get_credential`、`list_providers`、`create_provider`、`update_provider`、`delete_provider`，以及 server 专属 `register_user`、`system_login`、`create_token`、`list_tokens`、`revoke_token`。
- **mcp-api.md**：仍描述旧版 MCP（如 `unseal`/`seal`、`search_providers`、`execute`、session_id 等），与当前 daemon 实现的工具名和流程不一致。
- **internal-api.md**：描述 Go 通过 **/internal** REST 与 daemon 通信，与 requirements 中“仅 MCP”不符；当前实现已是 Go 调用 `/mcp`，未使用 `/internal`。

**建议**：以 requirements 和当前实现为准，更新 mcp-api.md（工具列表、参数、无 session 而用 _token 等），并弱化或删除 internal-api.md 中与 /internal 相关的描述，避免误导。

---

## 七、差距优先级汇总

| 优先级 | 项目 | 说明 |
|--------|------|------|
| P0 | Go API server 模式未传 token | ListProviders/Create/Update/Delete/LockVault 等不传 daemon_token，server 模式不可用 |
| P0 | handleVerify 在 server 模式未按用户查状态 | 验证结果不能反映当前用户 vault 状态 |
| P1 | **OpenClaw exec id 字符集** | 使用 `#` 的 id（如 `github#username`）不符合 OpenClaw 的 `^[A-Za-z0-9][A-Za-z0-9._:/-]{0,255}$`，会被拒绝；应支持并推荐 `/` 分隔（如 `github/username`） |
| P1 | Daemon vault.enc 格式 | 当前 JSON 存储与需求规定的二进制格式不一致 |
| P1 | Daemon vault_status 的 vault_path | Server 模式应返回对应用户路径 |
| P1 | /proxy 仅 local | Server 模式无法使用 /proxy 按用户注入凭证 |
| P2 | Go GetProvider 解析 description | 前端/API 无法正确显示 provider 描述 |
| P2 | 审计日志范围 | 仅登录被记录，缺少 Provider 与 vault 操作 |
| P3 | 文档 | mcp-api.md / internal-api.md 与 requirements 及实现不同步；补充 OpenClaw passEnv/command 说明 |
| P3 | 前端 | 注册密码位数、重置保险库等与需求/后端统一即可 |

---

*文档生成后可根据优先级逐项实现或调整需求。*
