use crate::{
    config::{
        check_and_record_ip_rate_limit, json_response, now_wib_iso, random_hex, read_json_value,
        write_json_value, DEFAULT_ADMIN_PASS_HASH, DEFAULT_ADMIN_USER,
    },
    state::{AppState, SessionData},
};
use axum::{
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use regex::Regex;
use serde_json::{json, Value};
use std::{net::SocketAddr, sync::OnceLock, time::Duration};

const MAX_LOGIN_ATTEMPTS: u32 = 5;
const LOGIN_LOCKOUT_SECS: i64 = 600;
pub const SESSION_COOKIE_NAME: &str = "PSDA_SESSION";

pub struct AdminCredentials {
    pub username: String,
    pub password_hash: String,
    pub is_default_password: bool,
}

pub fn get_admin_credentials(state: &AppState) -> AdminCredentials {
    let env_user = std::env::var("PSDA_ADMIN_USER").ok().filter(|s| !s.trim().is_empty());
    let env_hash = std::env::var("PSDA_ADMIN_PASS_HASH").ok().filter(|s| !s.trim().is_empty());

    let mut username = env_user.clone().unwrap_or_else(|| DEFAULT_ADMIN_USER.to_string());
    let mut password_hash = env_hash.clone().unwrap_or_else(|| DEFAULT_ADMIN_PASS_HASH.to_string());

    if env_user.is_none() && env_hash.is_none() {
        let auth_val = read_json_value(&state.paths.admin_auth_file, json!({}));
        if let Some(u) = auth_val.get("username").and_then(|v| v.as_str()) {
            if !u.trim().is_empty() {
                username = u.to_string();
            }
        }
        if let Some(h) = auth_val.get("passwordHash").and_then(|v| v.as_str()) {
            if !h.trim().is_empty() {
                password_hash = h.to_string();
            }
        }
    }

    let is_default_password =
        password_hash == DEFAULT_ADMIN_PASS_HASH || verify_bcrypt("admin123", &password_hash);

    AdminCredentials {
        username,
        password_hash,
        is_default_password,
    }
}

pub fn verify_bcrypt(password: &str, hash: &str) -> bool {
    if bcrypt::verify(password, hash).unwrap_or(false) {
        return true;
    }
    if let Some(rest) = hash.strip_prefix("$2y$") {
        let normalized = format!("$2b${}", rest);
        return bcrypt::verify(password, &normalized).unwrap_or(false);
    }
    false
}

pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie_header = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

pub fn extract_client_ip(headers: &HeaderMap, addr: Option<SocketAddr>) -> String {
    if let Some(fwd) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = fwd.split(',').next() {
            let ip = first.trim();
            if !ip.is_empty() {
                return ip.to_string();
            }
        }
    }
    addr.map(|a| a.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub async fn get_active_session(state: &AppState, headers: &HeaderMap) -> Option<(String, SessionData)> {
    let sid = extract_cookie(headers, SESSION_COOKIE_NAME)?;
    let sess = state.get_valid_session(&sid).await?;
    Some((sid, sess))
}

pub async fn require_admin(
    state: &AppState,
    headers: &HeaderMap,
    method: &Method,
) -> Result<(String, SessionData), Response> {
    let Some((sid, sess)) = get_active_session(state, headers).await else {
        return Err(json_response(
            "error",
            "Sesi berakhir atau tidak sah. Silakan login kembali.",
            None,
            StatusCode::UNAUTHORIZED,
        ));
    };

    if matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) {
        let provided = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if provided.is_empty() || provided != sess.csrf_token {
            return Err(json_response(
                "error",
                "Token keamanan (CSRF) tidak valid atau kedaluwarsa. Muat ulang halaman admin.",
                None,
                StatusCode::FORBIDDEN,
            ));
        }
    }

    Ok((sid, sess))
}

fn username_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-zA-Z0-9_.-]{3,32}$").expect("valid regex"))
}

fn build_session_cookie(value: &str, max_age_secs: i64) -> HeaderValue {
    let cookie = format!(
        "{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        SESSION_COOKIE_NAME, value, max_age_secs
    );
    HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""))
}

