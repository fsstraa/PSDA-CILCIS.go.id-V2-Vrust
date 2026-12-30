use crate::{
    auth::require_admin,
    config::{json_response, write_json_value},
    state::AppState,
    tma::sync_official_tma_data,
};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub struct DataQuery {
    force_tma: Option<String>,
}

pub async fn data_handler(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Query(query): Query<DataQuery>,
    body_bytes: axum::body::Bytes,
) -> Response {
    if method == Method::OPTIONS {
        return StatusCode::OK.into_response();
    }

    if method == Method::GET {
        if query.force_tma.as_deref() == Some("1") {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(4),
                sync_official_tma_data(&state, true),
            )
            .await;
        }

        let mut data = state.psda_data.read().await.clone();
        if let Some(obj) = data.as_object_mut() {
            obj.remove("pengaduanMasuk");
        }
        return json_response(
            "success",
            "Data PSDA & Telemetri Resmi BBWS berhasil dimuat",
            Some(data),
            StatusCode::OK,
        );
    }

    if method == Method::POST {
        if let Err(err_resp) = require_admin(&state, &headers, &method).await {
            return err_resp;
        }

        if body_bytes.len() > 2 * 1024 * 1024 {
            return json_response("error", "Payload JSON melebihi batas 2 MB", None, StatusCode::BAD_REQUEST);
        }

        let Ok(mut payload) = serde_json::from_slice::<Value>(&body_bytes) else {
            return json_response("error", "Payload JSON tidak valid", None, StatusCode::BAD_REQUEST);
        };

        let Some(obj) = payload.as_object_mut() else {
            return json_response("error", "Payload JSON tidak valid", None, StatusCode::BAD_REQUEST);
        };

        obj.remove("pengaduanMasuk");

        let saved = {
            let _file_guard = state.file_lock.lock().await;
            write_json_value(&state.paths.data_file, &payload)
        };

        if saved {
            *state.psda_data.write().await = payload.clone();
            return json_response(
                "success",
                "Data PSDA berhasil disimpan ke server",
                Some(payload),
                StatusCode::OK,
            );
        } else {
            return json_response(
                "error",
                "Gagal menulis ke berkas penyimpanan server",
                None,
                StatusCode::INTERNAL_SERVER_ERROR,
            );
        }
    }

    json_response(
        "error",
        "Metode HTTP tidak didukung",
        None,
        StatusCode::METHOD_NOT_ALLOWED,
    )
}
