//! Coloured result model. SolidCraft shows one colour per body and no vertex colours, so the skin is
//! cut along the band limits and each band becomes its own named, coloured body: the names are the legend.
use crate::Result;
use crate::vtu::Mesh;
use serde_json::json;

pub const BANDS: usize = 10;
const COLOURS: [[f64; 3]; BANDS] = [
    [0.10, 0.15, 0.75], [0.10, 0.45, 0.95], [0.10, 0.75, 0.90], [0.10, 0.80, 0.60], [0.25, 0.80, 0.20],
    [0.65, 0.88, 0.15], [0.98, 0.90, 0.10], [0.98, 0.65, 0.10], [0.95, 0.35, 0.10], [0.80, 0.05, 0.05],
];

#[derive(Clone, Copy)]
struct Corner {
    at: [f64; 3],
    value: f64,
}

/// Keeps the part of a polygon where `sign * (value - limit) >= 0`.
fn clip(poly: &[Corner], limit: f64, sign: f64) -> Vec<Corner> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (sign * (a.value - limit), sign * (b.value - limit));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let t = da / (da - db);
            out.push(Corner { at: std::array::from_fn(|k| a.at[k] + t * (b.at[k] - a.at[k])), value: limit });
        }
    }
    out
}

/// Triangles of each band; the bands together cover the whole skin.
fn bands(mesh: &Mesh, values: &[f64], moved: &[[f64; 3]], lo: f64, hi: f64) -> Vec<Vec<[[f64; 3]; 3]>> {
    let skin = mesh.skin();
    let fine = skin.len() < 60_000;
    let step = (hi - lo) / BANDS as f64;
    let mut out = vec![Vec::new(); BANDS];
    for t in skin {
        let small: &[[usize; 3]] = if fine { &[[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]] } else { &[[0, 1, 2]] };
        for s in small {
            let tri = s.map(|i| Corner { at: moved[t[i]], value: values[t[i]].clamp(lo, hi) });
            let (min, max) = (tri.iter().map(|c| c.value).fold(f64::MAX, f64::min), tri.iter().map(|c| c.value).fold(f64::MIN, f64::max));
            let band = |v: f64| if step > 0.0 { (((v - lo) / step) as usize).min(BANDS - 1) } else { 0 };
            for b in band(min)..=band(max) {
                let mut poly = tri.to_vec();
                if b > band(min) {
                    poly = clip(&poly, lo + step * b as f64, 1.0);
                }
                if b < band(max) {
                    poly = clip(&poly, lo + step * (b + 1) as f64, -1.0);
                }
                for k in 1..poly.len().saturating_sub(1) {
                    out[b].push([poly[0].at, poly[k].at, poly[k + 1].at]);
                }
            }
        }
    }
    out
}

pub fn glb(mesh: &Mesh, values: &[f64], shift: Option<(&[[f64; 3]], f64)>, title: &str, unit: &str) -> Result<Vec<u8>> {
    let moved: Vec<[f64; 3]> = match shift {
        Some((u, scale)) => mesh.points.iter().zip(u).map(|(p, d)| std::array::from_fn(|k| p[k] + scale * d[k])).collect(),
        None => mesh.points.clone(),
    };
    let mut on_skin = vec![false; values.len()];
    mesh.skin().iter().flatten().for_each(|&n| on_skin[n] = true);
    let shown = || values.iter().zip(&on_skin).filter(|(_, s)| **s).map(|(v, _)| *v);
    let (lo, hi) = (shown().fold(f64::MAX, f64::min), shown().fold(f64::MIN, f64::max));
    if !(lo.is_finite() && hi.is_finite()) {
        return Err("the results hold no usable numbers".into());
    }
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut meshes, mut nodes, mut mats) = (vec![], vec![], vec![], vec![], vec![]);
    for (b, tris) in bands(mesh, values, &moved, lo, hi).into_iter().enumerate().filter(|(_, t)| !t.is_empty()) {
        let start = bin.len();
        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in tris.iter().flatten() {
            for k in 0..3 {
                let v = (p[k] / 1000.0) as f32;
                min[k] = min[k].min(v);
                max[k] = max[k].max(v);
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
        let step = (hi - lo) / BANDS as f64;
        let name = format!("{title} {} to {} {unit}", short(lo + step * b as f64), short(lo + step * (b + 1) as f64));
        let i = views.len();
        views.push(json!({"buffer": 0, "byteOffset": start, "byteLength": bin.len() - start, "target": 34962}));
        accessors.push(json!({"bufferView": i, "componentType": 5126, "count": tris.len() * 3, "type": "VEC3", "min": min, "max": max}));
        let [r, g, bl] = COLOURS[b].map(|c: f64| c.powf(2.2));
        mats.push(json!({"name": name, "doubleSided": true, "pbrMetallicRoughness": {"baseColorFactor": [r, g, bl, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.7}}));
        meshes.push(json!({"name": name, "primitives": [{"attributes": {"POSITION": i}, "material": i}]}));
        nodes.push(json!({"name": name, "mesh": i}));
    }
    let head = json!({
        "asset": {"version": "2.0", "generator": "solidcraft-analysis"}, "scene": 0,
        "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}], "nodes": nodes, "meshes": meshes, "materials": mats,
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": bin.len()}],
    });
    let mut text = head.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    for v in [2, total as u32, text.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    Ok(out)
}

/// Three figures, without needless zeros.
pub fn short(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v == 0.0 { "0".into() } else { "?".into() };
    }
    let digits = (2 - v.abs().log10().floor() as i32).clamp(0, 9) as usize;
    let text = format!("{v:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(t: &[[f64; 3]; 3]) -> f64 {
        let u: [f64; 3] = std::array::from_fn(|k| t[1][k] - t[0][k]);
        let v: [f64; 3] = std::array::from_fn(|k| t[2][k] - t[0][k]);
        ((u[1] * v[2] - u[2] * v[1]).powi(2) + (u[2] * v[0] - u[0] * v[2]).powi(2) + (u[0] * v[1] - u[1] * v[0]).powi(2)).sqrt() / 2.0
    }
    #[test]
    fn bands_cover_the_skin_exactly_once() {
        let c = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut p = c.to_vec();
        for (a, b) in [(0, 1), (1, 2), (0, 2), (0, 3), (1, 3), (2, 3)] {
            p.push(std::array::from_fn(|k| (c[a][k] + c[b][k]) / 2.0f64));
        }
        let mesh = Mesh { points: p.clone(), tets: vec![std::array::from_fn(|i| i)], ..Default::default() };
        let v: Vec<f64> = p.iter().map(|q| q[0] + 2.0 * q[1] + 0.3 * q[2]).collect();
        let total: f64 = bands(&mesh, &v, &p, 0.0, 2.0).iter().flatten().map(area).sum();
        assert!((total - (1.5 + 3f64.sqrt() / 2.0)).abs() < 1e-9, "{total}");
        // every value in a flat field still draws
        assert_eq!(bands(&mesh, &[1.0; 10], &p, 1.0, 1.0)[0].len(), 16);
    }
    #[test]
    fn short_numbers() {
        assert_eq!([short(0.0), short(1234.6), short(0.01234), short(10.0), short(100.0), short(-2.5)], ["0", "1235", "0.0123", "10", "100", "-2.5"]);
    }
}
