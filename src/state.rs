use crate::config::{read_json_value, AppPaths, ADMIN_IDLE_TIMEOUT_SECS};
use chrono::Utc;
use reqwest::Client;
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::{Mutex, RwLock};

#[derive(Debug, Clone)]
pub struct SessionData {
    pub admin_user: String,
    pub csrf_token: String,
    pub login_time: i64,
    pub last_activity: i64,
}

#[derive(Clone)]
pub struct AppState {
    pub paths: AppPaths,
    pub psda_data: Arc<RwLock<Value>>,
    pub sessions: Arc<RwLock<HashMap<String, SessionData>>>,
    pub http_client: Client,
    pub file_lock: Arc<Mutex<()>>,
    pub tma_sync_lock: Arc<Mutex<()>>,
}

impl AppState {
    pub fn new(paths: AppPaths) -> Self {
        let initial_data = read_json_value(&paths.data_file, json!({}));
        let http_client = Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent("PSDA-CILCIS-Rust/2.0")
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            paths,
            psda_data: Arc::new(RwLock::new(initial_data)),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            http_client,
            file_lock: Arc::new(Mutex::new(())),
            tma_sync_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn get_valid_session(&self, session_id: &str) -> Option<SessionData> {
        let now = Utc::now().timestamp();
        let mut sessions = self.sessions.write().await;
        if let Some(sess) = sessions.get_mut(session_id) {
            if now - sess.last_activity <= ADMIN_IDLE_TIMEOUT_SECS {
                sess.last_activity = now;
                return Some(sess.clone());
            } else {
                sessions.remove(session_id);
            }
        }
        None
    }
}
