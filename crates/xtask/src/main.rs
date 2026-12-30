//! `cargo run -p xtask`: builds the add-on into `out/solidcraft-analysis` (plugin.json + component).
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

fn face(title: &str, about: &str, needed: bool) -> Value {
    let mut v = json!({"type": "array", "title": title, "description": about, "x-solidcraft-selection": {"version": 1, "accept": ["face"]}});
    if needed {
        v["minItems"] = json!(1);
    }
    v
}
fn number(title: &str, about: &str, unit: &str, default: f64, min: f64, max: f64) -> Value {
    let mut v = json!({"type": "number", "title": title, "description": about, "default": default, "minimum": min, "maximum": max});
    if !unit.is_empty() {
        v["unit"] = json!(unit);
    }
    v
}

fn entry(name: &str, title: &str, about: &str, fields: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let properties: serde_json::Map<String, Value> = fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    json!({
        "name": name, "effect": "edit", "slots": [{"kind": "menu", "name": title}],
        "input_schema": {"type": "object", "description": about, "required": required, "properties": properties,
            "x-solidcraft-field-order": "declared", "x-solidcraft-preview": false},
    })
}

/// The same panel the component describes (crates/plugin/src/lib.rs).
fn panel() -> Value {
    let buttons = |list: &[(&str, &str)]| json!({"widget": {"toolbar": list.iter().map(|(l, e)| json!({"label": l, "icon": null, "entry": e})).collect::<Vec<_>>()}});
    let table = |bind: &str, id: &str, columns: [(&str, &str); 2]| json!({"widget": {"table": {"bind": bind, "row_id": id,
        "columns": columns.map(|(k, l)| json!({"key": k, "label": l, "unit": null})), "select": "none", "on_select": null, "on_edit": null}}});
    json!({"ui_version": 1, "workspaces": [], "panels": [{"id": "analysis", "title": "Analysis", "zones": ["right", "left", "bottom"], "layout": {"root": 0, "nodes": [
        {"widget": {"group": [1, 2, 3, 4, 5]}},
        buttons(&[("Stress…", "stress"), ("Vibration…", "vibration"), ("Buckling…", "buckling"), ("Heat…", "heat")]),
        buttons(&[("Show results", "show-results")]),
        table("/rows", "key", [("key", "Result"), ("value", "Value")]),
        {"widget": {"text": "Colours: blue is lowest, red is highest. Each colour is a body in the browser, named with its range."}},
        table("/notes", "id", [("id", "#"), ("note", "Keep in mind")]),
    ]}}]})
}

