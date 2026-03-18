//! 用户存储（redb 纯 Rust 嵌入式数据库）

use anyhow::{anyhow, Result};
use redb::{Database, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};
use std::path::Path;

// ─── 表定义 ───────────────────────────────────────────────────────────────────
/// users 表：key = username, value = JSON(UserRecord)
const USERS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("users");
/// api_tokens 表：key = token_id, value = JSON(ApiToken)
const TOKENS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("api_tokens");
/// token_hash_index 表：key = token_hash, value = token_id（快速查找）
const TOKEN_HASH_INDEX: TableDefinition<&str, &str> = TableDefinition::new("token_hash_index");

// ─── 数据结构 ─────────────────────────────────────────────────────────────────

/// 用户记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub username: String,
    pub password_hash: String,
    pub created_at: String,
    pub vault_path: String,
    /// 是否管理员（仅 server 模式；管理员可配置团队库、提升其他用户为管理员）
    #[serde(default)]
    pub is_admin: bool,
}

/// API Token 记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiToken {
    pub id: String,
    pub username: String,
    pub token_hash: String,
    pub name: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

// ─── UserStore ────────────────────────────────────────────────────────────────

/// 用户存储
pub struct UserStore {
    db: Database,
}

impl UserStore {
    /// 打开数据库（如不存在则创建）
    pub fn open(path: &Path) -> Result<Self> {
        let db = Database::create(path)
            .map_err(|e| anyhow!("Failed to open user database: {}", e))?;
        Ok(Self { db })
    }

    /// 初始化 schema（建表）
    pub fn init_schema(&self) -> Result<()> {
        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("Failed to begin write transaction: {}", e))?;
        {
            write_txn.open_table(USERS_TABLE)
                .map_err(|e| anyhow!("Failed to create users table: {}", e))?;
            write_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Failed to create api_tokens table: {}", e))?;
            write_txn.open_table(TOKEN_HASH_INDEX)
                .map_err(|e| anyhow!("Failed to create token_hash_index table: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Failed to commit schema init: {}", e))?;
        Ok(())
    }

    // ─── 用户管理 ──────────────────────────────────────────────────────────────

    /// 注册用户（普通用户，非管理员）
    pub fn register_user(&self, username: &str, password: &str, vault_path: &str) -> Result<()> {
        self.register_user_with_role(username, password, vault_path, false)
    }

    /// 创建默认管理员（仅部署时在无用户时调用一次；测试用硬编码账号）
    pub fn create_default_admin(&self, username: &str, password: &str, vault_path: &str) -> Result<()> {
        self.register_user_with_role(username, password, vault_path, true)
    }

    fn register_user_with_role(
        &self,
        username: &str,
        password: &str,
        vault_path: &str,
        is_admin: bool,
    ) -> Result<()> {
        let password_hash = hash_password(password)?;
        let now = chrono::Utc::now().to_rfc3339();
        let record = UserRecord {
            username: username.to_string(),
            password_hash,
            created_at: now,
            vault_path: vault_path.to_string(),
            is_admin,
        };
        let json = serde_json::to_string(&record)?;

        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("DB write error: {}", e))?;
        {
            let mut table = write_txn.open_table(USERS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            table.insert(username, json.as_str())
                .map_err(|e| anyhow!("Insert error: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Commit error: {}", e))?;
        Ok(())
    }

    /// 用户总数
    pub fn user_count(&self) -> Result<usize> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        let n = table.len().map_err(|e| anyhow!("Table len error: {}", e))?;
        Ok(n as usize)
    }

    /// 列出所有用户（仅 username 与 is_admin，供管理员查看）
    pub fn list_users(&self) -> Result<Vec<(String, bool)>> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        let mut out = Vec::new();
        for entry in table.iter().map_err(|e| anyhow!("Iter error: {}", e))? {
            let (_, value) = entry.map_err(|e| anyhow!("Entry error: {}", e))?;
            let record: UserRecord = serde_json::from_str(value.value())?;
            out.push((record.username, record.is_admin));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    /// 是否为管理员
    pub fn is_admin(&self, username: &str) -> Result<bool> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        match table.get(username).map_err(|e| anyhow!("Get error: {}", e))? {
            Some(guard) => {
                let record: UserRecord = serde_json::from_str(guard.value())?;
                Ok(record.is_admin)
            }
            None => Ok(false),
        }
    }

