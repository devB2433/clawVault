//! 用户账户系统（仅 server 模式）

pub mod store;

use std::path::Path;
pub use store::{UserStore, UserRecord};

/// 默认管理员账号（部署时若无用户则自动创建，测试用硬编码）
const DEFAULT_ADMIN_USERNAME: &str = "root";
const DEFAULT_ADMIN_PASSWORD: &str = "root";

/// 初始化用户数据库
pub fn init_db(data_dir: &Path) -> anyhow::Result<()> {
    let db_path = data_dir.join("users.db");
    let store = UserStore::open(&db_path)?;
    store.init_schema()?;
    Ok(())
}

/// 若不存在 root 用户，则创建默认管理员 root/root（每次启动检查，保证 root 始终可用）
pub fn ensure_default_admin(data_dir: &Path) -> anyhow::Result<()> {
    let db_path = data_dir.join("users.db");
    let store = UserStore::open(&db_path)?;
    if store.user_exists(DEFAULT_ADMIN_USERNAME)? {
        return Ok(());
    }
    let admin_dir = data_dir.join(DEFAULT_ADMIN_USERNAME);
    std::fs::create_dir_all(&admin_dir)?;
    let vault_path = admin_dir.join("vault.enc");
    store.create_default_admin(
        DEFAULT_ADMIN_USERNAME,
        DEFAULT_ADMIN_PASSWORD,
        vault_path.to_string_lossy().as_ref(),
    )?;
    tracing::info!(
        "Default admin user created: username={}, password={} (change after first login)",
        DEFAULT_ADMIN_USERNAME,
        DEFAULT_ADMIN_PASSWORD
    );
    Ok(())
}

/// 获取全局用户数据库路径（运行时从 AppState.data_dir 派生）
pub fn db_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("users.db")
}