fn manifest() -> Value {
    let held = || face("Held faces", "Faces that are bolted, glued or clamped and cannot move.", true);
    let choices: Vec<Value> = analysis_link::materials::builtin().iter().map(|m| json!({"const": m.id, "title": m.name})).collect();
    let common = || vec![
        ("material", json!({"type": "string", "title": "Material", "default": "resin-aqua-8k", "oneOf": choices})),
        ("other_material", json!({"type": "string", "title": "Other material", "default": "", "maxLength": 64, "description": "Leave empty, or the id of a material in my_materials.json."})),
        ("mesh_size", number("Element size", "0 picks one. Smaller is slower and more exact.", "mm", 0.0, 0.0, 1000.0)),
    ];
    let load = || vec![
        ("load_faces", face("Loaded faces", "Faces the load acts on. The total is shared over them.", false)),
        ("load", json!({"type": "string", "title": "Load", "default": "push", "oneOf": [
            {"const": "push", "title": "Push into the face (N)"}, {"const": "-z", "title": "Force down, -Z (N)"}, {"const": "+z", "title": "Force up, +Z (N)"},
            {"const": "-x", "title": "Force along -X (N)"}, {"const": "+x", "title": "Force along +X (N)"}, {"const": "-y", "title": "Force along -Y (N)"},
            {"const": "+y", "title": "Force along +Y (N)"}, {"const": "pressure", "title": "Pressure (MPa; 1 bar is 0.1)"}]})),
        ("amount", number("How much", "Newtons, or MPa for pressure. 10 N is about the weight of 1 kg.", "", 10.0, 0.0, 1e9)),
        ("weight", json!({"type": "boolean", "title": "Add the part's own weight", "default": false, "description": "Pulls along -Z."})),
    ];
    let with = |mut a: Vec<(&'static str, Value)>, b: Vec<(&'static str, Value)>| { a.extend(b); a };
    json!({
        "id": "solidcraft-analysis", "name": "Analysis", "version": env!("CARGO_PKG_VERSION"), "min_host_version": "0.70.0",
        "description": "Stress, vibration, buckling and heat studies of a part, solved by FieldCraft on this PC.",
        "capabilities": ["commands@0.2", "ui@0.1", "forms@0.1"],
        "runtime": {
            "module": "plugin.wasm",
            "commands": ["model.faces", "file.export", "file.insert_mesh", "browser.visibility"],
            "entries": [
                entry("stress", "Stress study", "How much a part bends and how hard it is loaded.", with(with(vec![("fixed_faces", held())], load()), common()), &["fixed_faces"]),
                entry("vibration", "Vibration study", "The speeds at which the part would ring or shake.", with(vec![("fixed_faces", held()),
                    ("modes", json!({"type": "integer", "title": "How many frequencies", "default": 6, "minimum": 1, "maximum": 30}))], common()), &["fixed_faces"]),
                entry("buckling", "Buckling study", "How much load a slim part takes before it suddenly folds.", with(with(vec![("fixed_faces", held())], load()), common()), &["fixed_faces"]),
                entry("heat", "Heat study", "How hot the part gets. Pick held faces as well to get the stress the heat causes.", with(vec![
                    ("power_faces", face("Heated faces", "Faces that take in heat, such as under a chip or heater.", false)),
                    ("watts", number("Heat going in", "Total over the heated faces.", "W", 1.0, -1e6, 1e6)),
                    ("hot_faces", face("Faces at temperature A", "Faces kept at a known temperature.", false)),
                    ("hot", number("Temperature A", "", "°C", 60.0, -273.0, 5000.0)),
                    ("cold_faces", face("Faces at temperature B", "Other faces kept at a known temperature.", false)),
                    ("cold", number("Temperature B", "", "°C", 20.0, -273.0, 5000.0)),
                    ("air", number("Air cooling", "On every other face, in W/(m2 K). Still air is about 5 to 10, a fan 25 to 100, 0 is none.", "", 8.0, 0.0, 1e5)),
                    ("air_temperature", number("Air temperature", "Also the starting temperature.", "°C", 20.0, -273.0, 5000.0)),
                    ("seconds", number("Warm-up time", "0 gives the settled temperature; otherwise the temperature after this long.", "s", 0.0, 0.0, 1e7)),
                    ("fixed_faces", face("Held faces (for heat stress)", "Optional. Leave empty for temperature only.", false))], common()), &[]),
                entry("show-results", "Show results", "Puts the coloured result of the last study in the design.",
                    vec![("hide_part", json!({"type": "boolean", "title": "Hide the original part", "default": true}))], &[]),
            ],
            "ui": panel(),
            "permissions": {"command_groups": ["file"], "files": [{"name": "studies", "read": true, "write": true}], "clock": true},
            "limits": {"fuel": 20000000000u64, "memory_mib": 64, "deadline_ms": 30000},
        },
    })
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ok = Command::new(env!("CARGO")).current_dir(&root).args(["build", "--release", "-p", "analysis-plugin", "--target", "wasm32-unknown-unknown"]).status().expect("cargo").success();
    assert!(ok, "the add-on did not build");
    let module = std::fs::read(root.join("target/wasm32-unknown-unknown/release/analysis_plugin.wasm")).expect("module");
    let component = wit_component::ComponentEncoder::default().module(&module).expect("module").validate(true).encode().expect("component");
    let out = root.join("out/solidcraft-analysis");
    std::fs::create_dir_all(&out).expect("out");
    std::fs::write(out.join("plugin.wasm"), component).expect("write");
    std::fs::write(out.join("plugin.json"), serde_json::to_vec_pretty(&manifest()).expect("json")).expect("write");
    println!("{}", out.display());
}
