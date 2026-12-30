//! The part that lives inside SolidCraft. Plugins cannot start programs, so each study is left as a
//! STEP copy and a job file in the shared folder; `solidcraft-analysis watch` solves it there.
wit_bindgen::generate!({ path: "plugin.wit", world: "panel-plugin" });

use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
use craft::plugin::types::{Datum, Value as Cell};
use craft::plugin::ui::{self, ButtonSpec, Column, Declarations, DockZone, Layout, Node, PanelSpec, SelectionMode, TableSpec, Widget};
use craft::plugin::{clock, commands, files, forms};
use exports::craft::plugin::ui_provider::Guest as Panels;
use exports::craft::plugin::entry::Guest;
use serde_json::{Map, Value, json};

const FOLDER: &str = "studies";
type Res<T> = Result<T, PluginError>;

fn wrong(field: &str, reason: impl Into<String>) -> PluginError {
    PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.into() })
}
fn failed(command: &str, reason: impl Into<String>) -> PluginError {
    PluginError::CommandFailed(CommandFailure { command: command.into(), reason: reason.into() })
}

fn app(command: &str, args: Value) -> Res<Value> {
    serde_json::from_str(&commands::run(command, &args.to_string())?).map_err(|e| failed(command, e.to_string()))
}

fn read(name: &str) -> Option<Value> {
    serde_json::from_slice(&files::read_file(FOLDER, name).ok()?).ok()
}

/// Picked faces, looked up in SolidCraft, all from one body.
struct Picks {
    body: Option<String>,
    faces: Vec<Value>,
}

impl Picks {
    fn take(&mut self, params: &Value, key: &str) -> Res<Vec<Value>> {
        let mut out = Vec::new();
        for pick in params[key].as_array().into_iter().flatten() {
            let (Some(body), Some(index)) = (pick["body"].as_str(), pick["index"].as_u64()) else {
                return Err(wrong(key, "pick faces of the part"));
            };
            self.on(body, key)?;
            let face = self.faces.iter().find(|f| f["index"].as_u64() == Some(index)).ok_or_else(|| wrong(key, "that face is gone; pick it again"))?;
            out.push(json!({"area": face["area"], "centroid": face["centroid"], "name": face["name"]}));
        }
        Ok(out)
    }
    fn on(&mut self, body: &str, key: &str) -> Res<()> {
        match &self.body {
            Some(b) if b == body => Ok(()),
            Some(b) => Err(wrong(key, format!("a study takes one body: this face is on {body}, the others are on {b}"))),
            None => {
                self.faces = app("model.faces", json!({"body": body}))?["faces"].as_array().cloned().unwrap_or_default();
                self.body = Some(body.into());
                Ok(())
            }
        }
    }
}

fn num(p: &Value, key: &str) -> f64 {
    p[key].as_f64().unwrap_or(0.0)
}
fn text<'a>(p: &'a Value, key: &str) -> &'a str {
    p[key].as_str().unwrap_or("").trim()
}

fn mechanical_load(p: &Value, picks: &mut Picks) -> Res<Vec<Value>> {
    let faces = picks.take(p, "load_faces")?;
    let mut loads = Vec::new();
    if !faces.is_empty() {
        let amount = num(p, "amount");
        let axis = |i: usize, sign: f64| {
            let mut v = [0.0; 3];
            v[i] = sign * amount;
            json!({"type": "force", "faces": faces, "vector": v})
        };
        if amount == 0.0 {
            return Err(wrong("amount", "enter how big the load is"));
        }
        loads.push(match text(p, "load") {
            "pressure" => json!({"type": "pressure", "faces": faces, "mpa": amount}),
            "+x" => axis(0, 1.0),
            "-x" => axis(0, -1.0),
            "+y" => axis(1, 1.0),
            "-y" => axis(1, -1.0),
            "+z" => axis(2, 1.0),
            "-z" => axis(2, -1.0),
            _ => json!({"type": "push", "faces": faces, "newtons": amount}),
        });
    }
    if p["weight"] == json!(true) {
        loads.push(json!({"type": "weight", "direction": [0, 0, -1]}));
    }
    if loads.is_empty() {
        return Err(wrong("load_faces", "pick the face the load acts on, or tick the part's own weight"));
    }
    Ok(loads)
}

