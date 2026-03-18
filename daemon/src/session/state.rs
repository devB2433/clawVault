//! 会话状态

use serde::{Deserialize, Serialize};

/// 会话状态
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SessionState {
    /// 已锁定
    Locked,
    /// 已解锁
    Unlocked,
    /// 已过期
    Expired,
}
