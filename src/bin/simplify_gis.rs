use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn sq_dist_point_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let mut x = a[0];
    let mut y = a[1];
    let mut dx = b[0] - x;
    let mut dy = b[1] - y;

    if dx != 0.0 || dy != 0.0 {
        let t = ((p[0] - x) * dx + (p[1] - y) * dy) / (dx * dx + dy * dy);
        if t > 1.0 {
            x = b[0];
            y = b[1];
        } else if t > 0.0 {
            x += dx * t;
            y += dy * t;
        }
    }

    dx = p[0] - x;
    dy = p[1] - y;
    dx * dx + dy * dy
}

fn dp_step(pts: &[[f64; 2]], first: usize, last: usize, sq_tol: f64, keep: &mut [bool]) {
    let mut max_sq = sq_tol;
    let mut index = 0;

    for i in (first + 1)..last {
        let sq = sq_dist_point_to_segment(pts[i], pts[first], pts[last]);
        if sq > max_sq {
            index = i;
            max_sq = sq;
        }
    }

    if max_sq > sq_tol {
        if index - first > 1 {
            dp_step(pts, first, index, sq_tol, keep);
        }
        keep[index] = true;
        if last - index > 1 {
            dp_step(pts, index, last, sq_tol, keep);
        }
    }
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

fn round5(v: f64) -> f64 {
    (v * 100_000.0).round() / 100_000.0
}

fn simplify_line(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() <= 2 {
        return pts.iter().map(|p| [round4(p[0]), round4(p[1])]).collect();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    dp_step(pts, 0, pts.len() - 1, tol * tol, &mut keep);

    pts.iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, p)| [round4(p[0]), round4(p[1])])
        .collect()
}

fn parse_pts(arr: &[Value]) -> Vec<[f64; 2]> {
    arr.iter()
        .filter_map(|p| {
            let a = p.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
        })
        .collect()
}

fn pts_to_json(pts: &[[f64; 2]]) -> Value {
    Value::Array(pts.iter().map(|p| json!([p[0], p[1]])).collect())
}

fn simplify_ring(arr: &[Value], tol: f64) -> Value {
    let pts = parse_pts(arr);
    let mut simplified = simplify_line(&pts, tol);
    if simplified.len() < 4 && pts.len() >= 4 {
        simplified = pts.iter().map(|p| [round5(p[0]), round5(p[1])]).collect();
    }
    pts_to_json(&simplified)
}

