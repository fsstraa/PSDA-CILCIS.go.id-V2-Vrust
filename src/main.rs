mod auth;
mod config;
mod data_api;
mod pengaduan;
mod state;
mod tma;
mod upload;
mod views;

use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue},
    routing::{any, get},
    Router,
};
use config::AppPaths;
use state::AppState;
use std::{net::SocketAddr, time::Duration};
use tower_http::{
    compression::CompressionLayer,
    services::ServeDir,
    set_header::SetResponseHeaderLayer,
};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "psda_cilcis_server=info,tower_http=info".into()),
        )
        .init();

    let paths = AppPaths::from_current_dir();
    let app_state = AppState::new(paths.clone());

    // Background async TMA telemetry sync (tidak pernah memblokir request user)
    let bg_state = app_state.clone();
    tokio::spawn(async move {
        tma::sync_official_tma_data(&bg_state, false).await;
        let mut interval = tokio::time::interval(Duration::from_secs(120));
        interval.tick().await;
        loop {
            interval.tick().await;
            tma::sync_official_tma_data(&bg_state, false).await;
        }
    });

    let app = Router::new()
        // HTML Pages
        .route("/", get(views::render_index))
        .route("/index.php", get(views::render_index))
        .route("/admin", get(views::render_admin))
        .route("/admin.php", get(views::render_admin))
        // API Endpoints (kompatibel penuh dengan URL .php dan tanpa .php)
        .route("/api/auth.php", any(auth::auth_handler))
        .route("/api/auth", any(auth::auth_handler))
        .route("/api/data.php", any(data_api::data_handler))
        .route("/api/data", any(data_api::data_handler))
        .route("/api/pengaduan.php", any(pengaduan::pengaduan_handler))
        .route("/api/pengaduan", any(pengaduan::pengaduan_handler))
        .route("/api/upload.php", any(upload::upload_handler))
        .route("/api/upload", any(upload::upload_handler))
        .route("/api/lampiran.php", any(upload::lampiran_handler))
        .route("/api/lampiran", any(upload::lampiran_handler))
        // Static Asset Directories (hanya folder publik yang aman)
        .nest_service("/assets", ServeDir::new(paths.base.join("assets")))
        .nest_service("/css", ServeDir::new(paths.base.join("css")))
        .nest_service("/js", ServeDir::new(paths.base.join("js")))
        .nest_service("/webgis", ServeDir::new(paths.base.join("webgis")))
        .nest_service("/uploads/images", ServeDir::new(&paths.uploads_img_dir))
        // Limits, Compression (Gzip + Brotli), & Security Headers
        .layer(DefaultBodyLimit::max(6 * 1024 * 1024))
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("SAMEORIGIN"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ))
        .with_state(app_state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("Server Rust PSDA CILCIS berjalan di http://localhost:{}", port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Gagal bind port server");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("Server error");
}
