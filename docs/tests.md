# Blingsec Vault — 测试用例说明

本文档列出 Daemon 及相关组件的单元/集成测试用例，便于验收与回归。

---

## 一、运行方式

```bash
# Daemon 全部测试
cd blingsec-vault/daemon && cargo test

# 仅自动解锁相关
cargo test auto_unlock

# 仅 Vault manager 相关
cargo test vault::manager
```

---

## 二、Vault Manager（vault/manager.rs）

| 用例 | 说明 | 验收点 |
|------|------|--------|
| `test_init_and_unseal` | 初始化保险库并用主密码解封 | init 成功；unseal 后 `is_unsealed()` 为 true；可 `load_decrypted()`。 |
| `test_save_and_load` | 解封后保存并重新加载 | 写入的 credential 经 seal → 重新 load → unseal 后可读。 |
| `test_unseal_with_derived_key` | 用派生密钥解封（自动解锁用） | 先 unseal 取 `derived_key` → seal → `unseal_with_derived_key(derived_key)` 成功；`load_decrypted()` 正常。 |
| `test_unseal_with_derived_key_wrong_key_fails` | 错误派生密钥解封应失败 | 错误 key 调用 `unseal_with_derived_key` 返回 `Err`，且 **未** 设置 `derived_key`（`is_unsealed()` 仍为 false）。 |

---

## 三、自动解锁（auto_unlock.rs）

前提：测试使用临时目录与 Local 模式、单 vault_key `_local`，先 init + unseal 再执行各用例。

| 用例 | 说明 | 验收点 |
|------|------|--------|
| `test_bind_token_too_short` | 绑定 token 长度校验 | token 不足 8 位时 `bind_auto_unlock_token` 返回错误。 |
| `test_bind_token_vault_not_found` | 不存在的 vault 绑定 | 对不存在的 `vault_key` 绑定返回“vault not found”类错误。 |
| `test_bind_and_unlock_with_token` | 绑定后可用 token 解封 | bind(token) → seal → `try_unlock_with_token(token)` 成功，vault 解封。 |
| `test_unlock_wrong_token_fails` | 错误 token 不能解封 | 绑定后使用错误 token 调用 `try_unlock_with_token` 得到 “Invalid auto-unlock token”。 |
| `test_unlock_without_bind_fails` | 未配置自动解锁 | 未 bind 时 `try_unlock_with_token` 得到 “Auto-unlock not configured”。 |
| `test_rotate_token_old_invalid` | 轮换后旧 token 失效 | bind → rotate(新 token) → 旧 token 解封失败，新 token 解封成功。 |
| `test_rotate_token_too_short` | 轮换时新 token 长度校验 | 新 token 不足 8 位时 `rotate_auto_unlock_token` 返回错误。 |
| `test_revoke_auto_unlock` | 撤销自动解锁 | `revoke_auto_unlock` 后 `has_auto_unlock` 为 false，再次 `try_unlock_with_token` 报 “Auto-unlock not configured”。 |
| `test_bind_when_vault_locked_fails` | 已锁时不能绑定 | Vault 处于已锁状态时 `bind_auto_unlock_token` 返回“需先解锁”类错误。 |
| `test_auto_unlock_store_roundtrip` | 存储格式可读且一致 | bind 后读取存储 JSON，反序列化为 `AutoUnlockStore`，校验 `token_hash_hex`、`salt_base64` 等字段存在且格式正确。 |

---

## 四、加密与 KDF（crypto/）

| 模块 | 用例 | 说明 |
|------|------|------|
| kdf | `test_derive_key` | 相同参数派生得到相同 key。 |
| kdf | `test_different_passphrase` | 不同 passphrase 得到不同 key。 |
| aes_gcm | `test_encrypt_decrypt` | 加密后解密得到原文。 |
| aes_gcm | `test_different_nonce` | 相同 key、不同 nonce 得到不同密文。 |
| secure_memory | `test_secure_memory` | 写入后读出一致；`zeroize` 后不可读。 |
| secure_memory | `test_zeroize` | 清零后内存被覆盖。 |

---

## 五、覆盖范围小结

- **自动解锁（思路 B）**：绑定、解封、错误 token、未配置、轮换、撤销、已锁时禁止绑定、存储格式。
- **Vault 解封**：主密码解封、派生 key 解封、错误 key 不解封且不改变状态。
- **加密与安全**：KDF、AES-GCM、安全内存与清零。

---

## 六、未覆盖与后续可补充

- **MCP 层**：`ensure_auto_unlock_if_locked` 在“已锁且无 `_unlock_token`”时返回错误的路径，目前通过 daemon 内 `try_unlock_with_token` 的单元测试间接覆盖；可选增加 MCP 调用层测试或 E2E。
- **HTTP 代理**：请求头 `X-Blingsec-Unlock-Token` 触发自动解锁，建议后续增加集成测试（启动 daemon + 发 HTTP 请求）。
- **Resolver**：`_unlock_token` 经 MCP arguments 传入 daemon 的流程，建议 E2E（Resolver + Daemon 同时运行）或契约测试。
- **API + 前端**：绑定/轮换/撤销 Token 的 UI（impl-6）完成后，可补充 API 与前端 E2E。

以上用例在 `cargo test` 下全部通过即视为当前自动解锁与 Vault 行为验收通过。
