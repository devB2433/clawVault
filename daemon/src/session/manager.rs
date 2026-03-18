//! 会话管理器

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

use super::state::SessionState;

/// 会话管理器
pub struct SessionManager {
    sessions: Arc<RwLock<HashMap<String, SessionEntry>>>,
    timeout: Duration,
}

struct SessionEntry {
    state: SessionState,
    last_activity: Instant,
}

impl SessionManager {
    pub fn new(timeout: Duration) -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            timeout,
        }
    }

    /// 创建新会话
    pub async fn create(&self, session_id: String) {
        let mut sessions = self.sessions.write().await;
        sessions.insert(
            session_id.clone(),
            SessionEntry {
                state: SessionState::Unlocked,
                last_activity: Instant::now(),
            },
        );
    }

    /// 获取会话状态
    pub async fn get_state(&self, session_id: &str) -> Option<SessionState> {
        let sessions = self.sessions.read().await;
        sessions.get(session_id).map(|e| e.state.clone())
    }

    /// 更新会话状态
    pub async fn set_state(&self, session_id: &str, state: SessionState) {
        let mut sessions = self.sessions.write().await;
        if let Some(entry) = sessions.get_mut(session_id) {
            entry.state = state;
            entry.last_activity = Instant::now();
        }
    }

    /// 检查并清理过期会话
    pub async fn cleanup_expired(&self) {
        let mut sessions = self.sessions.write().await;
        let now = Instant::now();
        sessions.retain(|_, entry| {
            now.duration_since(entry.last_activity) < self.timeout
        });
    }
}
