# 测试与端口说明

## 端口（均 ≥ 50000）

| 服务       | 端口  | 说明           |
|------------|-------|----------------|
| Frontend   | 50000 | Vite/nginx 入口 |
| Daemon MCP | 50001 | 内网，不对外   |
| Go API     | 50002 | REST API       |

验证端口配置（PowerShell）：

```powershell
.\scripts\test-ports.ps1
```

## Go API 单元测试

```bash
cd api
go test ./internal/daemon/... -v
```

当前覆盖：`SetAPIToken`、`extractText` 解析 MCP 响应。

## Daemon / Resolver Rust 测试

- **Daemon**：`cd daemon && cargo test` — 当前 8 个单元测试（crypto、vault manager 等），全部通过。
- **Resolver**：`cd resolver && cargo test` — 当前无测试用例（0 tests），仅编译通过。

## 集成测试（需本地 Daemon）

1. 启动 Daemon（Local 模式）：  
   `VAULT_MODE=local blingsec-daemon --bind 127.0.0.1 --port 50001`

2. 启动 API：  
   `DAEMON_URL=http://127.0.0.1:50001 ./api/blingsec-api`（监听 50002）

3. 手动验证（PowerShell 示例）：  
   - 健康与就绪：  
     - `GET http://localhost:50002/health` → `{"status":"ok"}`  
     - `GET http://localhost:50002/ready` → `{"status":"ready"}`  
   - Vault 状态（未初始化）：`GET http://localhost:50002/api/vault/status` → `{"initialized":false,"mode":"local","unlocked":false}`  
   - 初始化：`POST http://localhost:50002/api/vault/init`，body: `{"passphrase":"TestPass1234"}`（密码至少 8 位）  
   - 登录：`POST http://localhost:50002/api/auth/login`，body: `{"passphrase":"TestPass1234"}`；响应中含 `token`，后续受保护接口需带 `Authorization: Bearer <token>`  
   - 受保护接口示例：  
     - 列表 Providers：`GET http://localhost:50002/api/providers`，Header: `Authorization: Bearer <登录返回的 token>`  
     - 创建 Provider：`POST http://localhost:50002/api/providers`，Header: `Authorization: Bearer <token>`，body 示例：  
       `{"name":"MyProvider","type":"github","credential":"xxx","base_url":"https://api.github.com","description":"","scope":"personal"}`  
       （`type` 为 `api_key`/`github`/`username_password`/`basic`/`custom` 等；非 custom 需 `base_url`；api_key 类需 `credential`，username_password 需 `username`+`password`）

**Windows 编译**：若出现 `linker link.exe not found`，说明未安装 Visual Studio C++。可改用 GNU 工具链（无需 VS）：

```powershell
rustup default stable-x86_64-pc-windows-gnu
cd daemon && cargo build --release
cd ../resolver && cargo build --release
```

或使用脚本：`.\scripts\build-windows-gnu.ps1`（需先执行上述 `rustup default`）。

Linux/macOS 可直接 `cargo build --release` 与 `cargo test`。
