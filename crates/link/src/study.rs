//! Turns a job into a FieldCraft model, solves it, and checks the answer.
use crate::Result;
use crate::job::{FaceRef, Job, Load, StudyKind, Thermal};
use crate::materials::{self, Material};
use crate::tools::{Part, Tools, dist, vec3};
use crate::vtu::Mesh;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Temperature at which the part is stress-free, °C.
pub const ROOM: f64 = 20.0;

/// Numbers the solver may hold while solving, 8 bytes each: about 8 GB.
const MOST_MEMORY: u64 = 1_000_000_000;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    pub elements: u64,
    pub mesh_size: f64,
    /// Largest movement, mm.
    pub movement: Option<f64>,
    /// Largest von Mises stress and largest pull (principal stress), MPa.
    pub stress: Option<f64>,
    pub stress_at: Option<[f64; 3]>,
    pub tension: Option<f64>,
    /// Largest von Mises stress further than 1.5 elements from a held face.
    pub stress_away_from_supports: Option<f64>,
    pub margin: Option<f64>,
    pub fatigue_margin: Option<f64>,
    /// N: what was applied, and what the supports push back with.
    pub applied: Option<[f64; 3]>,
    pub reaction: Option<[f64; 3]>,
    pub frequencies: Vec<f64>,
    pub buckling_factors: Vec<f64>,
    pub hottest: Option<f64>,
    pub coldest: Option<f64>,
    /// How far the main answer moved between the two meshes, as a fraction.
    pub mesh_change: Option<f64>,
    pub notes: Vec<String>,
}

pub struct Solved {
    pub outcome: Outcome,
    pub mesh: Mesh,
    pub material: Material,
    /// The solver's own model, for opening in FieldCraft.
    pub model: PathBuf,
}

/// The number whose change with the mesh is reported.
pub fn headline(kind: StudyKind, o: &Outcome) -> Option<f64> {
    match kind {
        StudyKind::Stress | StudyKind::HeatStress => o.stress,
        StudyKind::Vibration => o.frequencies.first().copied(),
        StudyKind::Buckling => o.buckling_factors.first().copied(),
        StudyKind::Heat => o.hottest.zip(o.coldest).map(|(h, c)| h - c),
    }
}

pub fn run(tools: &Tools, job: &Job, folder: &Path) -> Result<Solved> {
    let material = materials::find(&job.material, folder)?;
    let step = std::path::absolute(folder.join(&job.step_file)).map_err(|e| e.to_string())?;
    let part = Part::read(tools, &step)?;
    let size = if job.mesh_size > 0.0 { job.mesh_size } else { choose_size(&part) };
    let mut solved = solve(tools, job, &material, &part, &step, folder, (size, job.curve_angle))?;
    if job.check_mesh {
        match solve(tools, job, &material, &part, &step, folder, (size * 0.65, job.curve_angle * 0.65)) {
            Ok(mut fine) => {
                let (a, b) = (headline(job.study, &solved.outcome), headline(job.study, &fine.outcome));
                fine.outcome.mesh_change = a.zip(b).filter(|(_, b)| b.abs() > 1e-12).map(|(a, b)| (b - a) / b);
                solved = fine;
            }
            Err(e) => solved.outcome.notes.push(format!("The second, finer solve did not finish, so the mesh is unchecked: {e}")),
        }
    }
    Ok(solved)
}

/// About one quadratic element through the typical wall, within sensible limits.
fn choose_size(p: &Part) -> f64 {
    let wall = 2.0 * p.volume / p.area;
    let affordable = (40.0 * p.volume / 60_000.0).cbrt();
    wall.clamp(p.diagonal() / 60.0, p.diagonal() / 12.0).max(affordable)
}

struct Script(Vec<Value>);
impl Script {
    fn add(&mut self, command: &str, params: Value) -> usize {
        self.0.push(json!({"command": command, "params": params}));
        self.0.len() - 1
    }
    fn faces(&mut self, set: &str, body: &str, faces: &[usize]) {
        let g: Vec<Value> = faces.iter().map(|i| json!({"body": body, "face": format!("F1:face:{i}")})).collect();
        self.add("model.set.create", json!({"name": set, "geometry": g}));
    }
}