fn heat(p: &Value, picks: &mut Picks) -> Res<Vec<Value>> {
    let mut out = Vec::new();
    for (faces_key, value_key, kind, unit) in [("hot_faces", "hot", "temperature", "celsius"), ("cold_faces", "cold", "temperature", "celsius"), ("power_faces", "watts", "power", "watts")] {
        let faces = picks.take(p, faces_key)?;
        if !faces.is_empty() {
            out.push(json!({"type": kind, "faces": faces, unit: num(p, value_key)}));
        }
    }
    if out.is_empty() {
        return Err(wrong("power_faces", "pick a face that is heated or has a known temperature"));
    }
    if num(p, "air") > 0.0 {
        out.push(json!({"type": "air", "faces": [], "film": num(p, "air"), "celsius": num(p, "air_temperature")}));
    }
    Ok(out)
}

fn send(entry: &str, p: &Value) -> Res<Value> {
    let mut picks = Picks { body: None, faces: Vec::new() };
    let mut job = Map::new();
    let fixed = picks.take(p, "fixed_faces")?;
    let study = match entry {
        "stress" => {
            job.insert("loads".into(), json!(mechanical_load(p, &mut picks)?));
            "stress"
        }
        "buckling" => {
            job.insert("loads".into(), json!(mechanical_load(p, &mut picks)?));
            "buckling"
        }
        "vibration" => {
            job.insert("modes".into(), json!(p["modes"].as_u64().unwrap_or(6)));
            "vibration"
        }
        _ => {
            job.insert("thermal".into(), json!(heat(p, &mut picks)?));
            if fixed.is_empty() {
                if num(p, "seconds") > 0.0 {
                    job.insert("transient".into(), json!({"seconds": num(p, "seconds"), "steps": 60, "start_celsius": num(p, "air_temperature")}));
                }
                "heat"
            } else if num(p, "seconds") > 0.0 {
                return Err(wrong("seconds", "stress from heat is worked out for the settled temperature only: set the time to 0, or clear the held faces"));
            } else {
                "heat_stress"
            }
        }
    };
    let body = picks.body.ok_or_else(|| wrong("fixed_faces", "pick at least one face"))?;
    let own = text(p, "other_material");
    let id = format!("study-{}", clock::now());
    let step = format!("{id}.step");
    app("file.export", json!({"path": format!("grant:{FOLDER}/{step}"), "format": "step", "bodies": [body]}))?;
    for (k, v) in [("id", json!(id)), ("study", json!(study)), ("step_file", json!(step)), ("body", json!(body)), ("fixed", json!(fixed)),
        ("material", json!(if own.is_empty() { text(p, "material") } else { own })), ("mesh_size", json!(num(p, "mesh_size")))] {
        job.insert(k.into(), v);
    }
    // The job file goes last: the solver starts as soon as it sees it.
    files::write_file(FOLDER, &format!("{id}.job.json"), Value::Object(job).to_string().as_bytes())?;
    files::write_file(FOLDER, "latest.json", json!({"id": id, "body": body}).to_string().as_bytes())?;
    let next = if solver_running() { "Solving now. Run \"Show results\" in a minute." } else { "The solver is not running. Double-click start-analysis.cmd, wait for it to finish, then run \"Show results\"." };
    panel(&[("Study", study.replace('_', " from ")), ("Status", next.to_string())], &[])?;
    Ok(json!({"study": id, "message": next}))
}

/// The solver writes the time to runner.json about once a second, and which study it is busy with.
fn solver_running() -> bool {
    read("runner.json").is_some_and(|r| !r["busy"].is_null() || clock::now().saturating_sub(r["time"].as_u64().unwrap_or(0)) < 10_000)
}

