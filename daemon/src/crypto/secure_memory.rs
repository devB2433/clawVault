//! 安全内存管理

use std::ptr;
use thiserror::Error;

#[cfg(unix)]
use libc::{mlock, munlock};

/// 内存错误
#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("Memory lock failed")]
    LockFailed,
    #[error("Memory unlock failed")]
    UnlockFailed,
}

/// 安全内存容器
///
/// 自动锁定内存防止交换到磁盘，并在销毁时安全清零
pub struct SecureMemory {
    data: Vec<u8>,
    locked: bool,
}

impl SecureMemory {
    /// 创建安全内存
    pub fn new(data: Vec<u8>) -> Result<Self, MemoryError> {
        let mut mem = Self {
            data,
            locked: false,
        };
        mem.lock()?;
        Ok(mem)
    }

    /// 从切片创建
    pub fn from_slice(slice: &[u8]) -> Result<Self, MemoryError> {
        Self::new(slice.to_vec())
    }

    /// 锁定内存
    #[cfg(unix)]
    fn lock(&mut self) -> Result<(), MemoryError> {
        let ptr = self.data.as_ptr() as *const libc::c_void;
        let len = self.data.len();

        if unsafe { mlock(ptr, len) } == 0 {
            self.locked = true;
            Ok(())
        } else {
            Err(MemoryError::LockFailed)
        }
    }

    /// 锁定内存 (Windows 暂不支持)
    #[cfg(windows)]
    fn lock(&mut self) -> Result<(), MemoryError> {
        // Windows 下暂时跳过内存锁定
        self.locked = false;
        Ok(())
    }

    /// 解锁内存
    #[cfg(unix)]
    fn unlock(&mut self) -> Result<(), MemoryError> {
        if !self.locked {
            return Ok(());
        }

        let ptr = self.data.as_ptr() as *const libc::c_void;
        let len = self.data.len();

        if unsafe { munlock(ptr, len) } == 0 {
            self.locked = false;
            Ok(())
        } else {
            Err(MemoryError::UnlockFailed)
        }
    }

    /// 解锁内存 (Windows)
    #[cfg(windows)]
    fn unlock(&mut self) -> Result<(), MemoryError> {
        self.locked = false;
        Ok(())
    }

    /// 安全清零
    pub fn zeroize(&mut self) {
        for byte in self.data.iter_mut() {
            // 使用 volatile write 防止编译器优化
            unsafe { ptr::write_volatile(byte, 0) }
        }
        // 内存屏障
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
    }

    /// 获取数据引用
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    /// 获取数据长度
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl Drop for SecureMemory {
    fn drop(&mut self) {
        self.zeroize();
        let _ = self.unlock();
    }
}

impl std::fmt::Debug for SecureMemory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecureMemory")
            .field("len", &self.data.len())
            .field("locked", &self.locked)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_secure_memory() {
        let data = vec![1, 2, 3, 4, 5];
        let mem = SecureMemory::new(data.clone()).unwrap();

        assert_eq!(mem.as_slice(), data.as_slice());
        assert_eq!(mem.len(), 5);
    }

    #[test]
    fn test_zeroize() {
        let data = vec![0xFF; 100];
        let mut mem = SecureMemory::new(data).unwrap();

        mem.zeroize();

        // 所有字节应该为零
        for byte in mem.as_slice() {
            assert_eq!(*byte, 0);
        }
    }
}
