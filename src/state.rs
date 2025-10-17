use dashmap::DashMap;
use std::sync::Arc;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone)]
pub enum UserState {
    Idle,
    UserAwaitingApproval { request_id: i64 },
    UserAwaitingPayment { request_id: i64, expires_at: DateTime<Utc> },
    UserUploadingReceipt { request_id: i64 },
}

#[derive(Debug, Clone)]
pub enum AdminState {
    AdminReviewingRequest { request_id: i64, user_id: i64 },
    AdminReviewingReceipt { receipt_id: i64, request_id: i64, user_id: i64 },
}

#[derive(Debug, Clone)]
pub enum AppState {
    User(UserState),
    Admin(AdminState),
}

#[derive(Clone, Default)]
pub struct StateStore {
    inner: Arc<DashMap<i64, AppState>>, // keyed by Telegram user id
}

impl StateStore {
    pub fn set_state(&self, user_id: i64, state: AppState) {
        self.inner.insert(user_id, state);
    }
    pub fn clear_state(&self, user_id: i64) {
        self.inner.remove(&user_id);
    }
    pub fn get_state(&self, user_id: i64) -> Option<AppState> {
        self.inner.get(&user_id).map(|s| s.clone())
    }
}
