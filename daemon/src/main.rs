//! Blingsec Vault Daemon
//!
//! 本地凭证管理网关，支持 OpenClaw SecretRef 集成

mod auto_unlock;
mod config;
mod crypto;
mod mcp;
mod proxy;
mod session;
mod state;
mod users;
mod vault;

pub use state::{AppState, VaultMode};

use anyhow::Result;
use clap::Parser;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use config::DaemonConfig;
use crypto::KdfParams;
use vault::VaultManager;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// 配置文件路径
    #[arg(short, long, default_value = "~/.blingsec/daemon.json")]
    config: PathBuf,

    /// 监听端口
    #[arg(short, long, default_value = "50001")]
    port: u16,

    /// 绑定地址
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,

    /// 详细日志
    #[arg(short, long)]
    verbose: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // 初始化日志
    let log_level = if args.verbose { "debug" } else { "info" };
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(log_level))
        .with(tracing_subscriber::fmt::layer())
        .init();

    // 确定运行模式
    let mode = VaultMode::from_env();
    info!("Blingsec Vault Daemon starting... mode={:?}", mode);

    // 加载配置
    let config = config::load(&args.config)?;
    info!("Configuration loaded");

    // 数据目录：VAULT_DATA_DIR 环境变量 > 配置文件 > 默认 ~/.blingsec
    let data_dir_str = std::env::var("VAULT_DATA_DIR")
        .unwrap_or_else(|_| config.paths.vault
            .trim_end_matches("/vault.enc")
            .trim_end_matches("\\vault.enc")
            .to_string());
    let data_dir = PathBuf::from(shellexpand::tilde(&data_dir_str).into_owned());
    std::fs::create_dir_all(&data_dir)?;
    info!("Data directory: {:?}", data_dir);

    let kdf_params = KdfParams {
        memory_cost: config.security.kdf.memory_cost,
        time_cost: config.security.kdf.time_cost,
        parallelism: config.security.kdf.parallelism,
    };

    // 初始化 vault map
    let mut vaults = HashMap::new();

    match mode {
        VaultMode::Local => {
            // local 模式：直接加载 vault.enc（如存在）
            let vault_path = data_dir.join("vault.enc");
            if vault_path.exists() {
                info!("Found existing vault at {:?}", vault_path);
                vaults.insert(
                    AppState::LOCAL_KEY.to_string(),
                    VaultManager::new(vault_path, kdf_params),
                );
            } else {
                info!("No existing vault found");
            }
        }
        VaultMode::Server => {
            // server 模式：扫描已有用户目录 + 团队公用 _shared
            info!("Server mode: scanning user vault directories");
            if let Ok(entries) = std::fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let vault_path = entry.path().join("vault.enc");
                        if vault_path.exists() {
                            info!("Found vault for: {}", name);
                            vaults.insert(
                                name,
                                VaultManager::new(vault_path, kdf_params.clone()),
                            );
                        }
                    }
                }
            }
            // 团队公用 vault：_shared/vault.enc
            let shared_path = data_dir.join(AppState::SHARED_KEY).join("vault.enc");
            if shared_path.exists() {
                info!("Found shared vault");
                vaults.insert(
                    AppState::SHARED_KEY.to_string(),
                    VaultManager::new(shared_path, kdf_params.clone()),
                );
            }
        }
    }

    // 初始化用户数据库（server 模式）；若无用户则创建默认管理员
    if mode.is_server() {
        users::init_db(&data_dir)?;
        users::ensure_default_admin(&data_dir)?;
        info!("User database initialized");
    }

    // 创建应用状态
    let state = Arc::new(AppState {
        config,
        vaults: Arc::new(RwLock::new(vaults)),
        mode,
        data_dir,
    });

    // 启动 MCP 服务器
    let addr: SocketAddr = format!("{}:{}", args.bind, args.port).parse()?;
    info!("Starting MCP server on {}", addr);

    mcp::start_server(addr, state).await;

    info!("Daemon initialized successfully");

    // 保持运行
    tokio::signal::ctrl_c().await?;
    info!("Shutting down...");

    Ok(())
}
