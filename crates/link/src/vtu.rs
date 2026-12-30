//! Reads the ASCII `.vtu` files FieldCraft writes.
use crate::Result;
use std::collections::HashMap;
use std::path::Path;

#[derive(Default, Debug)]
pub struct Mesh {
    pub points: Vec<[f64; 3]>,
    /// Ten-node tetrahedra: 4 corners, then the middles of edges 01 12 02 03 13 23.
    pub tets: Vec<[usize; 10]>,
    pub(crate) fields: HashMap<String, Vec<f64>>,
}

impl Mesh {
    pub fn read(path: &Path) -> Result<Mesh> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("could not read the results: {e}"))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Mesh> {
        let mut fields = HashMap::new();
        for part in text.split("<DataArray ").skip(1) {
            let (head, rest) = part.split_once('>').ok_or("the results file is damaged")?;
            let name = head.split("Name=\"").nth(1).and_then(|s| s.split('"').next()).ok_or("the results file is damaged")?;
            let body = rest.split('<').next().unwrap_or("");
            let numbers = body.split_ascii_whitespace().map(str::parse).collect::<std::result::Result<Vec<f64>, _>>()
                .map_err(|e| format!("the results file is damaged at {name}: {e}"))?;
            fields.insert(name.to_string(), numbers);
        }
        let mut take = |n: &str| fields.remove(n).ok_or_else(|| format!("the results have no {n}"));
        let points: Vec<[f64; 3]> = take("Points")?.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
        let nodes = take("connectivity")?;
        if take("types")?.iter().any(|&t| t != 24.0) {
            return Err("the results are not on a ten-node tetrahedral mesh".into());
        }
        let tets: Vec<[usize; 10]> = nodes.chunks_exact(10).map(|c| std::array::from_fn(|i| c[i] as usize)).collect();
        if tets.iter().flatten().any(|&n| n >= points.len()) {
            return Err("the results file is damaged: a missing point".into());
        }
        Ok(Mesh { points, tets, fields })
    }

    pub fn scalar(&self, name: &str) -> Result<&[f64]> {
        self.fields.get(name).filter(|f| f.len() == self.points.len()).map(Vec::as_slice).ok_or_else(|| format!("the results have no {name}"))
    }

    pub fn vector(&self, name: &str) -> Result<Vec<[f64; 3]>> {
        self.fields.get(name).filter(|f| f.len() == 3 * self.points.len())
            .map(|f| f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
            .ok_or_else(|| format!("the results have no {name}"))
    }

    /// Largest principal stress at each point.
    pub fn tension(&self) -> Result<Vec<f64>> {
        let s = self.fields.get("stress").filter(|f| f.len() == 6 * self.points.len()).ok_or("the results have no stress")?;
        Ok(s.chunks_exact(6).map(|c| max_principal([c[0], c[1], c[2], c[3], c[4], c[5]])).collect())
    }

    /// Stress components xx yy zz xy yz xz at the point nearest to `at`.
    pub fn stress_near(&self, at: [f64; 3]) -> Option<[f64; 6]> {
        let s = self.fields.get("stress")?;
        let i = self.nearest(at)?;
        s.get(6 * i..6 * i + 6).map(|c| std::array::from_fn(|k| c[k]))
    }

    pub fn nearest(&self, at: [f64; 3]) -> Option<usize> {
        (0..self.points.len()).min_by(|&a, &b| crate::tools::dist(self.points[a], at).total_cmp(&crate::tools::dist(self.points[b], at)))
    }

    /// Outer skin: six-node triangles (corners, then middles of 01 12 20) facing outward.
    pub fn skin(&self) -> Vec<[usize; 6]> {
        const FACES: [[usize; 6]; 4] = [[0, 2, 1, 6, 5, 4], [0, 1, 3, 4, 8, 7], [1, 2, 3, 5, 9, 8], [0, 3, 2, 7, 9, 6]];
        let mut seen: HashMap<[usize; 3], Option<[usize; 6]>> = HashMap::new();
        for t in &self.tets {
            for f in FACES {
                let tri = f.map(|i| t[i]);
                let mut key = [tri[0], tri[1], tri[2]];
                key.sort_unstable();
                seen.entry(key).and_modify(|e| *e = None).or_insert(Some(tri));
            }
        }
        let mut out: Vec<_> = seen.into_values().flatten().collect();
        out.sort_unstable();
        out
    }
}

/// Largest eigenvalue of a symmetric stress tensor (xx yy zz xy yz xz).
pub fn max_principal([x, y, z, xy, yz, xz]: [f64; 6]) -> f64 {
    let mean = (x + y + z) / 3.0;
    let off = xy * xy + yz * yz + xz * xz;
    let p = (((x - mean).powi(2) + (y - mean).powi(2) + (z - mean).powi(2) + 2.0 * off) / 6.0).sqrt();
    if p < 1e-300 {
        return mean;
    }
    let [a, b, c, d, e, f] = [(x - mean) / p, (y - mean) / p, (z - mean) / p, xy / p, yz / p, xz / p];
    let half_det = (a * (b * c - e * e) - d * (d * c - e * f) + f * (d * e - b * f)) / 2.0;
    mean + 2.0 * p * (half_det.clamp(-1.0, 1.0).acos() / 3.0).cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn principal_stress() {
        assert!((max_principal([10.0, 0.0, 0.0, 0.0, 0.0, 0.0]) - 10.0).abs() < 1e-9);
        assert!((max_principal([0.0, 0.0, 0.0, 7.0, 0.0, 0.0]) - 7.0).abs() < 1e-9);
        assert!((max_principal([-5.0; 6].map(|v| v)) - 0.0).abs() < 1e-6);
        assert!((max_principal([-3.0, -3.0, -3.0, 0.0, 0.0, 0.0]) + 3.0).abs() < 1e-9);
    }
}
