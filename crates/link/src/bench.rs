//! Textbook problems, sent the whole way round: part built in SolidCraft, STEP copy, FieldCraft, results read back.
use crate::Result;
use crate::job::{FaceRef, Job, Load, StudyKind, Thermal, Transient};
use crate::study::{Solved, run};
use crate::tools::{Part, Tools, write};
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub struct Case {
    pub name: &'static str,
    pub expected: f64,
    pub got: f64,
    pub unit: &'static str,
    /// Largest accepted error, as a fraction.
    pub limit: f64,
}

impl Case {
    pub fn error(&self) -> f64 {
        (self.got - self.expected) / self.expected
    }
    pub fn passed(&self) -> bool {
        self.error().abs() <= self.limit
    }
}

pub fn table(cases: &[Case]) -> String {
    let mut t = String::from("| Check | Textbook | This tool | Error | Limit | |\n|---|---|---|---|---|---|\n");
    for c in cases {
        t += &format!("| {} | {:.5} {} | {:.5} {} | {:+.2} % | {:.1} % | {} |\n", c.name, c.expected, c.unit, c.got, c.unit, c.error() * 100.0, c.limit * 100.0, if c.passed() { "pass" } else { "FAIL" });
    }
    t
}

struct Bench<'a> {
    tools: &'a Tools,
    dir: PathBuf,
}

const E: f64 = 210_000.0;
const K: f64 = 50.0;

impl Bench<'_> {
    /// A length × width × height block with its corner at the origin, optionally with a hole through it.
    fn block(&self, name: &str, size: [f64; 3], hole: Option<f64>) -> Result<(String, Part)> {
        let sc = self.dir.join(format!("{name}.sc"));
        self.tools.cad(None, Some(&sc), "solid.box", json!({"length": size[0], "width": size[1], "height": size[2]}))?;
        if let Some(d) = hole {
            self.tools.cad(Some(&sc), Some(&sc), "solid.cylinder", json!({"base": [size[0] / 2.0, size[1] / 2.0, -1.0], "diameter": d, "height": size[2] + 2.0, "operation": "cut"}))?;
        }
        let file = format!("{name}.step");
        let step = self.dir.join(&file);
        self.tools.cad(Some(&sc), None, "file.export", json!({"path": step}))?;
        let part = Part::read(self.tools, &step)?;
        Ok((file, part))
    }

    fn solve(&self, id: &str, study: StudyKind, step: &str, material: &str, change: impl FnOnce(&mut Job)) -> Result<Solved> {
        let base: Value = json!({"id": id, "study": study, "step_file": step, "material": material, "check_mesh": false});
        let mut job: Job = serde_json::from_value(base).map_err(|e| e.to_string())?;
        change(&mut job);
        run(self.tools, &job, &self.dir).map_err(|e| format!("{id}: {e}"))
    }
}

/// The face of a block at one end of an axis.
fn end(p: &Part, axis: usize, far: bool) -> Vec<FaceRef> {
    let at = if far { p.max[axis] } else { p.min[axis] };
    p.faces.iter().filter(|f| (f.centroid[axis] - at).abs() < 1e-6).cloned().collect()
}

