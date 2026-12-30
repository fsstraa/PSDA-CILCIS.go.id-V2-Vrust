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

fn simplify_line(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    dp_step(pts, 0, pts.len() - 1, tol * tol, &mut keep);

    pts.iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, p)| [round5(p[0]), round5(p[1])])
        .collect()
}

fn round5(v: f64) -> f64 {
    (v * 100_000.0).round() / 100_000.0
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

fn simplify_js_geojson(path: &Path, tol: f64) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let before = raw.len();

    let json_start = raw
        .find("{\"type\"")
        .ok_or_else(|| format!("No GeoJSON found in {}", path.display()))?;
    let prefix = raw[..json_start].trim_end();
    let mut json_part = raw[json_start..].trim();
    if let Some(stripped) = json_part.strip_suffix(';') {
        json_part = stripped.trim();
    }

    let mut val: Value = serde_json::from_str(json_part).map_err(|e| e.to_string())?;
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
    Ok(())
}

fn main() {
    let targets = [
        ("webgis/data/batas-kabkota.js", 0.00045),
        ("webgis/data/batas-kecamatan.js", 0.00025),
        ("webgis/data/batas-desakel.js", 0.00018),
        ("webgis/data/sungai.js", 0.00022),
    ];

    for (rel, tol) in targets {
        let path = Path::new(rel);
        if path.exists() {
            if let Err(e) = simplify_js_geojson(path, tol) {
                eprintln!("Error on {}: {}", rel, e);
            }
        }
    }
}