fn simplify_geometry(geom: &mut Value, tol: f64) {
    let Some(obj) = geom.as_object_mut() else {
        return;
    };
    let gtype = obj
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let Some(coords) = obj.get_mut("coordinates") else {
        return;
    };

    match gtype.as_str() {
        "LineString" => {
            if let Some(arr) = coords.as_array() {
                let pts = parse_pts(arr);
                *coords = pts_to_json(&simplify_line(&pts, tol));
            }
        }
        "MultiLineString" => {
            if let Some(lines) = coords.as_array_mut() {
                for line in lines.iter_mut() {
                    if let Some(arr) = line.as_array() {
                        let pts = parse_pts(arr);
                        *line = pts_to_json(&simplify_line(&pts, tol));
                    }
                }
            }
        }
        "Polygon" => {
            if let Some(rings) = coords.as_array_mut() {
                for ring in rings.iter_mut() {
                    if let Some(arr) = ring.as_array() {
                        *ring = simplify_ring(arr, tol);
                    }
                }
            }
        }
        "MultiPolygon" => {
            if let Some(polys) = coords.as_array_mut() {
                for poly in polys.iter_mut() {
                    if let Some(rings) = poly.as_array_mut() {
                        for ring in rings.iter_mut() {
                            if let Some(arr) = ring.as_array() {
                                *ring = simplify_ring(arr, tol);
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn split_js_geojson(raw: &str) -> Result<(&str, Value), String> {
    let marker = "= {";
    let mut search_from = 0;
    while let Some(pos) = raw[search_from..].find(marker) {
        let abs = search_from + pos;
        let json_start = abs + 2; // points to '{'
        let mut json_part = raw[json_start..].trim();
        if let Some(stripped) = json_part.strip_suffix(';') {
            json_part = stripped.trim();
        }
        if let Ok(val) = serde_json::from_str::<Value>(json_part) {
            if val.get("features").is_some() {
                return Ok((raw[..json_start].trim_end(), val));
            }
        }
        search_from = abs + marker.len();
    }
    Err("GeoJSON FeatureCollection not found".to_string())
}

fn bbox_of_coords(val: &Value, bbox: &mut [f64; 4]) {
    let Some(arr) = val.as_array() else { return };
    if arr.len() >= 2 && arr[0].is_f64() && arr[1].is_f64() {
        let lon = arr[0].as_f64().unwrap();
        let lat = arr[1].as_f64().unwrap();
        bbox[0] = bbox[0].min(lat);
        bbox[1] = bbox[1].min(lon);
        bbox[2] = bbox[2].max(lat);
        bbox[3] = bbox[3].max(lon);
    } else {
        for item in arr {
            bbox_of_coords(item, bbox);
        }
    }
}

fn process_file(path: &Path, tol: f64, simplify: bool) -> Result<Value, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let before = raw.len();
    let (prefix, mut val) = split_js_geojson(&raw)?;

    if simplify {
        if let Some(features) = val.get_mut("features").and_then(|v| v.as_array_mut()) {
            for feat in features.iter_mut() {
                if let Some(geom) = feat.get_mut("geometry") {
                    simplify_geometry(geom, tol);
                }
            }
        }
        let compact = serde_json::to_string(&val).map_err(|e| e.to_string())?;
        let out = format!("{} {};\n", prefix, compact);
        let after = out.len();
        fs::write(path, out).map_err(|e| e.to_string())?;
        println!(
            "{}: {} KB -> {} KB ({:.1}% reduction)",
            path.file_name().unwrap().to_string_lossy(),
            before / 1024,
            after / 1024,
            (1.0 - (after as f64 / before as f64)) * 100.0
        );
    }
    Ok(val)
}

fn main() {
    let mut index_entries: Vec<Value> = Vec::new();

    if let Ok(kab) = process_file(Path::new("webgis/data/batas-kabkota.js"), 0.00045, false) {
        if let Some(feats) = kab.get("features").and_then(|v| v.as_array()) {
            for f in feats {
                let p = &f["properties"];
                let nama = p["nama"].as_str().unwrap_or("").trim();
                if nama.is_empty() { continue; }
                let mut bb = [90.0_f64, 180.0, -90.0, -180.0];
                bbox_of_coords(&f["geometry"]["coordinates"], &mut bb);
                if bb[0] <= bb[2] {
                    index_entries.push(json!({
                        "n": nama,
                        "j": "kab",
                        "k": nama,
                        "b": [round5(bb[0]), round5(bb[1]), round5(bb[2]), round5(bb[3])],
                        "p": [round5((bb[0] + bb[2]) / 2.0), round5((bb[1] + bb[3]) / 2.0)]
                    }));
                }
            }
        }
    }

    if let Ok(kec) = process_file(Path::new("webgis/data/batas-kecamatan.js"), 0.00045, true) {
        if let Some(feats) = kec.get("features").and_then(|v| v.as_array()) {
            for f in feats {
                let p = &f["properties"];
                let nama = p["NAMOBJ"].as_str().or_else(|| p["WADMKC"].as_str()).unwrap_or("").trim();
                let kab = p["WADMKK"].as_str().unwrap_or("").trim();
                if nama.is_empty() { continue; }
                let mut bb = [90.0_f64, 180.0, -90.0, -180.0];
                bbox_of_coords(&f["geometry"]["coordinates"], &mut bb);
                if bb[0] <= bb[2] {
                    index_entries.push(json!({
                        "n": nama,
                        "j": "kec",
                        "k": kab,
                        "b": [round5(bb[0]), round5(bb[1]), round5(bb[2]), round5(bb[3])],
                        "p": [round5((bb[0] + bb[2]) / 2.0), round5((bb[1] + bb[3]) / 2.0)]
                    }));
                }
            }
        }
    }

    if let Ok(des) = process_file(Path::new("webgis/data/batas-desakel.js"), 0.00045, true) {
        if let Some(feats) = des.get("features").and_then(|v| v.as_array()) {
            for f in feats {
                let p = &f["properties"];
                let nama = p["NAMOBJ"].as_str().or_else(|| p["WADMKD"].as_str()).unwrap_or("").trim();
                let kec = p["WADMKC"].as_str().unwrap_or("").trim();
                let kab = p["WADMKK"].as_str().unwrap_or("").trim();
                if nama.is_empty() { continue; }
                let mut bb = [90.0_f64, 180.0, -90.0, -180.0];
                bbox_of_coords(&f["geometry"]["coordinates"], &mut bb);
                if bb[0] <= bb[2] {
                    index_entries.push(json!({
                        "n": nama,
                        "j": "des",
                        "c": kec,
                        "k": kab,
                        "b": [round5(bb[0]), round5(bb[1]), round5(bb[2]), round5(bb[3])],
                        "p": [round5((bb[0] + bb[2]) / 2.0), round5((bb[1] + bb[3]) / 2.0)]
                    }));
                }
            }
        }
    }

    let _ = process_file(Path::new("webgis/data/sungai.js"), 0.00035, true);

    let idx_js = format!(
        "window.WILAYAH_INDEX = {};\n",
        serde_json::to_string(&index_entries).unwrap()
    );
    fs::write("webgis/data/wilayah-index.js", &idx_js).expect("write wilayah-index.js");
    println!(
        "wilayah-index.js: {} entries ({} KB)",
        index_entries.len(),
        idx_js.len() / 1024
    );
}