pub fn all(tools: &Tools, dir: &Path) -> Result<Vec<Case>> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // "plain" has no sideways squeeze, which makes the clamped-end textbook answers exact.
    let own = |id: &str, nu: f64| json!({"id": id, "name": id, "young": E, "poisson": nu, "density": 7.85, "strength": 235.0, "conductivity": K, "specific_heat": 460.0, "expansion": 1.2e-5, "source": "test"});
    write(&dir.join("my_materials.json"), json!([own("plain", 0.0), own("steel", 0.3)]).to_string())?;
    let b = Bench { tools, dir: dir.to_path_buf() };
    let mut out = Vec::new();
    let mut add = |name, expected, got: Option<f64>, unit, limit| out.push(Case { name, expected, got: got.unwrap_or(f64::NAN), unit, limit });

    let (l, h) = (200.0, 10.0);
    let (bar, p) = b.block("bar", [l, h, h], None)?;
    let (area, inertia, rho) = (h * h, h.powi(4) / 12.0, 7.85e-9);
    let (root, tip) = (end(&p, 0, false), end(&p, 0, true));

    let s = b.solve("axial", StudyKind::Stress, &bar, "plain", |j| {
        j.fixed = root.clone();
        j.loads = vec![Load::Force { faces: tip.clone(), vector: [1000.0, 0.0, 0.0] }];
    })?;
    add("Bar pulled with 1000 N: stretch", 1000.0 * l / (E * area), s.outcome.movement, "mm", 0.005);
    add("Bar pulled with 1000 N: stress", 1000.0 / area, s.outcome.stress, "MPa", 0.005);
    add("Bar pulled with 1000 N: push back at the support", 1000.0, s.outcome.reaction.map(|r| -r[0]), "N", 0.001);

    // Timoshenko beam, so the small extra give from shear is in the expected value.
    let g = E / 2.6;
    let bend = 100.0 * l.powi(3) / (3.0 * E * inertia) + 100.0 * l / (5.0 / 6.0 * g * area);
    let mut last = None;
    for (name, size, limit) in [("Cantilever, 100 N at the tip: droop, 10 mm mesh", 10.0, 0.02), ("Cantilever, 100 N at the tip: droop, 5 mm mesh", 5.0, 0.01), ("Cantilever, 100 N at the tip: droop, 2.5 mm mesh", 2.5, 0.005)] {
        let s = b.solve("cantilever", StudyKind::Stress, &bar, "steel", |j| {
            j.mesh_size = size;
            j.fixed = root.clone();
            j.loads = vec![Load::Force { faces: tip.clone(), vector: [0.0, 0.0, -100.0] }];
        })?;
        add(name, bend, s.outcome.movement, "mm", limit);
        last = Some(s);
    }
    let s = last.ok_or("no mesh")?;
    // At the stressed top edge near mid-length; the textbook value is taken at the point actually read.
    let at = s.mesh.nearest([l / 2.0, h / 2.0, h]).ok_or("no points")?;
    let q = s.mesh.points[at];
    add("Cantilever: stress at mid-length, top", 100.0 * (l - q[0]) * (q[2] - h / 2.0) / inertia, s.mesh.stress_near(q).map(|t| t[0]), "MPa", 0.02);

    let s = b.solve("push", StudyKind::Stress, &bar, "plain", |j| {
        j.fixed = root.clone();
        j.loads = vec![Load::Push { faces: tip.clone(), newtons: 1000.0 }];
    })?;
    add("Push into the end face, 1000 N: push back", 1000.0, s.outcome.reaction.map(|r| r[0]), "N", 0.001);

    let s = b.solve("weight", StudyKind::Stress, &bar, "plain", |j| {
        j.fixed = root.clone();
        j.loads = vec![Load::Weight { direction: [1.0, 0.0, 0.0] }];
    })?;
    add("Bar hanging under its own weight: stretch", rho * 9806.65 * l * l / (2.0 * E), s.outcome.movement, "mm", 0.005);

    // Peterson's stress concentration for a central hole, d/W = 0.2, on the net section. The formula is for a flat
    // sheet; "plain" (no sideways squeeze) makes it exact for a thick one, where steel's middle layer
    // really is about 3 % higher.
    let (plate, pp) = b.block("plate", [200.0, 50.0, 5.0], Some(10.0))?;
    let r: f64 = 0.2;
    let kt = 3.0 - 3.14 * r + 3.667 * r * r - 1.527 * r.powi(3);
    let s = b.solve("hole", StudyKind::Stress, &plate, "plain", |j| {
        j.mesh_size = 2.5;
        j.curve_angle = 6.0;
        j.fixed = end(&pp, 0, false);
        j.loads = vec![Load::Force { faces: end(&pp, 0, true), vector: [10_000.0, 0.0, 0.0] }];
    })?;
    let peak = (0..s.mesh.points.len()).filter(|&i| (s.mesh.points[i][0] - 100.0).abs() < 10.0).filter_map(|i| s.mesh.stress_near(s.mesh.points[i])).map(|t| t[0]).reduce(f64::max);
    add("Plate with a hole: peak stress at the hole", kt * 10_000.0 / (40.0 * 5.0), peak, "MPa", 0.02);

    let s = b.solve("vibration", StudyKind::Vibration, &bar, "steel", |j| j.fixed = root.clone())?;
    let f = |bl: f64| bl * bl / (2.0 * PI * l * l) * (E * inertia / (rho * area)).sqrt();
    add("Cantilever: first bending frequency", f(1.875104), s.outcome.frequencies.first().copied(), "Hz", 0.01);
    add("Cantilever: second bending frequency", f(4.694091), s.outcome.frequencies.get(2).copied(), "Hz", 0.03);

    let s = b.solve("buckling", StudyKind::Buckling, &bar, "steel", |j| {
        j.fixed = root.clone();
        j.loads = vec![Load::Force { faces: tip.clone(), vector: [-1000.0, 0.0, 0.0] }];
    })?;
    add("Column, one end free: buckling load", PI * PI * E * inertia / (4.0 * l * l), s.outcome.buckling_factors.first().map(|f| f * 1000.0), "N", 0.01);

    let hot_cold = |j: &mut Job| {
        j.thermal = vec![Thermal::Power { faces: root.clone(), watts: 2.0 }, Thermal::Temperature { faces: tip.clone(), celsius: 20.0 }];
    };
    let s = b.solve("conduction", StudyKind::Heat, &bar, "steel", hot_cold)?;
    add("2 W through the bar: hot end above cold end", 2000.0 * l / (K * area), s.outcome.hottest.zip(s.outcome.coldest).map(|(a, c)| a - c), "°C", 0.002);

    let film = 200.0;
    let s = b.solve("air", StudyKind::Heat, &bar, "steel", |j| {
        j.thermal = vec![Thermal::Power { faces: root.clone(), watts: 0.5 }, Thermal::Air { faces: tip.clone(), film, celsius: 25.0 }];
    })?;
    add("0.5 W in, air on the far end: hot end", 25.0 + 500.0 / (film / 1000.0 * area) + 500.0 * l / (K * area), s.outcome.hottest, "°C", 0.002);

    // Sudden end temperature on a long bar: T = 100 erfc(x / (2 sqrt(alpha t))).
    let s = b.solve("warmup", StudyKind::Heat, &bar, "steel", |j| {
        j.thermal = vec![Thermal::Temperature { faces: root.clone(), celsius: 100.0 }];
        j.transient = Some(Transient { seconds: 60.0, steps: 240, start_celsius: 0.0 });
    })?;
    let at = s.mesh.nearest([30.0, 5.0, 5.0]).ok_or("no points")?;
    let alpha = K / (7.85e-9 * 460e6);
    let x = s.mesh.points[at][0] / (2.0 * (alpha * 60.0).sqrt());
    add("Warming up for 60 s: temperature 30 mm in", 100.0 * erfc(x), Some(s.mesh.scalar("temperature")?[at]), "°C", 0.02);

    let s = b.solve("heatstress", StudyKind::HeatStress, &bar, "plain", |j| {
        j.fixed = root.iter().chain(&tip).cloned().collect();
        j.thermal = vec![Thermal::Temperature { faces: root.iter().chain(&tip).cloned().collect(), celsius: 120.0 }];
    })?;
    // Without sideways squeeze the sides stay free, so the middle carries E * expansion * 100.
    let at = s.mesh.nearest([l / 2.0, h / 2.0, h / 2.0]).ok_or("no points")?;
    add("Heated 100 °C between two walls: squeeze", E * 1.2e-5 * 100.0, s.mesh.stress_near(s.mesh.points[at]).map(|t| -t[0]), "MPa", 0.01);
    Ok(out)
}

/// Complementary error function, by its integral.
fn erfc(x: f64) -> f64 {
    let n = 2000;
    let h = x / n as f64;
    let f = |i: usize| (-(i as f64 * h).powi(2)).exp();
    let sum: f64 = (0..=n).map(|i| f(i) * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }).sum();
    1.0 - 2.0 / PI.sqrt() * sum * h / 3.0
}
