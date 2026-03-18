# OpenClaw 集成设计与说明

本文档完整描述 Blingsec Vault 与 OpenClaw 的集成：核心诉求、支持场景、配置方式、数据流、自动解锁与 Token 轮换，以及 Resolver 与「本机保存密码」的区别等。配套实操配置见 [OPENCLAW-INTEGRATION.md](OPENCLAW-INTEGRATION.md)。

---

## 一、前因后果与核心诉求

### 1.1 三条核心诉求

1. **支持本地和服务器两种模式**  
   - 本地：Daemon 跑在本机，Vault 存本地文件（如 `~/.blingsec/vault.enc`）。  
   - 服务器：Daemon 跑在远端，多用户、每人独立或共享 Vault，通过 API Token 区分用户。

2. **支持单机和团队两种场景**  
   - 单机：一人一机、单 Vault。  
   - 团队：多人、多端，每人自己的 Token（或共享库 + 管理员）。

3. **OpenClaw 不看到 API Key / 密码（在可行范围内）**  
   - 对于**模型/API 调用**：希望 API Key、Bearer Token 等**不进入** OpenClaw 进程或配置，请求由「网关」注入凭证后转发。  
   - 对于**网页登录页填表**：OpenClaw 需要把用户名和密码**填进表单**，填表动作必然由 OpenClaw 侧执行，因此**此类凭证会进入 OpenClaw**；通过 Resolver 从 Blingsec 按需获取，而不是写死在配置文件里，仍优于明文保存。

### 1.2 为何采用「双轨」：代理 + Resolver

- **API/模型凭证**：若通过 exec + Resolver 把 API Key 打到 stdout，OpenClaw 会把它放进内存 snapshot，与「不看到 API Key」矛盾。因此**只走代理路径**：OpenClaw 的请求发到 Daemon（HTTP 代理或 MCP `execute`），由 Daemon 注入凭证并转发，**密钥不返回给 OpenClaw**。
- **密码/表单登录凭证**：OpenClaw 需要将用户名和密码填进网页登录页，**必须能拿到**凭证才能填表，因此**必须支持 Resolver（exec）** 或 MCP `get_credential`，专门用于此类场景。

因此形成「双轨」：  
- **轨一**：API/模型 → 代理或 MCP `execute`（密钥不出 Daemon）。  
- **轨二**：密码/表单登录 → Resolver（exec）或 MCP `get_credential`（凭证按需进入 OpenClaw 用于填表）。

### 1.3 为何以 MCP 为主

