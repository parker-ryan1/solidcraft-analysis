//! The answer in plain words, and the files SolidCraft shows.
use crate::Result;
use crate::job::{Job, StudyKind};
use crate::materials::Family;
use crate::plot::{self, short};
use crate::study::{Outcome, Solved};
use crate::tools::{Tools, write};
use serde_json::{Value, json};
use std::path::Path;

/// (heading, value) rows, the caution lines, and the field drawn.
pub fn rows(job: &Job, s: &Solved) -> (Vec<(String, String)>, Vec<String>) {
    use StudyKind::*;
    let o: &Outcome = &s.outcome;
    let resin = s.material.family == Family::Resin;
    let mut r: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, v: String| r.push((k.to_string(), v));
    add("Material", s.material.name.clone());
    if let Some(v) = o.movement {
        add("Largest movement", format!("{} mm", short(v)));
    }
    if let (Some(v), Some(at)) = (o.stress, o.stress_at) {
        add("Highest stress (von Mises)", format!("{} MPa at x {}, y {}, z {} mm", short(v), short(at[0]), short(at[1]), short(at[2])));
    }
    if let Some(v) = o.stress_away_from_supports {
        add("Highest stress away from the held faces", format!("{} MPa", short(v)));
    }
    if let (true, Some(v)) = (resin, o.tension) {
        add("Highest pulling stress", format!("{} MPa", short(v)));
    }
    if let Some(v) = o.margin {
        let what = if resin { "breaking strength" } else { "yield strength" };
        add("Estimated margin", format!("{} ({what} {} MPa divided by the highest stress)", short(v), short(s.material.strength)));
    }
    if let Some(v) = o.fatigue_margin {
        add("Rough fatigue margin", format!("{} (load going from zero to full and back, machined finish)", short(v)));
    }
    if let Some(a) = o.reaction.filter(|_| job.study == Stress) {
        add("Supports push back", format!("{}, {}, {} N", short(tidy(a[0])), short(tidy(a[1])), short(tidy(a[2]))));
    }
    if let (Some(h), Some(c)) = (o.hottest, o.coldest) {
        add("Hottest / coldest", format!("{} / {} °C", short(h), short(c)));
    }
    if !o.frequencies.is_empty() {
        add("Natural frequencies", format!("{} Hz", o.frequencies.iter().map(|f| short(*f)).collect::<Vec<_>>().join(", ")));
    }
    if let Some(f) = o.buckling_factors.first() {
        add("Buckles at", format!("{} times this load", short(*f)));
    }
    add("Mesh", format!("{} elements of about {} mm", o.elements, short(o.mesh_size)));
    if let Some(c) = o.mesh_change {
        add("Change on the finer mesh", format!("{:.1} %", c.abs() * 100.0));
    }

    let mut notes = o.notes.clone();
    if job.check_mesh && o.mesh_change.is_some_and(|c| c.abs() > 0.05) {
        notes.push("The answer is still moving as the mesh gets finer. That usually means a sharp inside corner or the edge of a held face, where the calculated stress has no real limit. Use the stress away from there, or add a small fillet.".into());
    }
    if matches!(job.study, Stress | HeatStress) {
        if !resin && o.stress.is_some_and(|v| v > s.material.strength) {
            notes.push("The stress is above the yield strength, so the real part would bend for good. This study assumes it springs back, so the numbers past that point are not real.".into());
        }
        if o.movement.is_some_and(|v| v > size_of(s) / 20.0) {
            notes.push("The part moves a lot for its size. This study assumes small movements, so treat the result as rough.".into());
        }
    }
    if job.study == Buckling {
        notes.push("Real parts are never perfectly straight and buckle earlier than this, sometimes much earlier.".into());
    }
    if resin {
        notes.push("Printed resin varies with curing, print direction, age and heat, and it cracks instead of bending. Test a printed piece.".into());
    }
    if o.fatigue_margin.is_some() {
        notes.push("The fatigue figure is a textbook rule of thumb from the tensile strength. It leaves out welds, corrosion, size and rougher finishes.".into());
    }
    notes.push(format!("Material values: {}.", s.material.source));
    notes.push("These are estimates, not proof that a part is safe.".into());
    (r, notes)
}

fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-3 { 0.0 } else { v }
}

fn size_of(s: &Solved) -> f64 {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in &s.mesh.points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    crate::tools::dist(lo, hi)
}

/// Writes `<id>.glb`, `<id>.png`, `<id>.txt` and, last, `<id>.report.json`.
pub fn save(tools: &Tools, job: &Job, s: &Solved, folder: &Path) -> Result<Value> {
    use StudyKind::*;
    let path = |ext: &str| folder.join(format!("{}.{ext}", job.id));
    let (field, title, unit) = match job.study {
        Stress | HeatStress => ("von_mises", "Stress", "MPa"),
        Heat => ("temperature", "Temperature", "°C"),
        Vibration => ("displacement", "Mode 1 movement", "(relative)"),
        Buckling => ("displacement", "Buckled shape", "(relative)"),
    };
    let shape = match job.study {
        Stress | HeatStress => Some(s.mesh.vector("displacement")?),
        Vibration | Buckling => Some(s.mesh.vector("mode_shape")?),
        Heat => None,
    };
    let most = shape.iter().flatten().map(|d| crate::tools::dist(*d, [0.0; 3])).fold(0.0, f64::max);
    let relative = matches!(job.study, Vibration | Buckling);
    let scale = if (job.exaggerate || relative) && most > 0.0 { size_of(s) * 0.05 / most } else { 1.0 };
    let own;
    let values: &[f64] = if relative {
        own = shape.iter().flatten().map(|d| crate::tools::dist(*d, [0.0; 3]) / most.max(1e-300)).collect::<Vec<_>>();
        &own
    } else {
        s.mesh.scalar(field)?
    };
    write(&path("glb"), plot::glb(&s.mesh, values, shape.as_deref().map(|u| (u, scale)), title, unit)?)?;

    // The picture is a bonus: a PC that cannot draw it still gets the rest.
    let script = path("picture.json");
    let model = std::path::absolute(&s.model).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
    write(&script, json!([{"command": "file.open", "params": {"path": model}}]).to_string())?;
    let picture = tools.picture(&script, &path("png"), (!relative).then_some(field));
    let _ = std::fs::remove_file(&script);

    let (rows, mut notes) = rows(job, s);
    if relative {
        notes.insert(0, "The coloured model shows the shape of the movement only; its size means nothing.".into());
    } else if shape.is_some() && scale > 1.5 {
        notes.insert(0, format!("The coloured model shows the movement {} times larger than life.", short(scale)));
    }
    if let Err(e) = picture {
        notes.push(format!("No picture was drawn: {e}"));
    }
    let mut text = String::new();
    for (k, v) in &rows {
        text += &format!("{k}: {v}\n");
    }
    text += "\n";
    for n in &notes {
        text += &format!("- {n}\n");
    }
    write(&path("txt"), &text)?;
    let report = json!({"id": job.id, "study": job.study, "ok": true, "rows": rows, "notes": notes, "scale": scale, "outcome": s.outcome});
    write(&path("report.json"), report.to_string())?;
    Ok(report)
}