fn numbers(part: &Part, faces: &[FaceRef]) -> Result<Vec<usize>> {
    if faces.is_empty() {
        return Err("a load has no faces".into());
    }
    faces.iter().map(|f| part.find(f)).collect()
}

fn solve(tools: &Tools, job: &Job, mat: &Material, part: &Part, step_file: &Path, folder: &Path, (size, angle): (f64, f64)) -> Result<Solved> {
    use StudyKind::*;
    if job.study != Heat && job.fixed.is_empty() {
        return Err("pick at least one face that is held, or the part would drift away".into());
    }
    let path = |ext: &str| folder.join(format!("{}.{ext}", job.id));
    let text = |p: &Path| std::path::absolute(p).map(|p| p.to_string_lossy().replace('\\', "/")).map_err(|e| e.to_string());
    let body = part.body.as_str();
    let mut s = Script(Vec::new());
    s.add("model.units", json!({"system": "mm-t-s-N-MPa"}));
    s.add("geometry.open", json!({"path": text(step_file)?}));
    let bodies = s.add("geometry.bodies", json!({}));
    let meshed = s.add("mesh.tet.generate", json!({"body": body, "size": size, "order": "quadratic", "curvature_angle": angle.clamp(3.0, 90.0)}));
    s.add("model.set.create", json!({"name": "all", "geometry": [{"body": body}]}));
    let mut thermal = serde_json::Map::new();
    for (key, v) in [("conductivity", mat.conductivity), ("specific_heat", mat.specific_heat.map(|c| c * 1e6)), ("expansion", mat.expansion)] {
        if let Some(v) = v {
            thermal.insert(key.into(), json!(v));
        }
    }
    thermal.insert("reference_temperature".into(), json!(ROOM));
    s.add("model.material.create", json!({"name": "material", "elastic": {"type": "isotropic", "young": mat.young, "poisson": mat.poisson}, "density": mat.density * 1e-9, "thermal": thermal}));
    s.add("model.section.create", json!({"name": "solid", "set": "all", "material": "material", "kind": {"type": "solid"}}));

    let (mut held, mut loads) = (Vec::new(), Vec::new());
    if job.study != Heat {
        s.faces("held", body, &numbers(part, &job.fixed)?);
        s.add("model.boundary_condition.create", json!({"name": "held", "type": "fixed", "target": {"set": "held"}}));
        held.push("held".to_string());
    }
    if matches!(job.study, Stress | Buckling | HeatStress) {
        for (i, load) in job.loads.iter().enumerate() {
            let name = format!("load{i}");
            let mut on = |faces: &[FaceRef]| -> Result<f64> {
                let f = numbers(part, faces)?;
                s.faces(&name, body, &f);
                Ok(f.iter().map(|&i| part.faces[i].area).sum())
            };
            let params = match load {
                Load::Force { faces, vector } => {
                    on(faces)?;
                    json!({"name": name, "type": "force", "target": {"set": name}, "vector": vector})
                }
                Load::Push { faces, newtons } => json!({"name": name, "type": "pressure", "magnitude": newtons / on(faces)?, "set": name}),
                Load::Pressure { faces, mpa } => {
                    on(faces)?;
                    json!({"name": name, "type": "pressure", "set": name, "magnitude": mpa})
                }
                Load::Weight { direction: d } => {
                    let len = dist(*d, [0.0; 3]);
                    if len == 0.0 {
                        return Err("the weight needs a direction".into());
                    }
                    json!({"name": name, "type": "gravity", "acceleration": d.map(|c| c / len * 9806.65)})
                }
            };
            s.add("model.load.create", params);
            loads.push(name);
        }
        if loads.is_empty() && job.study != HeatStress {
            return Err("add a load first".into());
        }
    }
    if matches!(job.study, Heat | HeatStress) {
        if mat.conductivity.is_none() || (job.study == HeatStress && mat.expansion.is_none()) {
            return Err(format!("{} has no heat values", mat.name));
        }
        let mut used: Vec<usize> = Vec::new();
        for t in &job.thermal {
            if let Thermal::Temperature { faces, .. } | Thermal::Power { faces, .. } | Thermal::Air { faces, .. } = t
                && !faces.is_empty()
            {
                used.extend(numbers(part, faces)?);
            }
        }
        let mut anchored = false;
        for (i, t) in job.thermal.iter().enumerate() {
            let name = format!("heat{i}");
            match t {
                Thermal::Temperature { faces, celsius } => {
                    s.faces(&name, body, &numbers(part, faces)?);
                    s.add("model.boundary_condition.create", json!({"name": name, "type": "temperature", "target": {"set": name}, "value": celsius}));
                    held.push(name);
                    anchored = true;
                }
                Thermal::Power { faces, watts } => {
                    let f = numbers(part, faces)?;
                    let area: f64 = f.iter().map(|&i| part.faces[i].area).sum();
                    s.faces(&name, body, &f);
                    s.add("model.load.create", json!({"name": name, "type": "surface_flux", "set": name, "flux": watts * 1000.0 / area}));
                    loads.push(name);
                }
                Thermal::Air { faces, film, celsius } => {
                    let f = if faces.is_empty() { (0..part.faces.len()).filter(|i| !used.contains(i)).collect() } else { numbers(part, faces)? };
                    s.faces(&name, body, &f);
                    s.add("model.load.create", json!({"name": name, "type": "convection", "set": name, "film": film / 1000.0, "sink": celsius}));
                    loads.push(name);
                    anchored |= *film > 0.0;
                }
            }
        }
        if !anchored && job.transient.is_none() {
            return Err("the heat has nowhere to go: give a face a temperature, or add air cooling".into());
        }
    }
    let procedure = match job.study {
        Stress => json!({"type": "static"}),
        Vibration => json!({"type": "frequency", "modes": job.modes.clamp(1, 30)}),
        Buckling => json!({"type": "buckle", "modes": 3}),
        HeatStress => json!({"type": "coupled_temperature_displacement"}),
        Heat => match job.transient {
            Some(t) if t.seconds > 0.0 && t.steps > 0 => json!({"type": "heat_transfer", "transient": {"end_time": t.seconds, "increment": t.seconds / t.steps as f64, "initial_temperature": t.start_celsius}}),
            Some(_) => return Err("the warm-up time has to be more than zero".into()),
            None => json!({"type": "heat_transfer"}),
        },
    };
    s.add("model.step.create", json!({"name": "Study", "procedure": procedure, "boundary_conditions": held, "loads": loads}));
    let command = match job.study {
        Stress | HeatStress => "solve.static",
        Vibration => "solve.frequency",
        Buckling => "solve.buckle",
        Heat => "solve.heat",
    };
    let solved = s.add(command, json!({"step": "Study", "max_factor_entries": MOST_MEMORY}));
    let results = path("vtu");
    s.add("results.export.vtu", json!({"step": "Study", "path": text(&results)?}));
    let model = path("fc");
    // The coarser mesh's model, which FieldCraft would otherwise keep as a backup.
    let _ = std::fs::remove_file(&model);
    s.add("file.save_as", json!({"path": text(&model)?}));
    let replies = tools.solve(&s.0, &path("script.json"))?;
    same_faces(part, &replies[bodies])?;
    let mesh = Mesh::read(&results)?;
    let _ = std::fs::remove_file(&results);

    let answer = &replies[solved];
    let mut o = Outcome { elements: replies[meshed]["elements"].as_u64().unwrap_or(0), mesh_size: size, ..Default::default() };
    if matches!(job.study, Stress | HeatStress) {
        stresses(&mut o, &mesh, mat, size)?;
        o.applied = vec3(&answer["applied_total"]);
        o.reaction = vec3(&answer["reaction_total"]);
        if let Some((a, r)) = o.applied.zip(o.reaction) {
            let gap = dist(a, r.map(|v| -v));
            if gap > 1e-3 * dist(a, [0.0; 3]).max(1e-6) && gap > 1e-3 {
                return Err(format!("the supports do not balance the load (off by {gap:.3} N), so this answer cannot be trusted"));
            }
        }
        if job.study == Stress && mat.family != materials::Family::Resin {
            o.fatigue_margin = o.stress.and_then(|v| materials::fatigue_margin_zero_to_full(mat, v));
        }
    }
    if matches!(job.study, Heat | HeatStress) {
        let t = mesh.scalar("temperature")?;
        o.hottest = t.iter().copied().reduce(f64::max);
        o.coldest = t.iter().copied().reduce(f64::min);
    }
    let modes = |key: &str| answer["modes"].as_array().into_iter().flatten().filter_map(|m| m[key].as_f64()).collect::<Vec<_>>();
    if job.study == Vibration {
        o.frequencies = modes("frequency");
        if o.frequencies.is_empty() {
            return Err("the solver found no vibration modes".into());
        }
    }
    if job.study == Buckling {
        o.buckling_factors = modes("load_factor");
        if o.buckling_factors.is_empty() {
            return Err("the solver found no buckling load; this load may only pull on the part".into());
        }
    }
    Ok(Solved { outcome: o, mesh, material: mat.clone(), model })
}