pub async fn auth_handler(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    addr: Option<ConnectInfo<SocketAddr>>,
    body_bytes: axum::body::Bytes,
) -> Response {
    if method == Method::OPTIONS {
        return StatusCode::OK.into_response();
    }

    if method == Method::GET {
        let active = get_active_session(&state, &headers).await;
        let creds = get_admin_credentials(&state);
        return match active {
            Some((_, sess)) => json_response(
                "success",
                "Admin aktif",
                Some(json!({
                    "isLoggedIn": true,
                    "user": sess.admin_user,
                    "csrfToken": sess.csrf_token,
                    "isDefaultPassword": creds.is_default_password,
                })),
                StatusCode::OK,
            ),
            None => json_response(
                "success",
                "Belum login",
                Some(json!({
                    "isLoggedIn": false,
                    "user": Value::Null,
                    "csrfToken": Value::Null,
                    "isDefaultPassword": false,
                })),
                StatusCode::OK,
            ),
        };
    }

    if method != Method::POST {
        return json_response("error", "Metode HTTP tidak didukung", None, StatusCode::METHOD_NOT_ALLOWED);
    }

    let body: Value = serde_json::from_slice(&body_bytes).unwrap_or_else(|_| json!({}));
    let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("login");

    if action == "logout" {
        if let Some((sid, sess)) = get_active_session(&state, &headers).await {
            let provided = headers
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if provided.is_empty() || provided != sess.csrf_token {
                return json_response(
                    "error",
                    "Token keamanan (CSRF) tidak valid.",
                    None,
                    StatusCode::FORBIDDEN,
                );
            }
            state.sessions.write().await.remove(&sid);
        }
        let mut resp = json_response("success", "Logout berhasil", None, StatusCode::OK);
        resp.headers_mut()
            .insert(header::SET_COOKIE, build_session_cookie("", 0));
        return resp;
    }

    if action == "change_password" {
        let (sid, _sess) = match require_admin(&state, &headers, &method).await {
            Ok(ok) => ok,
            Err(err_resp) => return err_resp,
        };

        let creds = get_admin_credentials(&state);
        let current_password = body
            .get("currentPassword")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let new_password = body
            .get("newPassword")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let new_username = body
            .get("newUsername")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| creds.username.clone());

        if !verify_bcrypt(current_password, &creds.password_hash) {
            return json_response(
                "error",
                "Kata sandi saat ini tidak sesuai.",
                None,
                StatusCode::BAD_REQUEST,
            );
        }
        if !username_regex().is_match(&new_username) {
            return json_response(
                "error",
                "Username baru harus 3-32 karakter (huruf, angka, titik, garis bawah, atau strip).",
                None,
                StatusCode::BAD_REQUEST,
            );
        }
        if new_password.len() < 8 {
            return json_response(
                "error",
                "Kata sandi baru minimal 8 karakter.",
                None,
                StatusCode::BAD_REQUEST,
            );
        }
        let lower_pw = new_password.to_lowercase();
        if lower_pw == "admin123" || lower_pw == "password" {
            return json_response(
                "error",
                "Gunakan kata sandi baru yang kuat dan tidak mudah ditebak.",
                None,
                StatusCode::BAD_REQUEST,
            );
        }

        let Ok(hashed) = bcrypt::hash(new_password, 10) else {
            return json_response(
                "error",
                "Gagal mengenkripsi kata sandi baru.",
                None,
                StatusCode::INTERNAL_SERVER_ERROR,
            );
        };

        let auth_data = json!({
            "username": new_username,
            "passwordHash": hashed,
            "updatedAt": now_wib_iso(),
        });

        let _guard = state.file_lock.lock().await;
        if !write_json_value(&state.paths.admin_auth_file, &auth_data) {
            return json_response(
                "error",
                "Gagal menyimpan kredensial baru ke server.",
                None,
                StatusCode::INTERNAL_SERVER_ERROR,
            );
        }

        let new_sid = random_hex(24);
        let new_csrf = random_hex(32);
        let now = Utc::now().timestamp();
        {
            let mut sessions = state.sessions.write().await;
            sessions.remove(&sid);
            sessions.insert(
                new_sid.clone(),
                SessionData {
                    admin_user: new_username.clone(),
                    csrf_token: new_csrf.clone(),
                    login_time: now,
                    last_activity: now,
                },
            );
        }

        let mut resp = json_response(
            "success",
            "Username dan kata sandi administrator berhasil diperbarui.",
            Some(json!({
                "user": new_username,
                "csrfToken": new_csrf,
                "isDefaultPassword": false,
            })),
            StatusCode::OK,
        );
        resp.headers_mut().insert(
            header::SET_COOKIE,
            build_session_cookie(&new_sid, crate::config::ADMIN_IDLE_TIMEOUT_SECS),
        );
        return resp;
    }

    // Login Admin
    let ip = extract_client_ip(&headers, addr.map(|ConnectInfo(a)| a));
    let rate = check_and_record_ip_rate_limit(
        &state.paths.login_attempts_file,
        &ip,
        MAX_LOGIN_ATTEMPTS,
        LOGIN_LOCKOUT_SECS,
        false,
    );
    if !rate.allowed {
        return json_response(
            "error",
            &format!(
                "Terlalu banyak percobaan login gagal. Silakan coba kembali dalam {} menit.",
                rate.wait_min
            ),
            None,
            StatusCode::TOO_MANY_REQUESTS,
        );
    }

    let username = body
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let creds = get_admin_credentials(&state);

    if username == creds.username && verify_bcrypt(password, &creds.password_hash) {
        // Clear failed attempts
        let attempts_val = read_json_value(&state.paths.login_attempts_file, json!({}));
        if let Some(mut map) = attempts_val.as_object().cloned() {
            if map.remove(&ip).is_some() {
                let _ = write_json_value(&state.paths.login_attempts_file, &Value::Object(map));
            }
        }

        let sid = random_hex(24);
        let csrf = random_hex(32);
        let now = Utc::now().timestamp();
        state.sessions.write().await.insert(
            sid.clone(),
            SessionData {
                admin_user: creds.username.clone(),
                csrf_token: csrf.clone(),
                login_time: now,
                last_activity: now,
            },
        );

        let mut resp = json_response(
            "success",
            "Login berhasil",
            Some(json!({
                "isLoggedIn": true,
                "user": creds.username,
                "csrfToken": csrf,
                "isDefaultPassword": creds.is_default_password,
            })),
            StatusCode::OK,
        );
        resp.headers_mut().insert(
            header::SET_COOKIE,
            build_session_cookie(&sid, crate::config::ADMIN_IDLE_TIMEOUT_SECS),
        );
        return resp;
    }

    check_and_record_ip_rate_limit(
        &state.paths.login_attempts_file,
        &ip,
        MAX_LOGIN_ATTEMPTS + 1,
        LOGIN_LOCKOUT_SECS,
        true,
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    json_response(
        "error",
        "Username atau kata sandi salah",
        None,
        StatusCode::UNAUTHORIZED,
    )
}
