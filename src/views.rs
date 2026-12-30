use crate::{
    auth::get_active_session,
    config::html_escape,
    state::AppState,
};
use axum::{
    extract::State,
    http::HeaderMap,
    response::Html,
};
use regex::Regex;
use std::{fs, path::Path, sync::OnceLock};

fn strip_leading_php_block(content: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?s)\A\s*<\?php.*?\?>\s*").expect("valid regex"));
    re.replace(content, "").to_string()
}

fn read_partial(base: &Path, rel: &str) -> String {
    let raw = fs::read_to_string(base.join(rel)).unwrap_or_default();
    strip_leading_php_block(&raw)
}

pub async fn render_index(State(state): State<AppState>) -> Html<String> {
    let base = &state.paths.base;
    let index_raw = fs::read_to_string(base.join("index.php")).unwrap_or_default();
    let mut html = strip_leading_php_block(&index_raw);

    let data = state.psda_data.read().await;
    let hero = data.get("hero");
    let badge = hero
        .and_then(|h| h.get("badge"))
        .and_then(|v| v.as_str())
        .unwrap_or("Pemerintah Provinsi Jawa Barat");
    let tagline = hero
        .and_then(|h| h.get("tagline"))
        .and_then(|v| v.as_str())
        .unwrap_or("UPTD PSDA W.S CILIWUNG CISADANE\nDinas Sumber Daya Air Provinsi Jawa Barat");
    let deskripsi = hero
        .and_then(|h| h.get("deskripsi"))
        .and_then(|v| v.as_str())
        .unwrap_or("UPTD PSDA Wilayah Sungai Ciliwung-Cisadane bertugas menyelenggarakan pemantauan tinggi muka air, operasi & pemeliharaan prasarana jaringan irigasi, serta perlindungan kawasan sungai.");

    let mut lines = tagline.trim().lines();
    let main_title = lines.next().unwrap_or("UPTD PSDA W.S CILIWUNG CISADANE");
    let sub_title = lines.next().unwrap_or("");

    let mut beranda = read_partial(base, "includes/views/beranda.php");
    beranda = beranda.replace(
        "<?php echo htmlspecialchars($hero['badge']); ?>",
        &html_escape(badge),
    );
    static HERO_TITLE_RE: OnceLock<Regex> = OnceLock::new();
    let hero_re = HERO_TITLE_RE.get_or_init(|| {
        Regex::new(r"(?s)<\?php\s*\$taglineLines.*?\?>").expect("valid regex")
    });
    beranda = hero_re.replace(&beranda, "").to_string();
    beranda = beranda.replace(
        "<?php echo htmlspecialchars($heroMainTitle); ?>",
        &html_escape(main_title),
    );
    beranda = beranda.replace(
        "<?php echo $heroSubTitle === '' ? ' hidden' : ''; ?>",
        if sub_title.is_empty() { " hidden" } else { "" },
    );
    beranda = beranda.replace(
        "<?php echo htmlspecialchars($heroSubTitle); ?>",
        &html_escape(sub_title),
    );
    beranda = beranda.replace(
        "<?php echo htmlspecialchars($hero['deskripsi']); ?>",
        &html_escape(deskripsi),
    );

    let replacements = [
        ("<?php include __DIR__ . '/includes/header.php'; ?>", read_partial(base, "includes/header.php")),
        ("<?php include __DIR__ . '/includes/views/beranda.php'; ?>", beranda),
        ("<?php include __DIR__ . '/includes/views/tma.php'; ?>", read_partial(base, "includes/views/tma.php")),
        ("<?php include __DIR__ . '/includes/views/profil.php'; ?>", read_partial(base, "includes/views/profil.php")),
        ("<?php include __DIR__ . '/includes/views/wilayah.php'; ?>", read_partial(base, "includes/views/wilayah.php")),
        ("<?php include __DIR__ . '/includes/views/layanan.php'; ?>", read_partial(base, "includes/views/layanan.php")),
        ("<?php include __DIR__ . '/includes/views/berita.php'; ?>", read_partial(base, "includes/views/berita.php")),
        ("<?php include __DIR__ . '/includes/footer.php'; ?>", read_partial(base, "includes/footer.php")),
        ("<?php include __DIR__ . '/includes/views/modals.php'; ?>", read_partial(base, "includes/views/modals.php")),
    ];

    for (needle, val) in replacements {
        html = html.replace(needle, &val);
    }

    Html(html)
}

pub async fn render_admin(State(state): State<AppState>, headers: HeaderMap) -> Html<String> {
    let base = &state.paths.base;
    let admin_raw = fs::read_to_string(base.join("admin.php")).unwrap_or_default();
    let mut html = strip_leading_php_block(&admin_raw);

    let active = get_active_session(&state, &headers).await;
    let is_logged_in = active.is_some();
    let csrf_token = active
        .map(|(_, s)| s.csrf_token)
        .unwrap_or_default();

    html = html.replace(
        "<?php echo htmlspecialchars(getCsrfToken(), ENT_QUOTES, 'UTF-8'); ?>",
        &html_escape(&csrf_token),
    );

    let mut login_html = read_partial(base, "includes/admin_views/login.php");
    login_html = login_html.replace(
        "<?php echo $isPhpLoggedIn ? 'hidden' : ''; ?>",
        if is_logged_in { "hidden" } else { "" },
    );

    let mut sidebar_html = read_partial(base, "includes/admin_views/sidebar.php");
    sidebar_html = sidebar_html.replace(
        "<?php echo $isPhpLoggedIn ? '' : 'hidden'; ?>",
        if is_logged_in { "" } else { "hidden" },
    );

    let replacements = [
        ("<?php include __DIR__ . '/includes/admin_views/login.php'; ?>", login_html),
        ("<?php include __DIR__ . '/includes/admin_views/sidebar.php'; ?>", sidebar_html),
        ("<?php include __DIR__ . '/includes/admin_views/tab_dashboard.php'; ?>", read_partial(base, "includes/admin_views/tab_dashboard.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_tma.php'; ?>", read_partial(base, "includes/admin_views/tab_tma.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_profil.php'; ?>", read_partial(base, "includes/admin_views/tab_profil.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_berita.php'; ?>", read_partial(base, "includes/admin_views/tab_berita.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_slider.php'; ?>", read_partial(base, "includes/admin_views/tab_slider.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_kontak.php'; ?>", read_partial(base, "includes/admin_views/tab_kontak.php")),
        ("<?php include __DIR__ . '/includes/admin_views/tab_pengaduan.php'; ?>", read_partial(base, "includes/admin_views/tab_pengaduan.php")),
    ];

    for (needle, val) in replacements {
        html = html.replace(needle, &val);
    }

    Html(html)
}
