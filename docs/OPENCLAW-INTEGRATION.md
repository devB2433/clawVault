# OpenClaw 集成指南

本文档说明如何将 Blingsec Vault 与 OpenClaw 集成，让 OpenClaw 通过 Vault 安全获取 API 密钥等凭证。设计背景与数据流见 [OPENCLAW-DESIGN.md](OPENCLAW-DESIGN.md)。

**两种凭证用法**：**API/模型密钥**建议走**路径代理**或 MCP `execute`（密钥不进入 OpenClaw）；**密码/表单登录**需用 **Resolver（exec）** 或 MCP `get_credential` 按需取回后填表。

---

## 一、前置条件

1. **Blingsec 已就绪**
   - **本地模式**：本机已启动 Daemon（默认 `http://127.0.0.1:50001`），且已初始化并解锁 Vault，并添加了需要的 Provider（如 openai、github）。若已绑定**自动解锁 Token**，Vault 锁定时也可通过 Resolver/代理 带 token 自动解锁。
   - **团队模式**：已登录 Blingsec 前端，并在「设置 → API Token 管理」中生成一个 API Token（供 Resolver、MCP、代理在无浏览器环境下使用）。若服务器启用了**共有仓库**，成员还可使用团队公用 Provider，配置方式不变（Daemon 内部先个人后共享）。

2. **编译 Resolver**
   ```bash
   cd resolver && cargo build --release
   ```
   产物：`resolver/target/release/blingsec-resolver`（Windows 下为 `blingsec-resolver.exe`）。

---

## 二、配置 OpenClaw

### 2.0 什么情况下要配 Resolver（必读）

| 场景 | 要不要配 Resolver？ | 推荐做法 |
|------|---------------------|----------|
| **密码 / 表单登录**（OpenClaw 要把用户名、密码**填进网页登录框**） | **要** | 必须配 Resolver（exec）或使用 MCP 工具 `get_credential`。因为填表动作必须由 OpenClaw 执行，它**必须能拿到**用户名和密码；通过 Resolver 按需从 Vault 取回，而不是写死在配置文件里。 |
| **API Key / 模型调用**（调用 OpenAI、其他 API，只需在请求头里带 Bearer 等） | **不要** | 用**路径代理**：把模型的 baseUrl 设为 `http(s)://<daemon>/proxy/<Provider名>`，**不要**为 apiKey 配置 exec/Resolver。请求由 Daemon 注入凭证后转发，密钥**不会**进入 OpenClaw。 |

**一句话**：只有当你需要 **网页登录填表**（用户名+密码）时才配 Resolver；**纯 API/模型密钥**请用代理或 MCP `execute`，不要用 Resolver 拉 API Key。