    /// 设置管理员（仅管理员可调；由调用方校验权限）
    pub fn set_admin(&self, username: &str, is_admin: bool) -> Result<bool> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        let current_json = match table.get(username).map_err(|e| anyhow!("Get error: {}", e))? {
            Some(guard) => guard.value().to_string(),
            None => return Ok(false),
        };
        drop(read_txn);

        let mut record: UserRecord = serde_json::from_str(&current_json)?;
        record.is_admin = is_admin;
        let json = serde_json::to_string(&record)?;

        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("DB write error: {}", e))?;
        {
            let mut tbl = write_txn.open_table(USERS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            tbl.insert(username, json.as_str())
                .map_err(|e| anyhow!("Insert error: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Commit error: {}", e))?;
        Ok(true)
    }

    /// 验证用户密码，返回用户记录
    pub fn verify_user(&self, username: &str, password: &str) -> Result<Option<UserRecord>> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        match table.get(username).map_err(|e| anyhow!("Get error: {}", e))? {
            Some(guard) => {
                let record: UserRecord = serde_json::from_str(guard.value())?;
                if verify_password(password, &record.password_hash)? {
                    Ok(Some(record))
                } else {
                    Ok(None)
                }
            }
            None => Ok(None),
        }
    }

    /// 检查用户是否存在
    pub fn user_exists(&self, username: &str) -> Result<bool> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(USERS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        Ok(table.get(username).map_err(|e| anyhow!("Get error: {}", e))?.is_some())
    }

    // ─── API Token 管理 ────────────────────────────────────────────────────────

    /// 创建 API Token，返回 (token_id, raw_token)（明文 token 只返回一次）
    pub fn create_token(&self, username: &str, name: &str) -> Result<(String, String)> {
        let token_id = uuid_v4();
        let raw_token = generate_token();
        let token_hash = sha256_hex(&raw_token);
        let now = chrono::Utc::now().to_rfc3339();

        let record = ApiToken {
            id: token_id.clone(),
            username: username.to_string(),
            token_hash: token_hash.clone(),
            name: name.to_string(),
            created_at: now,
            last_used_at: None,
        };
        let json = serde_json::to_string(&record)?;

        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("DB write error: {}", e))?;
        {
            let mut tokens = write_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            tokens.insert(token_id.as_str(), json.as_str())
                .map_err(|e| anyhow!("Insert error: {}", e))?;

            let mut hash_index = write_txn.open_table(TOKEN_HASH_INDEX)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            hash_index.insert(token_hash.as_str(), token_id.as_str())
                .map_err(|e| anyhow!("Insert error: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Commit error: {}", e))?;

        Ok((token_id, raw_token))
    }

    /// 通过 token 查找用户（认证用）
    pub fn find_user_by_token(&self, raw_token: &str) -> Result<Option<String>> {
        let token_hash = sha256_hex(raw_token);

        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let hash_index = read_txn.open_table(TOKEN_HASH_INDEX)
            .map_err(|e| anyhow!("Table error: {}", e))?;

        let token_id = match hash_index.get(token_hash.as_str())
            .map_err(|e| anyhow!("Get error: {}", e))?
        {
            Some(guard) => guard.value().to_string(),
            None => return Ok(None),
        };

        let tokens_table = read_txn.open_table(TOKENS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;
        let username = match tokens_table.get(token_id.as_str())
            .map_err(|e| anyhow!("Get error: {}", e))?
        {
            Some(guard) => {
                let record: ApiToken = serde_json::from_str(guard.value())?;
                record.username
            }
            None => return Ok(None),
        };
        drop(read_txn);

        // 更新 last_used_at
        self.update_token_last_used(&token_id)?;

        Ok(Some(username))
    }

    /// 列出用户的所有 Token（不含明文 hash）
    pub fn list_tokens(&self, username: &str) -> Result<Vec<ApiToken>> {
        let read_txn = self.db.begin_read()
            .map_err(|e| anyhow!("DB read error: {}", e))?;
        let table = read_txn.open_table(TOKENS_TABLE)
            .map_err(|e| anyhow!("Table error: {}", e))?;

        let mut result = Vec::new();
        for entry in table.iter().map_err(|e| anyhow!("Iter error: {}", e))? {
            let (_, value) = entry.map_err(|e| anyhow!("Entry error: {}", e))?;
            let token: ApiToken = serde_json::from_str(value.value())?;
            if token.username == username {
                result.push(token);
            }
        }
        // 按创建时间降序
        result.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(result)
    }

    /// 撤销 Token
    pub fn revoke_token(&self, username: &str, token_id: &str) -> Result<bool> {
        // 先读取确认属于该用户
        let token_hash = {
            let read_txn = self.db.begin_read()
                .map_err(|e| anyhow!("DB read error: {}", e))?;
            let table = read_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            match table.get(token_id).map_err(|e| anyhow!("Get error: {}", e))? {
                Some(guard) => {
                    let token: ApiToken = serde_json::from_str(guard.value())?;
                    if token.username != username {
                        return Ok(false);
                    }
                    token.token_hash
                }
                None => return Ok(false),
            }
        };

        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("DB write error: {}", e))?;
        {
            let mut tokens = write_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            tokens.remove(token_id)
                .map_err(|e| anyhow!("Remove error: {}", e))?;

            let mut hash_index = write_txn.open_table(TOKEN_HASH_INDEX)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            hash_index.remove(token_hash.as_str())
                .map_err(|e| anyhow!("Remove error: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Commit error: {}", e))?;
        Ok(true)
    }

    // ─── 内部 ──────────────────────────────────────────────────────────────────

    fn update_token_last_used(&self, token_id: &str) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();

        // 先读取当前记录
        let current_json = {
            let read_txn = self.db.begin_read()
                .map_err(|e| anyhow!("DB read error: {}", e))?;
            let table = read_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            match table.get(token_id).map_err(|e| anyhow!("Get error: {}", e))? {
                Some(guard) => guard.value().to_string(),
                None => return Ok(()),
            }
            // read_txn and guard dropped here
        };

        // 再写入更新后的记录
        let mut record: ApiToken = serde_json::from_str(&current_json)?;
        record.last_used_at = Some(now);
        let json = serde_json::to_string(&record)?;

        let write_txn = self.db.begin_write()
            .map_err(|e| anyhow!("DB write error: {}", e))?;
        {
            let mut table = write_txn.open_table(TOKENS_TABLE)
                .map_err(|e| anyhow!("Table error: {}", e))?;
            table.insert(token_id, json.as_str())
                .map_err(|e| anyhow!("Insert error: {}", e))?;
        }
        write_txn.commit()
            .map_err(|e| anyhow!("Commit error: {}", e))?;
        Ok(())
    }
}

