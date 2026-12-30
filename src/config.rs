use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use chrono_tz::Asia::Jakarta;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub const ADMIN_IDLE_TIMEOUT_SECS: i64 = 7200; // 2 jam
pub const DEFAULT_ADMIN_USER: &str = "admin";
pub const DEFAULT_ADMIN_PASS_HASH: &str =
    "$2y$10$6ybHTQ5ysRZx9I2mEroqlejNVMH7u5OuYZ1BXIfWCFHYntkpWG11y";
pub const ADMIN_NOTIFY_EMAIL: &str = "dissda@jabarprov.go.id";

#[derive(Clone)]
pub struct AppPaths {
    pub base: PathBuf,
    pub data_dir: PathBuf,
    pub uploads_dir: PathBuf,
    pub uploads_img_dir: PathBuf,
    pub data_file: PathBuf,
    pub pengaduan_file: PathBuf,
    pub notif_log_file: PathBuf,
    pub notif_config_file: PathBuf,
    pub admin_auth_file: PathBuf,
    pub login_attempts_file: PathBuf,
    pub submission_attempts_file: PathBuf,
}

impl AppPaths {
    pub fn from_current_dir() -> Self {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let data_dir = base.join("data");
        let uploads_dir = base.join("uploads");
        let uploads_img_dir = uploads_dir.join("images");

        for dir in [&data_dir, &uploads_dir, &uploads_img_dir] {
            let _ = fs::create_dir_all(dir);
        }

        Self {
            data_file: data_dir.join("psda_data.json"),
            pengaduan_file: data_dir.join("pengaduan.json"),
            notif_log_file: data_dir.join("notifikasi_log.json"),
            notif_config_file: data_dir.join("notifikasi_config.json"),
            admin_auth_file: data_dir.join("admin_auth.json"),
            login_attempts_file: data_dir.join("login_attempts.json"),
            submission_attempts_file: data_dir.join("submission_attempts.json"),
            base,
            data_dir,
            uploads_dir,
            uploads_img_dir,
        }
    }
}

pub fn now_wib() -> DateTime<chrono_tz::Tz> {
    Utc::now().with_timezone(&Jakarta)
}

pub fn now_wib_formatted() -> String {
    now_wib().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn now_wib_iso() -> String {
    now_wib().to_rfc3339()
}

pub fn json_response(status: &str, message: &str, data: Option<Value>, code: StatusCode) -> Response {
    let body = json!({
        "status": status,
        "message": message,
        "data": data,
        "timestamp": now_wib_formatted(),
    });
    (code, Json(body)).into_response()
}

pub fn read_json_value(path: &Path, fallback: Value) -> Value {
    let Ok(mut content) = fs::read_to_string(path) else {
        return fallback;
    };
    if content.starts_with('\u{FEFF}') {
        content = content.trim_start_matches('\u{FEFF}').to_string();
    }
    serde_json::from_str(&content).unwrap_or(fallback)
}

pub fn write_json_value(path: &Path, data: &Value) -> bool {
    let Ok(json_str) = serde_json::to_string_pretty(data) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    let tmp_name = format!(
        ".tmp_{}_{}.json",
        std::process::id(),
        rand::random::<u32>()
    );
    let tmp_path = parent.join(tmp_name);
    if fs::write(&tmp_path, &json_str).is_ok() {
        if fs::rename(&tmp_path, path).is_ok() {
            return true;
        }
        // On Windows, rename fails if target exists in some cases; fallback to remove + rename or direct write
        let _ = fs::remove_file(path);
        if fs::rename(&tmp_path, path).is_ok() {
            return true;
        }
        let _ = fs::remove_file(&tmp_path);
    }
    fs::write(path, json_str).is_ok()
}

pub fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AttemptRecord {
    count: u32,
    #[serde(rename = "firstAt")]
    first_at: i64,
}

pub struct RateLimitResult {
    pub allowed: bool,
    pub wait_min: i64,
}

pub fn check_and_record_ip_rate_limit(
    file_path: &Path,
    ip: &str,
    max_attempts: u32,
    window_secs: i64,
    record_now: bool,
) -> RateLimitResult {
    let now = Utc::now().timestamp();
    let val = read_json_value(file_path, json!({}));
    let mut map: HashMap<String, AttemptRecord> =
        serde_json::from_value(val).unwrap_or_default();

    // Prune expired entries
    map.retain(|_, v| now - v.first_at < window_secs);

    let entry = map.entry(ip.to_string()).or_insert(AttemptRecord {
        count: 0,
        first_at: now,
    });

    if entry.count >= max_attempts {
        let remaining = (window_secs - (now - entry.first_at)).max(1);
        let wait_min = (remaining + 59) / 60;
        return RateLimitResult {
            allowed: false,
            wait_min,
        };
    }

    if record_now {
        entry.count += 1;
        if let Ok(new_val) = serde_json::to_value(&map) {
            let _ = write_json_value(file_path, &new_val);
        }
    }

    RateLimitResult {
        allowed: true,
        wait_min: 0,
    }
}

pub fn random_hex(bytes: usize) -> String {
    use rand::RngCore;
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn get_service_type_label(tipe: &str) -> &'static str {
    match tipe {
        "narasumber" => "Permohonan Narasumber",
        "pkl" => "Magang / PKL",
        "data" => "Permintaan Data SDA",
        _ => "Pengaduan Masyarakat",
    }
}
