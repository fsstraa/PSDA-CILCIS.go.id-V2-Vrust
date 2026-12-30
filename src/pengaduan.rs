use crate::{
    auth::{extract_client_ip, require_admin},
    config::{
        check_and_record_ip_rate_limit, get_service_type_label, html_escape, json_response,
        now_wib, now_wib_iso, random_hex, read_json_value, write_json_value, ADMIN_NOTIFY_EMAIL,
    },
    state::AppState,
};
use axum::{
    extract::{ConnectInfo, Multipart, Query, State},
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use chrono_tz::Asia::Jakarta;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, net::SocketAddr, sync::OnceLock};

#[derive(Deserialize)]
pub struct PengaduanQuery {
    action: Option<String>,
    tiket: Option<String>,
}

fn tiket_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Z]{2,5}-\d{1,6}$").expect("valid regex"))
}

fn mask_secret(val: &str) -> String {
    let s = val.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.len() <= 6 {
        return "*".repeat(s.len());
    }
    format!("********{}", &s[s.len() - 4..])
}

fn get_notif_config(state: &AppState) -> Value {
    let mut cfg = read_json_value(&state.paths.notif_config_file, json!({}));
    if !cfg.is_object() {
        cfg = json!({});
    }
    let obj = cfg.as_object_mut().unwrap();
    if !obj.contains_key("adminEmail") {
        obj.insert("adminEmail".into(), json!(ADMIN_NOTIFY_EMAIL));
    }
    if !obj.contains_key("senderEmail") {
        obj.insert("senderEmail".into(), json!(ADMIN_NOTIFY_EMAIL));
    }
    cfg
}

async fn send_telegram_message(state: &AppState, token: &str, chat_id: &str, text: &str) -> Value {
    let url = format!("https://api.telegram.org/bot{}/sendMessage", token.trim());
    let res = state
        .http_client
        .post(url)
        .json(&json!({
            "chat_id": chat_id.trim(),
            "text": text
        }))
        .send()
        .await;

    match res {
        Ok(r) => r.json::<Value>().await.unwrap_or_else(|_| json!({ "ok": false })),
        Err(e) => json!({ "ok": false, "description": e.to_string() }),
    }
}

async fn detect_telegram_chat_id(state: &AppState, token: &str) -> Option<String> {
    let url = format!("https://api.telegram.org/bot{}/getUpdates", token.trim());
    let resp = state.http_client.get(url).send().await.ok()?;
    let json_val = resp.json::<Value>().await.ok()?;
    let updates = json_val.get("result")?.as_array()?;
    for u in updates.iter().rev() {
        if let Some(id) = u
            .get("message")
            .and_then(|m| m.get("chat"))
            .and_then(|c| c.get("id"))
            .and_then(|v| v.as_i64())
        {
            return Some(id.to_string());
        }
    }
    None
}

async fn append_notif_log(state: &AppState, entry: Value) {
    let _guard = state.file_lock.lock().await;
    let mut logs = read_json_value(&state.paths.notif_log_file, json!([]))
        .as_array()
        .cloned()
        .unwrap_or_default();
    logs.insert(0, entry);
    if logs.len() > 200 {
        logs.truncate(200);
    }
    let _ = write_json_value(&state.paths.notif_log_file, &Value::Array(logs));
}

async fn dispatch_submission_notifications(state: AppState, record: Value) {
    let cfg = get_notif_config(&state);
    let token = cfg
        .get("telegramBotToken")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let chat_id = cfg
        .get("telegramChatId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if !token.is_empty() && !chat_id.is_empty() {
        let tiket = record.get("tiket").and_then(|v| v.as_str()).unwrap_or("-");
        let label = record.get("labelTipe").and_then(|v| v.as_str()).unwrap_or("-");
        let nama = record.get("nama").and_then(|v| v.as_str()).unwrap_or("-");
        let kontak = record.get("kontak").and_then(|v| v.as_str()).unwrap_or("-");
        let lokasi = record.get("lokasi").and_then(|v| v.as_str()).unwrap_or("-");
        let msg = format!(
            "📩 Permohonan Layanan Baru\nTiket: {}\nJenis: {}\nPemohon: {} ({})\nLokasi: {}",
            tiket, label, nama, kontak, lokasi
        );
        let res = send_telegram_message(&state, &token, &chat_id, &msg).await;
        append_notif_log(
            &state,
            json!({
                "tanggal": now_wib_iso(),
                "channel": "telegram",
                "tiket": tiket,
                "ok": res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false),
            }),
        )
        .await;
    }
}