下面 2.1～2.4 是「需要 Resolver 时」的具体配置（exec + 本地/团队模式）；若你只用代理、不填表，可跳到 [第六节](#六不让-openclaw-拿到密钥代理--mcp) 配置路径代理。

---

OpenClaw 通过 **exec** 方式调用 `blingsec-resolver`，由 Resolver 向 Daemon 拉取凭证并返回 JSON。

### 2.1 配置文件位置

- 配置文件一般为：**`~/.openclaw/openclaw.json`**（或 OpenClaw 文档指定的路径）。
- 将下面其中一种配置合并进你的 `openclaw.json`。

### 2.2 本地模式（本机 Daemon）

本机已运行 Daemon、Vault 已解锁时使用：

```json
{
  "secrets": {
    "providers": {
      "blingsec": {
        "source": "exec",
        "command": "C:\\path\\to\\blingsec-resolver.exe",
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
        "username": { "source": "exec", "provider": "blingsec", "id": "github/username" },
        "password": { "source": "exec", "provider": "blingsec", "id": "github/password" }
      }
    }
  }
}
```

- 将 `command` 换成你本机 **Resolver 可执行文件的绝对路径**（Windows 用 `\\` 或 `/`）。
- `id` 使用你在 Blingsec 里创建的 **Provider 名称**；用户名/密码类用 **`Provider名/username`**、**`Provider名/password`**（推荐用 `/`，符合 OpenClaw 规范；`#` 也兼容）。
- 上面示例里同时写了 `openai`（API Key）和 `github`（用户名/密码）。**仅当需要网页登录填表时**保留 username/password 的 id 即可；**API Key 强烈建议用第六节的路径代理**，不要通过 Resolver 拉取。
- **自动解锁**：若已在设置中绑定自动解锁 Token，Vault 锁定时可在 command 中加 `--unlock-token <Token>`，或设置环境变量 `BLINGSEC_UNLOCK_TOKEN`，Resolver 会传给 Daemon 用于自动解锁后再返回凭证。

### 2.3 团队模式（远程 Daemon + Token）

连接远程 Blingsec 服务、使用 API Token 时：

```json
{
  "secrets": {
    "providers": {
      "blingsec": {
        "source": "exec",
        "command": "C:\\path\\to\\blingsec-resolver.exe --daemon-url https://vault.company.com:50001 --token YOUR_API_TOKEN",
        "jsonOnly": true,
        "timeout": 30000
      }
    }
  },
  "models": {
    "providers": {
      "openai": {
        "apiKey": { "source": "exec", "provider": "blingsec", "id": "openai" }
      }
    }
  }
}
```

- `--daemon-url`：Blingsec Daemon 的地址（HTTPS 或 HTTP，含端口，例如 `https://vault.company.com:50001`）。
- `--token`：在 Blingsec 前端「设置 → API Token 管理」中生成的 **API Token**（不要泄露）。
- 也可用环境变量：`BLINGSEC_DAEMON_URL`、`BLINGSEC_TOKEN`，并在 `command` 里只写 `blingsec-resolver`，由 OpenClaw 的 `passEnv` 传入（若支持）。
- 上面示例中的 `openai` 仅为示意；**团队模式下 API Key 同样建议用路径代理**（第六节），Resolver 主要用来取**密码/表单登录**用的用户名和密码。
- **自动解锁**：同本地模式，可加 `--unlock-token <Token>` 或 `BLINGSEC_UNLOCK_TOKEN`，Vault 已锁时 Daemon 会先自动解锁再返回凭证。
- **共有仓库**：若服务器已启用共有仓库（共享库），你的 Provider 列表会包含「个人 + 团队」凭证，获取时个人优先；无需改 OpenClaw/Resolver 配置。

### 2.4 团队场景集成步骤（小结）

| 角色 | 步骤 |
|------|------|
| 管理员 | 部署 Blingsec Server（`VAULT_MODE=server`）；（可选）初始化共享库并设置共享库主密码。 |
| 成员 | 注册/登录 → 用个人主密码解锁 Vault → 在「设置」中生成 API Token；（可选）绑定自动解锁 Token。 |
| 成员 | 配置 OpenClaw：添加 MCP 服务器 `http(s)://<服务器>:50001/mcp`，请求带 `_token`；模型 baseUrl 设为 `http(s)://<服务器>:50001/proxy/<Provider名>`，并配置请求头 `X-Blingsec-Token`。 |
| 成员 | 配置 Resolver：command 中 `--daemon-url`、`--token`；需要时加 `--unlock-token` 或设 `BLINGSEC_UNLOCK_TOKEN`。 |

---

## 三、凭证 ID 规则（id 怎么写）

| 在 Blingsec 的 Provider 类型 | OpenClaw 中的 id 写法 | 说明 |
|------------------------------|------------------------|------|
| api_key / 单字段凭证         | `Provider名称`         | 如 `openai` → 整段 API Key |
| username_password / basic   | `Provider名称/username`、`Provider名称/password` | 分别取用户名、密码 |

- Provider 名称 = 你在 Blingsec「凭证管理」里创建时填的 **名称**（如 `openai`、`github`）。
- 子字段推荐用 **`/`**（如 `github/username`），与 OpenClaw 规范一致；历史用法 `#` 也支持。

---

## 四、从 Blingsec 前端复制配置（推荐）

1. 登录 Blingsec 前端（本地或团队模式均可）。
2. 打开 **设置** 页。
3. 找到 **「OpenClaw 集成配置」** 卡片。
4. 在 **「Resolver 路径」** 中填你本机的 `blingsec-resolver.exe` 路径。
5. 点击 **「一键复制」**，将生成的 JSON 粘贴到 OpenClaw 的 `openclaw.json` 中（或合并进现有配置）。

前端会根据你当前已添加的 Provider 生成 `models.providers` 示例，只需保证 **Resolver 路径** 和（团队模式）**command 里的 `--daemon-url` 与 `--token`** 正确即可。若已绑定自动解锁 Token，在生成的 command 中可加上 `--unlock-token <Token>`（或通过环境变量 `BLINGSEC_UNLOCK_TOKEN` 传入）。

---

## 五、自测 Resolver

在终端用 stdin 模拟 OpenClaw 请求：

```bash
# 本地模式（Daemon 默认 50001）
echo {"protocolVersion":1,"provider":"blingsec","ids":["openai"]} | blingsec-resolver.exe

# 团队模式
echo {"protocolVersion":1,"provider":"blingsec","ids":["openai"]} | blingsec-resolver.exe --daemon-url https://vault.company.com:50001 --token YOUR_TOKEN
```

- 成功：stdout 会看到 `{"protocolVersion":1,"values":{"openai":"sk-xxx..."},...}`。
- `vault is locked`：需在前端先解锁 Vault；或配置 `--unlock-token <Token>` / 环境变量 `BLINGSEC_UNLOCK_TOKEN`，Daemon 会用该 Token 自动解锁后再返回凭证。
- `provider not found`：在 Blingsec 中创建对应名称的 Provider。
- `Daemon not connected`：检查 Daemon 是否启动、`--daemon-url` 是否正确。

---

## 六、不让 OpenClaw 拿到密钥（代理 + MCP）

推荐让 **API/模型请求** 全部走 Daemon 的**路径代理**或 MCP 工具 `execute`，密钥只存在于 Daemon 内，不进入 OpenClaw。

### 6.0 添加 MCP 服务器（可选）

- 在 OpenClaw 中添加 Blingsec 为 **MCP 服务器**，端点：`http://127.0.0.1:50001/mcp`（本地）或 `http(s)://<服务器>:50001/mcp`（团队）。
- **团队模式**：请求需带 API Token（如 MCP 参数 `_token` 或由 OpenClaw 配置注入）。Vault 已锁时可在工具调用的 `arguments` 中带 **`_unlock_token`**，Daemon 会先自动解锁再执行。
- 之后可将模型的 **baseUrl** 指到代理（见下），无需在 OpenClaw 里配置 apiKey 的 exec；或通过 MCP 工具 `execute(provider, url, method, body)` 发起带凭证的请求。

### 6.1 路径式代理

若希望 **密钥完全不出 Daemon、OpenClaw 进程也看不到**，可以不用 exec 拉取密钥，而是让请求**全部走 Daemon 的路径式代理**，由代理按需注入凭证后转发。

Daemon 提供：

- **`ANY /proxy/<provider_name>/<path>`**  
  例如：`GET http://127.0.0.1:50001/proxy/openai/v1/models`  
  - Daemon 根据 `provider_name`（如 `openai`）在 Vault 里找到该 Provider，用其 **base_url**（如 `https://api.openai.com`）拼出目标 URL：`https://api.openai.com/v1/models`。  
  - 从 Vault 取出该 Provider 的凭证，注入 `Authorization` 等头后转发请求，再把上游响应原样返回。  
  - **密钥只存在于 Daemon 内存，不会出现在 OpenClaw 或 Resolver 的 stdout。**

### 6.2 在 OpenClaw 里怎么配

- **不要**用 exec provider 去拉 API Key（那样 OpenClaw 会从 stdout 拿到密钥）。
- 把该模型/服务的 **API base URL** 指到代理即可（无需在 OpenClaw 里填任何密钥）：

**本地模式：**

- baseUrl 设为：`http://127.0.0.1:50001/proxy/openai`  
  （把 `openai` 换成你在 Blingsec 里创建的 Provider 名称；该 Provider 需配置 **base_url**，如 `https://api.openai.com`。）

**团队模式：**

- baseUrl 同上，但请求需带 **`X-Blingsec-Token: <你的 API Token>`**（与「设置 → API Token 管理」里的一致）。  
- 若 OpenClaw 支持「按模型设置额外请求头」，为该模型加上：  
  `X-Blingsec-Token: <token>`  
  这样 Daemon 能识别用户并用到对应用户（及若启用则**共有仓库**）里的凭证。  
- **Vault 已锁时**：请求头可带 **`X-Blingsec-Unlock-Token: <自动解锁 Token>`**，Daemon 会先校验并自动解锁再转发，无需用户在前端解锁。

请求示例：

- OpenClaw 请求：`POST http://127.0.0.1:50001/proxy/openai/v1/chat/completions`（body 为正常 OpenAI 请求体）。  
- Daemon 用 Provider `openai` 的 base_url 拼出 `https://api.openai.com/v1/chat/completions`，注入密钥后转发；OpenClaw 只会看到代理的请求与响应，**看不到密钥**。

### 6.3 小结

| 方式 | 密钥是否到 OpenClaw | 配置方式 |
|------|----------------------|----------|
| exec provider（Resolver） | 会：Resolver stdout 返回密钥给 OpenClaw | 按第二节配置 exec + id |
| 路径式代理 | 不会：请求经 Daemon 转发，密钥只在 Daemon 内 | baseUrl = `http://127.0.0.1:50001/proxy/<Provider名>`，团队模式加头 `X-Blingsec-Token` |

---

## 七、参考

- **设计与数据流**：[OPENCLAW-DESIGN.md](OPENCLAW-DESIGN.md)  
- **团队版与共有仓库计划**：[PLAN.md](PLAN.md)  
- **协议细节**：`docs/secretref-protocol.md`  
- **Daemon/Resolver 参数与环境变量**：`docs/requirements.md` 第七章、`resolver --help`  
- **MCP 工具与自动解锁**：`docs/mcp-api.md`
