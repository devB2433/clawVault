//! 加密模块

mod aes_gcm;
mod kdf;
mod secure_memory;

pub use aes_gcm::{decrypt, encrypt, DecryptError, EncryptedData, EncryptError};
pub use kdf::{derive_key, KdfError, KdfParams};
pub use secure_memory::SecureMemory;
