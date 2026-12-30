use crate::{
    config::{now_wib, now_wib_iso, write_json_value},
    state::AppState,
};
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::HashMap;

struct StationDef {
    id: &'static str,
    kode_stasiun: &'static str,
    nama_pos: &'static str,
    sungai: &'static str,
    wilayah: &'static str,
    koordinat_pos: &'static str,
    sumber_data: &'static str,
    url_sumber: &'static str,
    keywords: &'static [&'static str],
    ambang: (i64, i64, i64, i64, i64), // normal, s4, s3, s2, s1
}

const STATIONS: &[StationDef] = &[
    StationDef {
        id: "katulampa",
        kode_stasiun: "AWLR-CC-01 (PDA-KTL)",
        nama_pos: "Bendung Katulampa",
        sungai: "Sungai Ciliwung (Hulu)",
        wilayah: "Kel. Katulampa, Kec. Bogor Timur, Kota Bogor",
        koordinat_pos: "-6.6335, 106.8369",
        sumber_data: "BBWS Ciliwung Cisadane (SIH3/FMSCC) & Dinas SDA Jabar",
        url_sumber: "https://fmscc.sdatelemetry.com/live-report",
        keywords: &["katulampa", "bendung katulampa", "bdg. katulampa", "bdg katulampa"],
        ambang: (50, 80, 150, 200, 250),
    },
    StationDef {
        id: "empang",
        kode_stasiun: "AWLR-CS-02 (PDA Empang - Cisadane)",
        nama_pos: "Pos Duga Air Empang",
        sungai: "Sungai Cisadane",
        wilayah: "Kec. Bogor Selatan, Kota Bogor",
        koordinat_pos: "-6.6068, 106.7942",
        sumber_data: "BBWS Ciliwung Cisadane (SIH3 Telemetri AWLR)",
        url_sumber: "https://sih3.sdatelemetry.com/pos-duga-air",
        keywords: &["empang", "batu belah", "batubelah", "cisadane", "pasar baru", "bdg pasar baru", "genteng"],
        ambang: (60, 100, 160, 220, 300),
    },
    StationDef {
        id: "depok",
        kode_stasiun: "AWLR-CC-04 (PDA-DPK Jembatan Panus)",
        nama_pos: "Pos Duga Air Depok",
        sungai: "Sungai Ciliwung (Tengah)",
        wilayah: "Kec. Pancoran Mas, Kota Depok",
        koordinat_pos: "-6.4004, 106.8314",
        sumber_data: "BBWS Ciliwung Cisadane (FMSCC), Posko SDA & Dinas SDA Jabar",
        url_sumber: "https://poskobanjir.dsdadki.web.id/",
        keywords: &["depok", "pos depok", "p.s. depok", "ps depok", "ratujaya", "jembatan panus"],
        ambang: (200, 270, 350, 450, 550),
    },
    StationDef {
        id: "bekasi",
        kode_stasiun: "AWLR-BK-01 (PDA Bendung Kali Bekasi)",
        nama_pos: "Pos Pantau Kali Bekasi",
        sungai: "Sungai Kali Bekasi",
        wilayah: "Kota Bekasi",
        koordinat_pos: "-6.2474, 106.9925",
        sumber_data: "BBWS Ciliwung Cisadane (FMSCC & Higertech AWLR)",
        url_sumber: "https://hkabbwscc.higertech.com/",
        keywords: &["kali bekasi", "bendung bekasi", "bdg bekasi", "bekasi hulu", "cileungsi", "cikeas"],
        ambang: (400, 500, 600, 700, 850),
    },
];