- 与 [Jentic](https://docs.jentic.com/guides/openclaw/) 等「网关握有真实密钥、MCP 原生集成」的思路一致。  
- OpenClaw 将 Blingsec Daemon 添加为 **MCP 服务器**（`POST /mcp`），可调用 `list_providers`、`get_provider_info`、`execute`、`get_credential` 等工具；模型请求再通过 **HTTP 路径代理**（baseUrl → `/proxy/<Provider>`）或 MCP `execute` 转发，更贴合 AI 工具链。

### 1.4 为何要「自动解锁」与思路 B

- **问题**：Vault 默认需用户在前端输入主密码解锁；若用户不一直守着浏览器，OpenClaw/Resolver 在 Vault 已锁时无法取凭证。  
- **目标**：配置一个「自动解锁 Token」后，OpenClaw 或 Resolver 请求时若带上该 token，Daemon **验证通过即自动解锁**，无需用户再开页面输入主密码。  
- **思路 B**：Token **仅作验证与密钥派生**，不把主密码当 token 用。  
  - 用户用主密码解锁后，在设置中「绑定」自动解锁 Token。  
  - Daemon 用 **token 派生出的 key** 加密 Vault 主解密 key，密文存本地；不存 token 明文。  
  - 请求带 token 时：校验 token → 用 token 派生 key 解出 Vault 主 key → 在内存中解锁。  
- **Token 定期更换**：支持在设置中轮换 Token，旧 token 失效；可选支持多 token 过渡期，便于客户端逐步更新配置。

### 1.5 Resolver 与「本机保存密码」的区别

- **本机保存**：密码写在 `.env`、config 等文件中，**明文或弱保护**落盘；易误提交、易被同机进程读取。  
- **Resolver（Blingsec）**：密码存在 **Vault** 中，用主密码 **加密** 落盘（如 `vault.enc`）；只有解锁后通过 Daemon 按需取出。配置里只有 `provider` + `id`，**没有密码明文**；Resolver 按需向 Daemon 请求，凭证在「使用时」才出现在内存。  
- **结论**：Resolver 不是「和本机保存一样」，而是「本机加密保存 + 统一出口 + 按需交付」；填表时密码会进 OpenClaw 进程，但**落盘是密文、配置中无密码**，仍优于明文写文件。

---

## 二、支持场景总览

### 2.1 部署与身份（四种组合）

| 组合         | MCP 接入 | 模型请求 | 密码/表单登录 | 说明 |
| ------------ | -------- | -------- | ------------- | ---- |
| 本地 + 单机  | Daemon 为 MCP 服务器（如 `http://127.0.0.1:50001/mcp`），可不传 Token | baseUrl → `/proxy/<Provider>` 或 MCP `execute` | exec + Resolver（或 MCP `get_credential`） | 本机 Daemon，Vault 为 `_local` |
| 本地 + 团队  | 同上，Server 模式时 MCP 带 `_token` | 同上，HTTP 代理可加 `X-Blingsec-Token` | 同上，Resolver 带 `--token` | 多人同机 |
| 服务器 + 单机| `http://<服务器>:50001/mcp`，请求带 `_token`（API Token） | baseUrl → 服务器 `/proxy/<Provider>` 或 MCP `execute` | Resolver 带 `--daemon-url` + `--token` | 单用户连自己的 Vault |
| 服务器 + 团队| 同上，每人自己的 Token | 同上 | 同上 | 每人独立 Vault 或共享库 |

- **本地模式**：`vault_key = _local`，MCP 可不传 `_token`。  
- **Server 模式**：`_token` 或 `X-Blingsec-Token` 解析为用户，使用对应用户的 Vault。

### 2.2 凭证用途（两种场景、两种方式）

| 场景               | 凭证是否进入 OpenClaw | 推荐方式 | 说明 |
| ------------------ | --------------------- | -------- | ---- |
| **API/模型调用**   | **不要**              | HTTP 路径代理 或 MCP `execute` | 请求由 Daemon 注入凭证并转发，密钥不返回 |
| **密码/表单登录**  | **要**（填表必须拿到）| Resolver（exec）或 MCP `get_credential` | OpenClaw 填表需拿到用户名和密码，用 Resolver 按需取 |

### 2.3 凭证类型与 API 认证支持

- **Vault 内凭证类型**：Simple（单值/API Key）、UsernamePassword（用户名+密码）、Custom（自定义字段）。  
- **代理 / MCP execute 注入方式**：Simple → `Authorization: Bearer <value>`；UsernamePassword → `Authorization: Basic base64(user:pass)`；Custom → 若有 `token`/`api_key` 则 Bearer，否则按字段。  
- **限制**：仅当目标 API 接受 **Bearer** 或 **Basic** 时，当前实现可直接支持；若 API 只认自定义头（如 `X-API-Key`），需后续扩展「按配置注入指定头」。网页表单登录依赖 OpenClaw 侧填表，Blingsec 只负责存凭证和按需提供给 OpenClaw（通过 Resolver / `get_credential`）。

---

## 三、配置方式

### 3.1 通用前提

- 本机或服务器已运行 **Blingsec Daemon**（默认 `http://127.0.0.1:50001` 或服务器地址）。  
- Vault 已初始化；若未配置自动解锁，需用户在前端**先解锁一次**，之后 OpenClaw/Resolver 才能取到凭证。  
- 已在 Blingsec 中添加对应 **Provider**（如 openai、某网站登录），并配置好 base_url（代理路径需要）。

### 3.2 API/模型凭证（不进入 OpenClaw）

- **添加 MCP 服务器**：在 OpenClaw 中配置 Blingsec Daemon 为 MCP 服务器，端点 `POST /mcp`（如 `http://127.0.0.1:50001/mcp`）；服务器模式时请求需带 `_token`（或 HTTP 头 `X-Blingsec-Token`）。  
- **模型 baseUrl**：将模型/服务的 baseUrl 设为 `http://<daemon>/proxy/<Provider名>`（例如 `http://127.0.0.1:50001/proxy/openai`），**不要**为该模型配置 apiKey 的 SecretRef（exec）。  
- **可选**：若客户端支持「每次模型请求走 MCP 工具」，可调用 MCP 工具 `execute(provider, url, method, body)`，由 Daemon 注入凭证并返回上游响应（不返回凭证）。

### 3.3 密码/表单登录凭证（进入 OpenClaw 用于填表）

- 在 OpenClaw 的 **secrets.providers** 中配置 exec provider，**command** 指向 `blingsec-resolver` 的路径；团队/服务器模式时在 command 中加 `--daemon-url` 与 `--token`（或使用环境变量 `BLINGSEC_DAEMON_URL`、`BLINGSEC_TOKEN`）。  
- 在需要填表登录的字段上使用 SecretRef：`{ "source": "exec", "provider": "blingsec", "id": "provider名" }` 或 `provider名/username`、`provider名/password`。  
- 或通过 MCP 工具 `get_credential` 获取后，由 OpenClaw 侧逻辑填表。

### 3.4 自动解锁 Token（思路 B + 定期更换）

- **绑定**：用户用主密码在前端解锁后，在设置中「绑定自动解锁 Token」；Daemon 用 token 派生 key 加密 Vault 主 key 并存盘，仅校验 token 哈希/id。  
- **使用**：OpenClaw 或 Resolver 在请求中携带该 token（如 MCP 参数 `_unlock_token` 或约定 header）；当 Daemon 发现 Vault 已锁且 token 有效时，自动解锁再处理请求。  
- **定期更换**：在设置中「更换/轮换自动解锁 Token」；提供当前有效 token（或已用主密码解锁），再设置新 token；Daemon 用新 token 重新加密 Vault 主 key，旧 token 失效。可选支持多 token 过渡期。建议每 90 天更换一次。

---

## 四、数据流

### 4.1 HTTP 路径代理（API/模型，密钥不经过 OpenClaw）

```mermaid
sequenceDiagram
    participant OC as OpenClaw
    participant D as Daemon
    participant P as Provider<br/>(openai 等)

    OC->>D: HTTP 请求 /proxy/openai/v1/...
    D->>D: 从 Vault 取 openai 凭证
    D->>P: 注入 Authorization，转发请求
    P-->>D: 上游响应
    D-->>OC: 原样返回响应
    Note over OC: 从未接触 API Key
```

- OpenClaw 只看到代理的请求与响应，**从未接触 API Key**。

### 4.2 MCP 工具 execute（API/模型，密钥不经过 OpenClaw）

```mermaid
sequenceDiagram
    participant OC as OpenClaw
    participant D as Daemon
    participant P as 上游 API

    OC->>D: tools/call execute(provider, url, method, body)
    D->>D: 从 Vault 取凭证
    D->>P: 注入凭证并转发 HTTP
    P-->>D: 上游响应
    D-->>OC: result: { http_status, body }
    Note over OC: 结果中无任何凭证
```

- 工具结果中**不返回**任何凭证，只返回上游 HTTP 状态与 body。

### 4.3 Resolver（exec）/ MCP get_credential（密码/表单登录）

```mermaid
sequenceDiagram
    participant OC as OpenClaw
    participant R as Resolver / Daemon
    participant V as Vault

    OC->>R: 需要填表 → exec(blingsec-resolver) 或 get_credential
    R->>V: 从已解锁的 Vault 取 username/password
    V-->>R: 凭证
    R-->>OC: stdout values / MCP content（含用户名、密码）
    Note over OC: 凭证仅用于填表；落盘仅在 Vault 密文，配置无明文
```

- 凭证会进入 OpenClaw 进程用于填表；**落盘**上仅在 Vault 密文中存在，配置中无明文。

### 4.4 自动解锁（思路 B）

```mermaid
flowchart TD
    A[请求带 _unlock_token 且 Vault 已锁] --> B[Daemon 校验 token]
    B --> C{与绑定时的哈希一致?}
    C -->|否| D[返回 Vault is locked]
    C -->|是| E[用 token 派生 key]
    E --> F[解密存储的 vault 主 key 密文]
    F --> G[在内存中解锁 Vault]
    G --> H[继续处理 get_credential / execute / 代理 等请求]
```

- 未带 token 或 token 无效时，仍返回「Vault is locked」，不自动解锁。

---

## 五、集成步骤

### 5.1 本地单机个人

1. 本机启动 Daemon（如 `http://127.0.0.1:50001`）。  
2. 在 Blingsec 前端用主密码解锁 Vault，并添加需要的 Provider（API 与/或 用户名密码类）。  
3. （可选）在设置中绑定**自动解锁 Token**，以便后续 OpenClaw/Resolver 在 Vault 锁定时可自动解锁。  
4. OpenClaw 中：  
   - 添加 Blingsec 为 MCP 服务器（`http://127.0.0.1:50001/mcp`）。  
   - 模型 baseUrl 设为 `http://127.0.0.1:50001/proxy/<Provider名>`，不配置 apiKey 的 exec。  
   - 若需网页登录填表，配置 exec provider 指向 `blingsec-resolver`，对应 id 使用 `provider名` 或 `provider名/username`、`provider名/password`；若使用自动解锁，在请求中配置 `_unlock_token`（或约定 header）。

### 5.2 团队使用场景的集成过程

团队场景下，Blingsec 以 **Server 模式** 部署在一台服务器上，多人通过同一 Daemon 地址访问，每人用自己的账号与 Token；可选启用**共有仓库**后，所有人还能使用团队公用凭证。

```mermaid
flowchart LR
    subgraph admin["管理员"]
        A1["部署 Blingsec Server"]
        A2["可选: 初始化共享库"]
    end
    subgraph member["成员"]
        B1["注册/登录"]
        B2["获取 API Token"]
        B3["配置 OpenClaw/Resolver"]
    end
    A1 --> B1
    A2 --> B2
    B2 --> B3
```

**步骤概览：**

| 角色 | 步骤 | 说明 |
|------|------|------|
| **管理员** | 1. 部署 Blingsec（Go API + Daemon + 前端） | 服务器上 `VAULT_MODE=server`，配置 `VAULT_DATA_DIR` 等。 |
| **管理员** | 2. （可选）初始化**共享库** | 在管理端或具备权限的账号下，初始化共享 Vault 并设置共享库主密码；见下节「共有仓库」。 |
| **成员** | 3. 注册/登录 | 打开 Blingsec 前端（如 `https://vault.company.com`），注册账号或使用管理员创建的账号登录。 |
| **成员** | 4. 解锁个人 Vault | 首次使用需用**个人 Vault 主密码**解锁；之后可按需绑定自动解锁 Token。 |
| **成员** | 5. 获取 API Token | 在「设置 → API Token 管理」中生成 API Token，供无浏览器环境（OpenClaw、Resolver、CI）使用。 |
| **成员** | 6. 配置 OpenClaw | **MCP**：添加 Blingsec 为 MCP 服务器，URL 为 `http(s)://<服务器>:50001/mcp`，请求中带 `_token`（或由 OpenClaw 配置注入）。**模型 baseUrl**：设为 `http(s)://<服务器>:50001/proxy/<Provider名>`；若需识别用户，为请求配置 **`X-Blingsec-Token: <API Token>`**。 |
| **成员** | 7. 配置 Resolver | command 中写：`blingsec-resolver --daemon-url https://vault.company.com:50001 --token <API Token>`（或使用环境变量 `BLINGSEC_DAEMON_URL`、`BLINGSEC_TOKEN`）。 |

- **身份隔离**：Daemon 根据 `_token` / `X-Blingsec-Token` 解析出对应用户，所有 MCP、代理、get_credential 均基于该用户的**个人 Vault**（及若已启用则**共享库**）取凭证，成员之间数据隔离。  
- **自动解锁**：团队模式下同样支持绑定/轮换自动解锁 Token；Resolver 可在参数或环境中传入 `_unlock_token`，Daemon 在 Vault 已锁时验证 token 并自动解锁后再返回凭证。

---

## 六、共有仓库（共享库 / 公用凭证）

在 **Server 模式** 下，除每人独立的个人 Vault 外，可启用**共有仓库**（共享 Vault），用于存放团队公用凭证（如公司统一申请的 API Key、共享账号等）。所有人登录后均可**查看**和**使用**这些凭证，但**写入/修改**通常仅管理员或具备共享库权限的用户可执行。

### 6.1 概念与存储

| 维度 | 说明 |
|------|------|
| **存储** | 共享库对应单独文件：`{VAULT_DATA_DIR}/_shared/vault.enc`，与各用户 `{data_dir}/{username}/vault.enc` 并列；仅 Server 模式存在。 |
| **解锁** | 共享库有**独立主密码**，由管理员或首次创建者设置；解锁后可在内存中保持至 Daemon 重启或主动锁库。 |
| **列表** | `list_providers` 返回 **当前用户个人 providers + 共享库的 providers**，每条带来源标识（如 `scope: "personal"` / `scope: "shared"`），前端可展示为「个人 / 团队」标签或分组。 |
| **获取顺序** | `get_credential(provider)`、代理、MCP `execute` 等：**先查个人 Vault，再查共享库**；同名时个人优先。OpenClaw/Resolver 无需改配置，仍用同一 API Token，Daemon 内部完成合并。 |

### 6.2 谁可以管理共享库

- **初始化/解锁/锁定**：仅具备权限的用户（如管理员，或后续扩展的「共享库管理员」角色）可执行 `shared_vault_init`、`shared_vault_unlock`、`shared_vault_lock` 等。  
- **在共享库中创建/更新/删除 Provider**：需共享库已解锁且调用方有写权限（如管理员）；个人 Vault 的 CRUD 仍仅本人可操作。

### 6.3 与 OpenClaw 集成的对应关系

- **成员配置不变**：成员继续使用自己的 API Token 连接 Daemon；MCP、代理、Resolver 的配置方式与「仅个人 Vault」时一致。  
- **凭证来源透明**：Daemon 在 `list_providers` 中返回个人 + 共享，在 `get_credential` / 代理 / `execute` 中按「个人优先、再查共享」返回凭证；OpenClaw 与 Resolver 无感知，只是可用 Provider 列表变多、同名时优先用个人。  
- **前端展示**：Blingsec 前端可将 Provider 列表按「个人 / 团队」分组或打标签，创建/编辑时可选「保存到个人」或「保存到团队」（团队选项仅在有权限时可用）。

### 6.4 实施状态与参考

- 共有仓库属于 **Phase 1（团队版）** 规划，具体任务见 [PLAN.md](PLAN.md) 第三节「Phase 1：团队版 — 公用凭证与个人凭证」。  
- 当前设计要点：存储模型（`_shared` vault_key）、合并列表与 get_credential 顺序、权限（管理员/共享库管理员）、API 与前端扩展，均在该计划中拆解。

---

## 七、与 OpenClaw / 业界文档的对应

- **OpenClaw Secrets**（[Secrets Management](https://docs.openclaw.ai/gateway/secrets)）：凭证在 activation 时解析进 in-memory snapshot。API Key 不交给 OpenClaw 解析，而是通过代理/MCP execute 由 Daemon 注入；密码/表单登录则通过 exec 或 get_credential 取回，用于填表。  
- **Jentic**（[OpenClaw integration](https://docs.jentic.com/guides/openclaw/)）：同样「网关握有真实密钥、MCP 原生」；Blingsec 提供 MCP + 路径代理 + Resolver，双轨分别对应 API 与表单登录场景。

---

## 八、实施与可选扩展

- **已实现**：Daemon 路径代理（`daemon/src/proxy/handler.rs`）、MCP 工具 execute / get_credential 等（`daemon/src/mcp/handler.rs`）、Resolver 协议（stdin/stdout JSON）。  
- **待实现**：自动解锁（思路 B）、Token 绑定/轮换/验证；前端「自动解锁」设置与 Resolver/OpenClaw 携带 `_unlock_token` 的约定。  
- **可选**：MCP 工具 `proxy_request(provider, path, method, body)`，由 Daemon 根据 Provider base_url 拼 URL 后执行与 `execute` 相同的注入与转发；支持「按配置注入自定义请求头」以兼容更多 API。

---

## 九、参考

- 实操配置与示例：[OPENCLAW-INTEGRATION.md](OPENCLAW-INTEGRATION.md)  
- 团队版与共有仓库计划：[PLAN.md](PLAN.md)  
- MCP 接口：[mcp-api.md](mcp-api.md)  
- SecretRef 协议：[secretref-protocol.md](secretref-protocol.md)  
- 需求与架构：[requirements.md](requirements.md)
