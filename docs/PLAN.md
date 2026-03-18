# Blingsec Vault — 实施计划

本文档汇总：**需求与实现的差距修复**、**OpenClaw 兼容性**、以及**团队版公用凭证**新需求，形成统一实施计划。

---

## 一、计划概览

| 阶段 | 目标 | 优先级 |
|------|------|--------|
| **Phase 0** | 修复现有差距，使 Server 模式可用且与 OpenClaw 兼容 | P0–P3 |
| **Phase 1** | 团队版：公用凭证 + 个人凭证（所有人可见/用公用，个人维护私有） | 新需求 |

---

## 二、Phase 0：差距修复

### 2.1 P0 — 必须立即修复（Server 模式可用性）

| # | 项目 | 位置 | 实施要点 |
|---|------|------|----------|
| 0.1 | Server 模式下所有 Daemon 调用携带用户 token | Go API | 在受保护路由的 handler 入口统一设置：`if s.serverMode { s.daemonClient.SetAPIToken(middleware.GetDaemonToken(c)) }`。覆盖：ListProviders、GetProvider、CreateProvider、UpdateProvider、DeleteProvider、**LockVault**。若无 token 则返回 401。 |
| 0.2 | handleVerify 按当前用户查 Vault 状态 | Go API | `handleVerify` 中：若 `s.serverMode`，则调用 `GetVaultStatusWithToken(middleware.GetDaemonToken(c))`，再根据该用户的 initialized/unlocked 返回 `valid`。 |

**验收**：Server 模式下载入后，Provider 列表/创建/编辑/删除、锁定保险库、前端验证状态均按当前用户生效，且互不串数据。

---

### 2.2 P1 — 高优先级

| # | 项目 | 位置 | 实施要点 |
|---|------|------|----------|
| 0.3 | OpenClaw exec id 字符集 | Resolver + 需求/前端文档 | Resolver 支持以 **`/`** 为子字段分隔符（如 `github/username`、`github/password`），与现有 `#` 并存或仅保留 `/`。requirements §7.3、Settings 生成的 OpenClaw 配置示例改为 `/` 并注明：为通过 OpenClaw 的 id 校验，请使用 `/` 而非 `#`。 |
| 0.4 | vault_status 返回对应用户的 vault_path | Daemon | `handle_vault_status` 在解析出 `vault_key` 后，用 `state.vault_path_for_user(&vault_key)` 返回路径；无 manager 时也可用该函数生成预期路径。 |
| 0.5 | /proxy 在 Server 模式下支持多用户 | Daemon | 从请求头读取 `X-Blingsec-Token`（或约定名），解析出 vault_key，再取该用户的凭证进行代理；无 token 时 401。 |
| 0.6 | vault.enc 二进制格式（可选延后） | Daemon | 按 requirements §4.1 实现二进制格式（magic、version、kdf_params、salt、nonce、ciphertext、tag）；或暂在需求/文档中写明“当前为 JSON 格式，二进制为后续版本”，并保留迁移方案。 |

---

### 2.3 P2 — 中优先级

| # | 项目 | 位置 | 实施要点 |
|---|------|------|----------|
| 0.7 | GetProvider 解析 description/base_url | Go API | `api/internal/daemon/client.go` 中解析 `get_provider_info` 响应的结构体增加 `json:"description"`（及 `json:"base_url"` 如未覆盖），确保前端能正确显示。 |
| 0.8 | 审计日志覆盖 Provider 与 Vault 操作 | Go API | 在 CreateProvider、UpdateProvider、DeleteProvider、LockVault 等 handler 中调用 `audit.GetStore().Record`，记录 action、provider、IP、user/session 等；与现有登录审计一致。 |

---

### 2.4 P3 — 低优先级 / 文档与体验

| # | 项目 | 位置 | 实施要点 |
|---|------|------|----------|
| 0.9 | 文档与 OpenClaw 说明 | docs | 以 requirements 和当前实现为准更新 mcp-api.md（工具列表、参数、_token）；弱化或移除 internal-api.md 的 /internal 描述；在需求或 README 中补充 passEnv、command 路径与 allowSymlinkCommand 的说明。 |
| 0.10 | 前端小统一 | Frontend | 注册密码位数与后端一致（如 6 位）；重置保险库若保留则加强确认或按产品要求隐藏。 |

---

## 三、Phase 1：团队版 — 公用凭证与个人凭证

### 3.1 需求摘要

- **团队版（Server 模式）**下：
  - **公用凭证**：所有人登录后均可**查看**和**使用**（如 get_credential、proxy、OpenClaw Resolver）；由具备权限的人（如管理员）或通过“共享库密码”维护。
  - **个人凭证**：每个用户自己维护，仅本人可见、可用（保持现有每用户 vault 语义）。

### 3.2 设计要点（建议）

| 维度 | 建议方案 | 说明 |
|------|----------|------|
| **存储** | 增加“共享 vault”：`{VAULT_DATA_DIR}/_shared/vault.enc` | 与各用户 `{data_dir}/{username}/vault.enc` 并列；仅 Server 模式存在。 |
| **解锁** | 共享 vault 单独主密码，由管理员或首次创建者设置 | 可考虑：仅特定角色可解锁/修改共享库，或通过“共享库密码”在管理端解锁后常驻内存直至 daemon 重启/锁库。 |
| **列表** | `list_providers` 返回 = 当前用户个人 providers + 共享 vault 的 providers | 每条带来源标识（如 `scope: "personal"` / `scope: "shared"`），前端可区分展示。 |
| **获取凭证** | `get_credential(provider)`：先查个人 vault，再查共享 vault | 同名时个人优先（或约定共享与个人不允许重名，由实现决定）。 |
| **创建/更新/删除** | 个人：仅操作自己的 vault；共享：需权限或共享库已解锁且调用方有权限 | 可引入简单“管理员”角色（如 redb 中 user 表增加 `is_admin`），或“能解锁共享库的 token”即视为可写共享。 |
| **Resolver/API** | 使用现有 token；daemon 内部按上述顺序合并个人+共享 | 无需改 OpenClaw 配置；仅 daemon/API 逻辑与数据模型扩展。 |