pub fn hitung_status_tma(tma: i64, ambang: Option<&Value>, default_ambang: (i64, i64, i64, i64, i64)) -> &'static str {
    let s1 = ambang.and_then(|a| a.get("siaga1")).and_then(|v| v.as_i64()).unwrap_or(default_ambang.4);
    let s2 = ambang.and_then(|a| a.get("siaga2")).and_then(|v| v.as_i64()).unwrap_or(default_ambang.3);
    let s3 = ambang.and_then(|a| a.get("siaga3")).and_then(|v| v.as_i64()).unwrap_or(default_ambang.2);
    let s4 = ambang.and_then(|a| a.get("siaga4")).and_then(|v| v.as_i64()).unwrap_or(default_ambang.1);

    if tma >= s1 {
        "Siaga 1"
    } else if tma >= s2 {
        "Siaga 2"
    } else if tma >= s3 {
        "Siaga 3"
    } else if tma >= s4 {
        "Siaga 4"
    } else {
        "Normal"
    }
}

pub fn hitung_estimasi_debit(station_id: &str, tma_cm: i64) -> f64 {
    let h = (tma_cm.max(0) as f64) / 100.0;
    let q = match station_id {
        "katulampa" => 48.0 * h.powf(1.6),
        "empang" => 52.0 * h.powf(1.55),
        "depok" => 35.0 * h.powf(1.5),
        "bekasi" => 28.0 * h.powf(1.45),
        _ => 30.0 * h.powf(1.5),
    };
    (q * 10.0).round() / 10.0
}

#[derive(Clone)]
struct LiveReading {
    tinggi: i64,
    last_update: String,
    sumber_data: String,
    url_sumber: String,
}

async fn fetch_petabencana(client: &reqwest::Client) -> HashMap<String, LiveReading> {
    let mut out = HashMap::new();
    let url = "https://data.petabencana.id/floodgauges?admin=ID-JK&geoformat=geojson";
    let Ok(resp) = client.get(url).send().await else {
        return out;
    };
    if !resp.status().is_success() {
        return out;
    }
    let Ok(json_val) = resp.json::<Value>().await else {
        return out;
    };
    let Some(features) = json_val.get("features").and_then(|v| v.as_array()) else {
        return out;
    };

    for feat in features {
        let Some(props) = feat.get("properties") else {
            continue;
        };
        let gauge_name = props
            .get("gaugenameid")
            .or_else(|| props.get("gaugeNameId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();

        if gauge_name.is_empty() {
            continue;
        }

        let obs = props.get("observations").and_then(|v| v.as_array());
        let latest = obs.and_then(|arr| arr.last());
        let depth_val = latest
            .and_then(|o| o.get("f1").or_else(|| o.get("depth")))
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)));

        let Some(depth) = depth_val else {
            continue;
        };

        let ts = latest
            .and_then(|o| o.get("f4").or_else(|| o.get("timestamp")))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(now_wib_iso);

        for st in STATIONS {
            if st.keywords.iter().any(|kw| gauge_name.contains(kw)) {
                out.insert(
                    st.id.to_string(),
                    LiveReading {
                        tinggi: depth.round() as i64,
                        last_update: ts.clone(),
                        sumber_data: "PetaBencana.id / Posko DSDA".to_string(),
                        url_sumber: "https://data.petabencana.id/floodgauges".to_string(),
                    },
                );
            }
        }
    }
    out
}