fn validate_attachment(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "jpg" | "jpeg" => bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF,
        "png" => bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n",
        "pdf" => bytes.len() >= 4 && &bytes[0..4] == b"%PDF",
        "doc" => bytes.len() >= 4 && &bytes[0..4] == b"\xD0\xCF\x11\xE0",
        "docx" => bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04",
        _ => false,
    }
}

pub async fn pengaduan_handler(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    addr: Option<ConnectInfo<SocketAddr>>,
    Query(query): Query<PengaduanQuery>,
    request: axum::extract::Request,
) -> Response {
    if method == Method::OPTIONS {
        return StatusCode::OK.into_response();
    }

    if method == Method::GET {
        if query.action.as_deref() == Some("cek_tiket") {
            let kode = query.tiket.unwrap_or_default().trim().to_uppercase();
            if kode.is_empty() || !tiket_regex().is_match(&kode) {
                return json_response(
                    "error",
                    "Format nomor tiket tidak valid",
                    None,
                    StatusCode::BAD_REQUEST,
                );
            }
            let list = read_json_value(&state.paths.pengaduan_file, json!([]));
            if let Some(arr) = list.as_array() {
                for item in arr {
                    let t = item
                        .get("tiket")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_uppercase();
                    if t == kode {
                        let tipe = item.get("tipe").and_then(|v| v.as_str()).unwrap_or("pengaduan");
                        return json_response(
                            "success",
                            "Data tiket ditemukan",
                            Some(json!({
                                "tiket": item.get("tiket"),
                                "labelTipe": item.get("labelTipe").cloned().unwrap_or_else(|| json!(get_service_type_label(tipe))),
                                "lokasi": item.get("lokasi").cloned().unwrap_or_else(|| json!("-")),
                                "tanggal": item.get("tanggal"),
                                "updatedAt": item.get("updatedAt"),
                                "status": item.get("status").cloned().unwrap_or_else(|| json!("Menunggu Verifikasi")),
                            })),
                            StatusCode::OK,
                        );
                    }
                }
            }
            return json_response(
                "error",
                "Nomor tiket tidak ditemukan. Pastikan kode tiket sesuai bukti pengiriman.",
                None,
                StatusCode::NOT_FOUND,
            );
        }

        if let Err(err_resp) = require_admin(&state, &headers, &method).await {
            return err_resp;
        }

        if query.action.as_deref() == Some("config") {
            let cfg = get_notif_config(&state);
            let smtp_pw = cfg.get("smtpAppPassword").and_then(|v| v.as_str()).unwrap_or("");
            let fonnte = cfg.get("fonnteToken").and_then(|v| v.as_str()).unwrap_or("");
            let tg = cfg.get("telegramBotToken").and_then(|v| v.as_str()).unwrap_or("");

            let mut safe_cfg = cfg.clone();
            if let Some(obj) = safe_cfg.as_object_mut() {
                obj.insert("hasSmtpAppPassword".into(), json!(!smtp_pw.trim().is_empty()));
                obj.insert("hasFonnteToken".into(), json!(!fonnte.trim().is_empty()));
                obj.insert("hasTelegramBotToken".into(), json!(!tg.trim().is_empty()));
                obj.insert("smtpAppPassword".into(), json!(mask_secret(smtp_pw)));
                obj.insert("fonnteToken".into(), json!(mask_secret(fonnte)));
                obj.insert("telegramBotToken".into(), json!(mask_secret(tg)));
            }

            let mut logs = read_json_value(&state.paths.notif_log_file, json!([]))
                .as_array()
                .cloned()
                .unwrap_or_default();
            logs.truncate(50);

            return json_response(
                "success",
                "Konfigurasi notifikasi berhasil dimuat",
                Some(json!({
                    "config": safe_cfg,
                    "logs": logs,
                })),
                StatusCode::OK,
            );
        }

        let mut list = read_json_value(&state.paths.pengaduan_file, json!([]))
            .as_array()
            .cloned()
            .unwrap_or_default();
        for item in list.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                let needs_label = obj
                    .get("labelTipe")
                    .and_then(|v| v.as_str())
                    .map(|s| s.is_empty())
                    .unwrap_or(true);
                if needs_label {
                    let tipe = obj.get("tipe").and_then(|v| v.as_str()).unwrap_or("pengaduan");
                    obj.insert("labelTipe".into(), json!(get_service_type_label(tipe)));
                }
            }
        }
        return json_response(
            "success",
            "Daftar permohonan layanan berhasil dimuat",
            Some(Value::Array(list)),
            StatusCode::OK,
        );
    }

    if method == Method::DELETE {
        if let Err(err_resp) = require_admin(&state, &headers, &method).await {
            return err_resp;
        }
        let _guard = state.file_lock.lock().await;
        let _ = write_json_value(&state.paths.pengaduan_file, &json!([]));
        return json_response(
            "success",
            "Kotak masuk layanan berhasil dikosongkan",
            Some(json!([])),
            StatusCode::OK,
        );
    }

    if method != Method::POST {
        return json_response(
            "error",
            "Metode HTTP tidak didukung",
            None,
            StatusCode::METHOD_NOT_ALLOWED,
        );
    }

    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let mut fields: HashMap<String, String> = HashMap::new();
    let mut lampiran_nama: Option<String> = None;

    if content_type.contains("application/json") {
        let Ok(body_bytes) = axum::body::to_bytes(request.into_body(), 1024 * 1024).await else {
            return json_response("error", "Payload terlalu besar", None, StatusCode::BAD_REQUEST);
        };
        let body: Value = serde_json::from_slice(&body_bytes).unwrap_or_else(|_| json!({}));
        let action = body.get("action").and_then(|v| v.as_str()).unwrap_or("");

        if action == "clear" {
            if let Err(err_resp) = require_admin(&state, &headers, &method).await {
                return err_resp;
            }
            let _guard = state.file_lock.lock().await;
            let _ = write_json_value(&state.paths.pengaduan_file, &json!([]));
            return json_response(
                "success",
                "Kotak masuk layanan berhasil dikosongkan",
                Some(json!([])),
                StatusCode::OK,
            );
        }

        if action == "delete_one" {
            if let Err(err_resp) = require_admin(&state, &headers, &method).await {
                return err_resp;
            }
            let target = body.get("tiket").and_then(|v| v.as_str()).unwrap_or("").trim();
            let _guard = state.file_lock.lock().await;
            let current = read_json_value(&state.paths.pengaduan_file, json!([]))
                .as_array()
                .cloned()
                .unwrap_or_default();
            let filtered: Vec<Value> = current
                .into_iter()
                .filter(|r| r.get("tiket").and_then(|v| v.as_str()).unwrap_or("") != target)
                .collect();
            let _ = write_json_value(&state.paths.pengaduan_file, &Value::Array(filtered.clone()));
            return json_response(
                "success",
                &format!("Laporan dengan tiket {} berhasil dihapus", target),
                Some(Value::Array(filtered)),
                StatusCode::OK,
            );
        }

        if action == "update_status" {
            if let Err(err_resp) = require_admin(&state, &headers, &method).await {
                return err_resp;
            }
            let target = body.get("tiket").and_then(|v| v.as_str()).unwrap_or("").trim();
            let status_baru = body
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("Diproses")
                .trim();

            let _guard = state.file_lock.lock().await;
            let mut current = read_json_value(&state.paths.pengaduan_file, json!([]))
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut updated_record: Option<Value> = None;

            for item in current.iter_mut() {
                if item.get("tiket").and_then(|v| v.as_str()).unwrap_or("") == target {
                    if let Some(obj) = item.as_object_mut() {
                        obj.insert("status".into(), json!(html_escape(status_baru)));
                        obj.insert("updatedAt".into(), json!(now_wib_iso()));
                    }
                    updated_record = Some(item.clone());
                    break;
                }
            }

            let Some(rec) = updated_record else {
                return json_response("error", "Tiket laporan tidak ditemukan", None, StatusCode::NOT_FOUND);
            };

            let _ = write_json_value(&state.paths.pengaduan_file, &Value::Array(current));
            return json_response(
                "success",
                &format!("Status tiket {} diperbarui menjadi: {}", target, status_baru),
                Some(rec),
                StatusCode::OK,
            );
        }

        if action == "telegram_test" {
            if let Err(err_resp) = require_admin(&state, &headers, &method).await {
                return err_resp;
            }
            let mut cfg = get_notif_config(&state);
            let token = cfg
                .get("telegramBotToken")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if token.is_empty() {
                return json_response(
                    "error",
                    "Bot Token Telegram belum diisi",
                    None,
                    StatusCode::BAD_REQUEST,
                );
            }
            let detected = detect_telegram_chat_id(&state, &token).await;
            let chat_id = if let Some(cid) = detected {
                if let Some(obj) = cfg.as_object_mut() {
                    obj.insert("telegramChatId".into(), json!(cid));
                }
                let _guard = state.file_lock.lock().await;
                let _ = write_json_value(&state.paths.notif_config_file, &cfg);
                cid
            } else {
                cfg.get("telegramChatId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };

            if chat_id.is_empty() {
                return json_response(
                    "error",
                    "Chat ID belum terdeteksi. Buka bot ADMIN PSDA CILCIS di Telegram dari akun admin lalu tekan /start, kemudian coba lagi.",
                    None,
                    StatusCode::BAD_REQUEST,
                );
            }

            let res = send_telegram_message(
                &state,
                &token,
                &chat_id,
                "✅ Tes koneksi berhasil.\nBot ADMIN PSDA CILCIS aktif. Notifikasi laporan pelayanan akan masuk ke chat ini.",
            )
            .await;

            if res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                return json_response(
                    "success",
                    "Pesan tes terkirim ke Telegram admin",
                    Some(json!({ "chatId": chat_id })),
                    StatusCode::OK,
                );
            }
            let desc = res
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            return json_response(
                "error",
                &format!("Telegram gagal: {}", desc),
                None,
                StatusCode::BAD_REQUEST,
            );
        }

        if action == "save_notif_config" {
            if let Err(err_resp) = require_admin(&state, &headers, &method).await {
                return err_resp;
            }
            let current_cfg = get_notif_config(&state);
            let keep = |key: &str| -> String {
                let Some(val) = body.get(key).and_then(|v| v.as_str()) else {
                    return current_cfg
                        .get(key)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                };
                let t = val.trim();
                if t.is_empty() || t.starts_with("****") {
                    current_cfg
                        .get(key)
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string()
                } else {
                    t.to_string()
                }
            };

            let admin_email = body
                .get("adminEmail")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(ADMIN_NOTIFY_EMAIL);

            let mut new_cfg = current_cfg.clone();
            if let Some(obj) = new_cfg.as_object_mut() {
                obj.insert("adminEmail".into(), json!(admin_email));
                obj.insert("senderEmail".into(), json!(admin_email));
                obj.insert("smtpAppPassword".into(), json!(keep("smtpAppPassword")));
                obj.insert("fonnteToken".into(), json!(keep("fonnteToken")));
                obj.insert("telegramBotToken".into(), json!(keep("telegramBotToken")));
                obj.insert("telegramChatId".into(), json!(keep("telegramChatId")));
            }
            let _guard = state.file_lock.lock().await;
            let _ = write_json_value(&state.paths.notif_config_file, &new_cfg);
            return json_response(
                "success",
                "Konfigurasi notifikasi berhasil disimpan secara permanen di server",
                Some(new_cfg),
                StatusCode::OK,
            );
        }

        if let Some(obj) = body.as_object() {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    fields.insert(k.clone(), s.to_string());
                }
            }
        }
    } else if content_type.contains("multipart/form-data") {
        use axum::extract::FromRequest;
        let Ok(mut multipart) = Multipart::from_request(request, &state).await else {
            return json_response("error", "Format multipart tidak valid", None, StatusCode::BAD_REQUEST);
        };
        while let Ok(Some(field)) = multipart.next_field().await {
            let name = field.name().unwrap_or("").to_string();
            let file_name = field.file_name().map(|s| s.to_string());
            if (name == "lampiran" || name == "berkas") && file_name.is_some() {
                let orig = file_name.unwrap_or_default();
                let ext = std::path::Path::new(&orig)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if let Ok(bytes) = field.bytes().await {
                    if bytes.len() <= 5 * 1024 * 1024
                        && ["jpg", "jpeg", "png", "pdf", "doc", "docx"].contains(&ext.as_str())
                        && validate_attachment(&ext, &bytes)
                    {
                        let clean_name = format!(
                            "lampiran_{}_{}.{}",
                            now_wib().format("%Y%m%d_%H%M%S"),
                            random_hex(4),
                            ext
                        );
                        let dest = state.paths.uploads_dir.join(&clean_name);
                        if fs::write(&dest, &bytes).is_ok() {
                            lampiran_nama = Some(format!("uploads/{}", clean_name));
                        }
                    }
                }
            } else if let Ok(txt) = field.text().await {
                fields.insert(name, txt);
            }
        }
    }

    // Public form submission
    let ip = extract_client_ip(&headers, addr.map(|ConnectInfo(a)| a));
    let rate = check_and_record_ip_rate_limit(
        &state.paths.submission_attempts_file,
        &ip,
        5,
        600,
        true,
    );
    if !rate.allowed {
        return json_response(
            "error",
            &format!(
                "Terlalu banyak pengiriman permohonan dari jaringan Anda. Silakan coba lagi dalam {} menit.",
                rate.wait_min
            ),
            None,
            StatusCode::TOO_MANY_REQUESTS,
        );
    }

    let get_field = |k: &str| -> String {
        fields.get(k).map(|s| s.trim().to_string()).unwrap_or_default()
    };

    let mut tipe = get_field("tipe").to_lowercase();
    if !["pengaduan", "pkl", "narasumber", "data"].contains(&tipe.as_str()) {
        tipe = "pengaduan".to_string();
    }

    let nama = get_field("nama");
    let kontak = get_field("kontak");
    let email = get_field("email");
    let lokasi = get_field("lokasi");
    let detail = get_field("detail");

    if nama.is_empty() || kontak.is_empty() {
        return json_response(
            "error",
            "Nama dan nomor kontak WhatsApp wajib diisi",
            None,
            StatusCode::BAD_REQUEST,
        );
    }
    if email.is_empty() || !email.contains('@') || !email.contains('.') {
        return json_response(
            "error",
            "Alamat email aktif wajib diisi dengan benar untuk menerima bukti laporan otomatis",
            None,
            StatusCode::BAD_REQUEST,
        );
    }

    let mut meta = serde_json::Map::new();
    let add_meta = |m: &mut serde_json::Map<String, Value>, k: &str, v: String| {
        if !v.is_empty() {
            m.insert(k.to_string(), json!(html_escape(&v)));
        }
    };
    match tipe.as_str() {
        "pengaduan" => add_meta(&mut meta, "kategori", {
            let k = get_field("kategori");
            if k.is_empty() { "Umum".to_string() } else { k }
        }),
        "narasumber" => {
            add_meta(&mut meta, "instansi", get_field("instansi"));
            add_meta(&mut meta, "tanggalAcara", get_field("tanggalAcara"));
        }
        "pkl" => {
            add_meta(&mut meta, "nim", get_field("nim"));
            add_meta(&mut meta, "kampus", get_field("kampus"));
            add_meta(&mut meta, "jurusan", get_field("jurusan"));
            add_meta(&mut meta, "periode", get_field("periode"));
        }
        "data" => {
            add_meta(&mut meta, "instansi", get_field("instansi"));
            add_meta(&mut meta, "jenisData", get_field("jenisData"));
            add_meta(&mut meta, "periodeData", get_field("periodeData"));
        }
        _ => {}
    }

    let prefix = match tipe.as_str() {
        "pengaduan" => "ADU",
        "narasumber" => "NRS",
        "pkl" => "PKL",
        "data" => "DAT",
        _ => "REQ",
    };

    let today_wib = now_wib().format("%Y-%m-%d").to_string();

    let record_baru = {
        let _guard = state.file_lock.lock().await;
        let mut current_list = read_json_value(&state.paths.pengaduan_file, json!([]))
            .as_array()
            .cloned()
            .unwrap_or_default();

        let mut max_seq: u32 = 0;
        let prefix_dash = format!("{}-", prefix);
        for item in &current_list {
            let item_date = item
                .get("tanggal")
                .and_then(|v| v.as_str())
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Jakarta).format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| {
                    item.get("tanggal")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .chars()
                        .take(10)
                        .collect()
                });

            if item_date == today_wib {
                if let Some(t) = item.get("tiket").and_then(|v| v.as_str()) {
                    if let Some(rest) = t.to_uppercase().strip_prefix(&prefix_dash) {
                        if let Ok(num) = rest.parse::<u32>() {
                            max_seq = max_seq.max(num);
                        }
                    }
                }
            }
        }

        let tiket = format!("{}-{:03}", prefix, max_seq + 1);
        let rec = json!({
            "tiket": tiket,
            "tipe": html_escape(&tipe),
            "labelTipe": get_service_type_label(&tipe),
            "nama": html_escape(&nama),
            "kontak": html_escape(&kontak),
            "email": html_escape(&email),
            "lokasi": html_escape(&lokasi),
            "detail": html_escape(&detail),
            "metadata": Value::Object(meta),
            "lampiran": lampiran_nama,
            "tanggal": now_wib_iso(),
            "status": "Menunggu Verifikasi",
        });

        current_list.insert(0, rec.clone());
        let _ = write_json_value(&state.paths.pengaduan_file, &Value::Array(current_list));
        rec
    };

    // Kirim notifikasi secara async di background agar response ke user langsung cepat
    tokio::spawn(dispatch_submission_notifications(
        state.clone(),
        record_baru.clone(),
    ));

    let tiket_code = record_baru
        .get("tiket")
        .and_then(|v| v.as_str())
        .unwrap_or("REQ-001");

    json_response(
        "success",
        &format!("Laporan berhasil dikirim dengan Nomor Tiket: {}", tiket_code),
        Some(record_baru),
        StatusCode::OK,
    )
}