### 3.3 实施任务拆解（Phase 1）

| # | 任务 | 层 | 要点 |
|---|------|----|------|
| 1.1 | 数据与存储模型 | Daemon | 增加 `_shared` vault_key 及 `{data_dir}/_shared/vault.enc` 的创建/加载；Server 模式启动时若存在则加载 VaultManager（不解密）。 |
| 1.2 | 共享 vault 解锁/锁定/初始化 | Daemon | 新增或复用 MCP 工具：如 `shared_vault_init`、`shared_vault_unlock`、`shared_vault_lock`、`shared_vault_status`；权限：仅管理员或后续约定的“共享库管理员”可调。 |
| 1.3 | list_providers 合并个人+共享 | Daemon | 在 `handle_list_providers` 中：解析出 user vault_key 后，读取个人 providers 列表；若存在共享 vault 且已解锁，则合并共享的 providers；每条带 `scope: "personal"` 或 `scope: "shared"`。 |
| 1.4 | get_credential 个人优先再共享 | Daemon | 在 `handle_get_credential` 中：先查当前用户 vault，若无该 provider 再查共享 vault（若已解锁），返回第一个匹配的凭证。 |
| 1.5 | create/update/delete 支持 scope | Daemon | create_provider / update_provider / delete_provider 增加可选参数 `scope: "personal" | "shared"`（默认 personal）。shared 时校验权限（如 is_admin 或共享库已由该 token 解锁）。 |
| 1.6 | API 层：共享 vault 状态与操作 | Go API | 新增或扩展路由：如 `GET /api/vault/shared-status`、`POST /api/vault/shared-unlock`、`POST /api/vault/shared-lock`（需管理员或约定权限）；Provider CRUD 请求体支持 `scope`，并传给 daemon。 |
| 1.7 | 用户与权限模型（可选） | Daemon + API | 若采用“管理员”控制共享库：redb 的 user 表增加 `is_admin` 或单独 roles 表；system_login 返回的 token 或 JWT 中带角色；daemon 的 shared_* 工具校验该 token 是否 admin。 |
| 1.8 | 前端：Provider 列表区分个人/共享 | Frontend | Providers 列表展示“个人 / 团队”标签或分组；筛选器可选“全部 / 个人 / 团队”。 |
| 1.9 | 前端：创建/编辑 Provider 时选择范围 | Frontend | 创建/编辑表单增加“范围”：个人 / 团队（团队选项仅在有权限时显示或可点）；提交时带 `scope`。 |
| 1.10 | 需求与文档更新 | requirements.md + docs | 在 requirements 中新增“团队版公用凭证”一节：存储、权限、列表/获取顺序、API 与 MCP 行为；gaps.md 中可标注“已纳入 PLAN Phase 1”。 |

---

## 四、依赖与顺序建议

```
Phase 0 (必须先完成)
├── 0.1, 0.2 (P0)     → Server 模式可用
├── 0.3 (P1 Resolver) → OpenClaw 兼容
├── 0.4, 0.5 (P1)     → vault_path、proxy 多用户
├── 0.7, 0.8 (P2)     → 描述解析、审计
└── 0.9, 0.10 (P3)    → 文档与前端小统一

Phase 1 (在 Phase 0 完成后)
├── 1.1, 1.2          → 共享 vault 存储与解锁
├── 1.3, 1.4, 1.5     → Daemon 合并列表与 get_credential、CRUD scope
├── 1.6, 1.7          → API 与权限（若做管理员）
└── 1.8, 1.9, 1.10    → 前端与文档
```

- **vault.enc 二进制格式（0.6）** 可与 Phase 0 并行或延后，不影响 Server 模式与公用凭证功能。

---

## 五、验收标准（简要）

- **Phase 0**
  - Server 模式：多用户登录后各自仅见、仅用己方 Provider；锁定/解锁/列表/CRUD 均按用户隔离。
  - OpenClaw：使用 `id` 如 `openai`、`github/username`（含 `/`）可正常解析，文档与示例推荐 `/`。
  - vault_status 返回对应用户路径；/proxy 在 Server 模式下可通过 header 指定用户。
  - 审计含登录与 Provider/Vault 操作；GetProvider 返回正确 description/base_url。
- **Phase 1**
  - 团队版下存在“共享 vault”；有权限用户可初始化/解锁/维护共享 Provider。
  - 所有登录用户 list_providers 可见“个人 + 共享”，get_credential 个人优先再共享。
  - 前端可区分并筛选个人/团队，创建时可选范围（团队需权限）。

---

## 六、文档索引

- **需求**：`docs/requirements.md`
- **差距明细**：`docs/gaps.md`
- **本计划**：`docs/PLAN.md`
- **OpenClaw 约定**：[Secrets Management](https://docs.openclaw.ai/gateway/secrets)

以上内容可根据实现进度更新为“进行中/已完成”并补充具体 PR 或提交引用。