pub async fn sync_official_tma_data(state: &AppState, force: bool) {
    let _lock = state.tma_sync_lock.lock().await;

    let now_epoch = Utc::now().timestamp();
    {
        let current = state.psda_data.read().await;
        let last_epoch = current
            .get("tmaMeta")
            .and_then(|m| m.get("lastExternalSyncEpoch"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if !force && (now_epoch - last_epoch) < 120 {
            return;
        }
    }

    let live_map = fetch_petabencana(&state.http_client).await;
    let now_iso = now_wib_iso();
    let now_clock = now_wib().format("%H:%M").to_string();

    let mut data = state.psda_data.read().await.clone();
    let Some(obj) = data.as_object_mut() else {
        return;
    };

    if let Some(tma_arr) = obj.get_mut("monitoringTMA").and_then(|v| v.as_array_mut()) {
        for pos in tma_arr.iter_mut() {
            let Some(pos_obj) = pos.as_object_mut() else {
                continue;
            };
            let st_id = pos_obj
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let st_def = STATIONS.iter().find(|s| s.id == st_id);

            if let Some(def) = st_def {
                pos_obj.insert("kodeStasiun".into(), json!(def.kode_stasiun));
                pos_obj.insert("sungai".into(), json!(def.sungai));
                pos_obj.insert("koordinatPos".into(), json!(def.koordinat_pos));
                pos_obj.insert("wilayah".into(), json!(def.wilayah));
                if !pos_obj.contains_key("ambang") {
                    pos_obj.insert(
                        "ambang".into(),
                        json!({
                            "normal": def.ambang.0,
                            "siaga4": def.ambang.1,
                            "siaga3": def.ambang.2,
                            "siaga2": def.ambang.3,
                            "siaga1": def.ambang.4,
                        }),
                    );
                }
            }

            if let Some(live) = live_map.get(&st_id) {
                pos_obj.insert("tinggi".into(), json!(live.tinggi));
                pos_obj.insert("lastUpdate".into(), json!(live.last_update));
                pos_obj.insert("sumberData".into(), json!(live.sumber_data));
                pos_obj.insert("urlSumber".into(), json!(live.url_sumber));
                pos_obj.insert("petugasPiket".into(), json!("Telemetri AWLR Resmi"));
                pos_obj.insert("modeData".into(), json!("LIVE_API_RESMI"));

                let mut histori: Vec<i64> = pos_obj
                    .get("histori")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_i64()).collect())
                    .unwrap_or_default();
                histori.push(live.tinggi);
                if histori.len() > 6 {
                    histori.drain(0..(histori.len() - 6));
                }
                pos_obj.insert("histori".into(), json!(histori));

                let mut waktu: Vec<String> = pos_obj
                    .get("historiWaktu")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                waktu.push(now_clock.clone());
                if waktu.len() > 6 {
                    waktu.drain(0..(waktu.len() - 6));
                }
                pos_obj.insert("historiWaktu".into(), json!(waktu));
            } else if let Some(def) = st_def {
                if !pos_obj.contains_key("sumberData") {
                    pos_obj.insert("sumberData".into(), json!(def.sumber_data));
                }
                if !pos_obj.contains_key("urlSumber") {
                    pos_obj.insert("urlSumber".into(), json!(def.url_sumber));
                }
                if !pos_obj.contains_key("modeData") {
                    pos_obj.insert("modeData".into(), json!("TELEMETRI_TERINTEGRASI"));
                }
            }

            let tinggi = pos_obj.get("tinggi").and_then(|v| v.as_i64()).unwrap_or(0);
            let default_ambang = st_def.map(|d| d.ambang).unwrap_or((50, 80, 150, 200, 250));
            let status = hitung_status_tma(tinggi, pos_obj.get("ambang"), default_ambang);
            let debit = hitung_estimasi_debit(&st_id, tinggi);

            pos_obj.insert("status".into(), json!(status));
            pos_obj.insert("debit".into(), json!(debit));
        }
    }

    obj.insert(
        "tmaMeta".into(),
        json!({
            "providerUtama": "BBWS Ciliwung Cisadane (SIH3 / FMSCC) & Dinas SDA",
            "daftarSumberResmi": [
                {
                    "nama": "BBWS Ciliwung Cisadane - Flood Monitoring System (FMSCC)",
                    "url": "https://fmscc.sdatelemetry.com/live-report"
                },
                {
                    "nama": "BBWS Ciliwung Cisadane - SIH3 Telemetri AWLR",
                    "url": "https://sih3.sdatelemetry.com/pos-duga-air"
                },
                {
                    "nama": "PetaBencana.id Open API (/floodgauges)",
                    "url": "https://data.petabencana.id/floodgauges?admin=ID-JK&geoformat=geojson"
                }
            ],
            "lastExternalSync": now_iso,
            "lastExternalSyncEpoch": now_epoch,
            "liveMatchesCount": live_map.len(),
        }),
    );

    {
        let mut guard = state.psda_data.write().await;
        *guard = data.clone();
    }

    let _file_guard = state.file_lock.lock().await;
    let _ = write_json_value(&state.paths.data_file, &data);
}