fn stresses(o: &mut Outcome, mesh: &Mesh, mat: &Material, size: f64) -> Result<()> {
    let vm = mesh.scalar("von_mises")?;
    let moved = mesh.vector("displacement")?;
    let held: Vec<[f64; 3]> = mesh.vector("reaction")?.iter().zip(&mesh.points).filter(|(r, _)| **r != [0.0; 3]).map(|(_, p)| *p).collect();
    let peak = (0..vm.len()).max_by(|&a, &b| vm[a].total_cmp(&vm[b])).ok_or("the results are empty")?;
    // Walk down from the highest stress to the first point clear of the supports.
    let mut order: Vec<usize> = (0..vm.len()).collect();
    order.sort_unstable_by(|&a, &b| vm[b].total_cmp(&vm[a]));
    let clear = order.into_iter().find(|&i| held.iter().all(|h| dist(*h, mesh.points[i]) > 1.5 * size));
    let tension = mesh.tension()?.into_iter().fold(0.0, f64::max);
    o.movement = moved.iter().map(|d| dist(*d, [0.0; 3])).reduce(f64::max);
    o.stress = Some(vm[peak]);
    o.stress_at = Some(mesh.points[peak]);
    o.stress_away_from_supports = clear.map(|i| vm[i]);
    o.tension = Some(tension);
    let worst = if mat.family == materials::Family::Resin { vm[peak].max(tension) } else { vm[peak] };
    o.margin = (worst > 1e-9).then(|| mat.strength / worst);
    Ok(())
}

/// SolidCraft and FieldCraft must number the STEP copy's faces the same way: every corner FieldCraft
/// puts on a flat face has to lie in that face's plane.
fn same_faces(part: &Part, bodies: &Value) -> Result<()> {
    let body = &bodies[0];
    let count = body["faces"].as_array().map_or(0, Vec::len);
    let bad = || Err("the solver numbers this part's faces differently, so the loads could land on the wrong face".to_string());
    if count != part.faces.len() {
        return bad();
    }
    for v in body["vertices"].as_array().into_iter().flatten() {
        let (Some(name), Some(p)) = (v["name"].as_str(), vec3(&v["point"])) else { continue };
        for face in name.split('~').next().unwrap_or("").split('|') {
            let Some(i) = face.strip_prefix("F1:face:").and_then(|n| n.split('#').next()).and_then(|n| n.parse::<usize>().ok()) else { continue };
            let Some(Some(n)) = part.normals.get(i) else { continue };
            let off: f64 = (0..3).map(|k| (p[k] - part.faces[i].centroid[k]) * n[k]).sum();
            if off.abs() > 1e-4 * part.diagonal() {
                return bad();
            }
        }
    }
    Ok(())
}
