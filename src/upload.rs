use crate::{
    auth::require_admin,
    config::{json_response, now_wib, random_hex},
    state::AppState,
};
use axum::{
    body::Body,
    extract::{Multipart, Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::fs;

fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

pub async fn upload_handler(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if method != Method::POST {
        return json_response(
            "error",
            "Metode HTTP tidak didukung",
            None,
            StatusCode::METHOD_NOT_ALLOWED,
        );
    }

    if let Err(err_resp) = require_admin(&state, &headers, &method).await {
        return err_resp;
    }

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() != Some("image") {
            continue;
        }

        let Ok(bytes) = field.bytes().await else {
            return json_response(
                "error",
                "Berkas gambar gagal dibaca",
                None,
                StatusCode::BAD_REQUEST,
            );
        };

        if bytes.len() > 5 * 1024 * 1024 {
            return json_response(
                "error",
                "Ukuran gambar melebihi batas maksimal 5MB",
                None,
                StatusCode::BAD_REQUEST,
            );
        }

        let Some(ext) = detect_image_ext(&bytes) else {
            return json_response(
                "error",
                "Format gambar tidak didukung. Gunakan JPG, PNG, atau WebP.",
                None,
                StatusCode::BAD_REQUEST,
            );
        };

        let filename = format!(
            "img_{}_{}.{}",
            now_wib().format("%Y%m%d_%H%M%S"),
            random_hex(4),
            ext
        );
        let dest_path = state.paths.uploads_img_dir.join(&filename);

        if fs::write(&dest_path, &bytes).is_err() {
            return json_response(
                "error",
                "Gagal menyimpan gambar ke direktori server",
                None,
                StatusCode::INTERNAL_SERVER_ERROR,
            );
        }

        return json_response(
            "success",
            "Gambar berhasil diunggah",
            Some(json!({
                "url": format!("uploads/images/{}", filename)
            })),
            StatusCode::OK,
        );
    }

    json_response(
        "error",
        "Berkas gambar tidak ditemukan atau gagal diunggah",
        None,
        StatusCode::BAD_REQUEST,
    )
}

#[derive(Deserialize)]
pub struct LampiranQuery {
    file: Option<String>,
}

pub async fn lampiran_handler(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Query(query): Query<LampiranQuery>,
) -> Response {
    if method != Method::GET {
        return json_response(
            "error",
            "Metode HTTP tidak didukung",
            None,
            StatusCode::METHOD_NOT_ALLOWED,
        );
    }

    if let Err(err_resp) = require_admin(&state, &headers, &method).await {
        return err_resp;
    }

    let raw = query.file.unwrap_or_default();
    let name = std::path::Path::new(&raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let valid_name = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-');

    if !valid_name {
        return json_response("error", "Nama berkas tidak valid", None, StatusCode::BAD_REQUEST);
    }

    let target = state.paths.uploads_dir.join(name);
    let Ok(canonical_root) = fs::canonicalize(&state.paths.uploads_dir) else {
        return json_response("error", "Direktori unggahan tidak ditemukan", None, StatusCode::NOT_FOUND);
    };
    let Ok(canonical_target) = fs::canonicalize(&target) else {
        return json_response("error", "Berkas lampiran tidak ditemukan", None, StatusCode::NOT_FOUND);
    };
    if !canonical_target.starts_with(&canonical_root) || !canonical_target.is_file() {
        return json_response("error", "Berkas lampiran tidak ditemukan", None, StatusCode::NOT_FOUND);
    }

    let ext = canonical_target
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mime = match ext.as_str() {
        "pdf" => "application/pdf",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => return json_response("error", "Tipe berkas tidak diizinkan", None, StatusCode::FORBIDDEN),
    };

    let Ok(bytes) = fs::read(&canonical_target) else {
        return json_response("error", "Gagal membaca berkas lampiran", None, StatusCode::INTERNAL_SERVER_ERROR);
    };

    let disposition = if ext == "doc" || ext == "docx" {
        format!("attachment; filename=\"{}\"", name)
    } else {
        format!("inline; filename=\"{}\"", name)
    };

    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    if let Ok(disp_val) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, disp_val);
    }
    resp
}