fn show(p: &Value) -> Res<Value> {
    let latest = read("latest.json").ok_or_else(|| failed("show-results", "no study has been sent yet"))?;
    let id = latest["id"].as_str().unwrap_or("");
    let Some(report) = read(&format!("{id}.report.json")) else {
        let why = if solver_running() { "still solving; try again in a moment" } else { "the solver is not running: double-click start-analysis.cmd and try again" };
        return Err(failed("show-results", why));
    };
    if report["ok"] != json!(true) {
        return Err(failed("the study", report["error"].as_str().unwrap_or("it could not be solved")));
    }
    let added = app("file.insert_mesh", json!({"path": format!("grant:{FOLDER}/{id}.glb"), "up": "z", "name": "Analysis result"}))?;
    if p["hide_part"] != json!(false) {
        app("browser.visibility", json!({"visible": false, "items": [latest["body"]]}))?;
    }
    let rows: Vec<(&str, String)> = report["rows"].as_array().into_iter().flatten().map(|r| (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or("").to_string())).collect();
    let notes: Vec<&str> = report["notes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    panel(&rows, &notes)?;
    let lines: Vec<String> = rows.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    Ok(json!({"message": lines.join("\n"), "notes": report["notes"], "component": added["component_name"]}))
}

const PANEL: &str = "analysis";

fn panel(rows: &[(&str, String)], notes: &[&str]) -> Res<()> {
    let mut data = Vec::new();
    let mut put = |path: String, text: &str| data.push(Datum { path, value: Cell::Text(text.into()) });
    for (i, (k, v)) in rows.iter().enumerate() {
        put(format!("/rows/{i}/key"), k);
        put(format!("/rows/{i}/value"), v);
    }
    for (i, n) in notes.iter().enumerate() {
        put(format!("/notes/{i}/id"), &(i + 1).to_string());
        put(format!("/notes/{i}/note"), n);
    }
    ui::clear_data(PANEL)?;
    ui::set_data(PANEL, &data)?;
    ui::show_panel(PANEL, true)
}

struct Plugin;
/// The same panel plugin.json declares (crates/xtask/src/main.rs); SolidCraft compares the two.
impl Panels for Plugin {
    fn describe() -> Declarations {
        let button = |(label, entry): (&str, &str)| ButtonSpec { label: label.into(), icon: None, entry: entry.into() };
        let column = |(key, label): (&str, &str)| Column { key: key.into(), label: label.into(), unit: None };
        let table = |bind: &str, id: &str, columns: Vec<Column>| Widget::Table(TableSpec { bind: bind.into(), row_id: id.into(), columns, select: SelectionMode::None, on_select: None, on_edit: None });
        let nodes = vec![
            Widget::Group(vec![1, 2, 3, 4, 5]),
            Widget::Toolbar([("Stress\u{2026}", "stress"), ("Vibration\u{2026}", "vibration"), ("Buckling\u{2026}", "buckling"), ("Heat\u{2026}", "heat")].map(button).into()),
            Widget::Toolbar([("Show results", "show-results")].map(button).into()),
            table("/rows", "key", [("key", "Result"), ("value", "Value")].map(column).into()),
            Widget::Text("Colours: blue is lowest, red is highest. Each colour is a body in the browser, named with its range.".into()),
            table("/notes", "id", [("id", "#"), ("note", "Keep in mind")].map(column).into()),
        ];
        Declarations {
            ui_version: 1,
            panels: vec![PanelSpec {
                id: PANEL.into(), title: "Analysis".into(), zones: vec![DockZone::Right, DockZone::Left, DockZone::Bottom],
                layout: Layout { root: 0, nodes: nodes.into_iter().map(|widget| Node { widget }).collect() },
            }],
            workspaces: Vec::new(),
        }
    }
    fn on_event(_: ui::UiEvent) -> Result<(), PluginError> {
        Ok(())
    }
    fn on_enter(_: String) -> Result<(), PluginError> {
        Ok(())
    }
    fn on_exit(_: String) -> Result<(), PluginError> {
        Ok(())
    }
}

impl Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let p: Value = serde_json::from_str(&params).map_err(|e| wrong("params", e.to_string()))?;
        // A panel button sends the click itself, not a filled-in form: open the form.
        if p["panel"].is_string() && p["event"].is_string() && entry != "show-results" {
            forms::open(&entry, "{}")?;
            return Ok(json!({"message": "form opened"}).to_string());
        }
        let reply = if entry == "show-results" { show(&p)? } else { send(&entry, &p)? };
        Ok(reply.to_string())
    }
}
export!(Plugin);
