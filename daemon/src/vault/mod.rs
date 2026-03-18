//! 保险库模块

mod format;
mod manager;
mod storage;

pub use format::{CredentialData, Provider, ProviderMetadata, ProviderType, Vault};
pub use manager::VaultManager;