// ─── 内部辅助函数 ──────────────────────────────────────────────────────────────

fn hash_password(password: &str) -> Result<String> {
    use argon2::{Argon2, PasswordHasher};
    use argon2::password_hash::{SaltString, rand_core::OsRng};
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2.hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow!("Password hash failed: {}", e))?;
    Ok(hash.to_string())
}

fn verify_password(password: &str, hash: &str) -> Result<bool> {
    use argon2::{Argon2, PasswordVerifier};
    use argon2::password_hash::PasswordHash;
    let parsed = PasswordHash::new(hash)
        .map_err(|e| anyhow!("Invalid hash: {}", e))?;
    Ok(Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

fn sha256_hex(input: &str) -> String {
    use std::fmt::Write;
    let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
    sha2::Digest::update(&mut hasher, input.as_bytes());
    let result = sha2::Digest::finalize(hasher);
    let mut s = String::with_capacity(64);
    for byte in result {
        write!(s, "{:02x}", byte).unwrap();
    }
    s
}

fn generate_token() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let bytes: Vec<u8> = (0..32).map(|_| rng.gen()).collect();
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, &bytes)
}

fn uuid_v4() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let mut bytes = [0u8; 16];
    rng.fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        u32::from_be_bytes(bytes[0..4].try_into().unwrap()),
        u16::from_be_bytes(bytes[4..6].try_into().unwrap()),
        u16::from_be_bytes(bytes[6..8].try_into().unwrap()),
        u16::from_be_bytes(bytes[8..10].try_into().unwrap()),
        {
            let mut n: u64 = 0;
            for b in &bytes[10..16] { n = (n << 8) | *b as u64; }
            n
        }
    )
}
