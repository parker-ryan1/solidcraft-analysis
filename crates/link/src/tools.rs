//! Running `solidcraft-cli` and `fieldcraft-cli`.
use crate::Result;
use crate::job::FaceRef;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Longest one solve may take. A buckling study whose load pulls has no answer, and the solver would search on.
const LIMIT: Duration = Duration::from_secs(30 * 60);
const BUCKLING_LIMIT: Duration = Duration::from_secs(3 * 60);

pub struct Tools {
    pub solidcraft: PathBuf,
    pub fieldcraft: PathBuf,
}

impl Tools {
    /// `SOLIDCRAFT_CLI` and `FIELDCRAFT_CLI` win; else the PATH, and FieldCraft in this project.
    pub fn find() -> Result<Tools> {
        let solidcraft = std::env::var_os("SOLIDCRAFT_CLI").map(PathBuf::from).unwrap_or_else(|| "solidcraft-cli".into());
        let fieldcraft = match std::env::var_os("FIELDCRAFT_CLI") {
            Some(p) => PathBuf::from(p),
            None => find_fieldcraft().ok_or("FieldCraft was not found. Set FIELDCRAFT_CLI to the full path of fieldcraft-cli.exe")?,
        };
        Ok(Tools { solidcraft, fieldcraft })
    }

    pub fn cad(&self, input: Option<&Path>, save: Option<&Path>, command: &str, params: Value) -> Result<Value> {
        let mut c = Command::new(&self.solidcraft);
        c.arg("exec");
        if let Some(p) = input {
            c.arg("--in").arg(p);
        }
        if let Some(p) = save {
            c.arg("--save").arg(p);
        }
        let out = c.arg(command).arg(params.to_string()).output().map_err(|e| format!("could not start solidcraft-cli: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() {
            return Err(format!("SolidCraft {command}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        first_json(&text).ok_or_else(|| format!("SolidCraft {command} gave no answer"))
    }

    /// Runs a FieldCraft script and returns each step's reply.
    pub fn solve(&self, script: &[Value], script_file: &Path) -> Result<Vec<Value>> {
        write(script_file, serde_json::to_vec_pretty(script).map_err(|e| e.to_string())?)?;
        let buckling = script.iter().any(|c| c.to_string().contains("buckl"));
        let mut c = Command::new(&self.fieldcraft);
        c.args(["run".as_ref(), script_file.as_os_str(), "--results".as_ref()]).env("FIELDCRAFT_TELEMETRY", "0");
        let out = output_within(c, if buckling { BUCKLING_LIMIT } else { LIMIT })?.ok_or(if buckling {
            "stopped after 3 minutes without finding a buckling load. Buckling needs a push that squeezes the part: check that the load doesn't pull on it"
        } else {
            "stopped after 30 minutes. Try a larger mesh size or a simpler part"
        })?;
        let text = String::from_utf8_lossy(&out.stdout);
        match first_json(&text) {
            Some(Value::Array(a)) if out.status.success() => Ok(a),
            Some(v) if v["error"]["error"].is_string() => Err(format!("FieldCraft {}: {}", v["error"]["command"].as_str().unwrap_or(""), v["error"]["error"].as_str().unwrap_or(""))),
            _ => Err(format!("FieldCraft stopped: {}", String::from_utf8_lossy(&out.stderr).trim())),
        }
    }

    pub fn picture(&self, script_file: &Path, png: &Path, field: Option<&str>) -> Result<()> {
        let mut c = Command::new(&self.fieldcraft);
        c.arg("snapshot").arg(script_file).arg("--out").arg(png).env("FIELDCRAFT_TELEMETRY", "0");
        if let Some(f) = field {
            c.args(["--field", f]);
        }
        let out = c.output().map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }
}

/// The program's output, or `None` when it ran past `limit` and was stopped.
fn output_within(mut c: Command, limit: Duration) -> Result<Option<std::process::Output>> {
    let child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("could not start FieldCraft: {e}"))?;
    let pid = child.id();
    let started = Instant::now();
    let reader = std::thread::spawn(move || child.wait_with_output());
    while !reader.is_finished() {
        if started.elapsed() > limit {
            // /T also stops anything it started itself.
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).output();
            let _ = reader.join();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    reader.join().map_err(|_| "reading FieldCraft's answer failed".to_string())?.map(Some).map_err(|e| e.to_string())
}

fn find_fieldcraft() -> Option<PathBuf> {
    let mut starts = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")];
    starts.extend(std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)));
    for start in starts {
        for up in start.ancestors().take(4) {
            for entry in std::fs::read_dir(up.join("fieldcraft/app")).into_iter().flatten().flatten() {
                let exe = entry.path().join("fieldcraft-cli.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
    }
    None
}

pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    std::fs::write(path, bytes).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// The replies are JSON, sometimes followed by a line of text.
fn first_json(text: &str) -> Option<Value> {
    serde_json::Deserializer::from_str(text).into_iter::<Value>().next()?.ok()
}

/// The one body of a STEP file, as SolidCraft reads it.
pub struct Part {
    pub body: String,
    pub faces: Vec<FaceRef>,
    /// Outward direction of each flat face; None for a curved one.
    pub normals: Vec<Option<[f64; 3]>>,
    pub volume: f64,
    pub area: f64,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Part {
    pub fn read(tools: &Tools, step: &Path) -> Result<Part> {
        let measured = tools.cad(Some(step), None, "inspect.measure", json!({}))?;
        let bodies = measured["bodies"].as_array().ok_or("the STEP copy has no bodies")?;
        let [b] = bodies.as_slice() else {
            return Err(format!("a study takes one solid body; this file has {}", bodies.len()));
        };
        if b["closed"] == json!(false) {
            return Err("this body is not a closed solid, so it cannot be analysed".into());
        }
        let body = b["name"].as_str().ok_or("the body has no name")?.to_string();
        let list = tools.cad(Some(step), None, "model.faces", json!({ "body": body }))?;
        let faces = list["faces"].as_array().ok_or("no faces")?.iter()
            .map(|f| Some(FaceRef { area: f["area"].as_f64()?, centroid: vec3(&f["centroid"])?, name: f["name"].as_str()?.to_string() }))
            .collect::<Option<Vec<_>>>().ok_or("SolidCraft's face list could not be read")?;
        let normals = list["faces"].as_array().into_iter().flatten().map(|f| vec3(&f["plane_normal"])).collect();
        Ok(Part {
            body, faces, normals,
            volume: b["volume_mm3"].as_f64().ok_or("no volume")?,
            area: b["area_mm2"].as_f64().ok_or("no area")?,
            min: vec3(&b["bbox"]["min"]).ok_or("no size")?,
            max: vec3(&b["bbox"]["max"]).ok_or("no size")?,
        })
    }

    pub fn diagonal(&self) -> f64 {
        dist(self.min, self.max)
    }

    /// The number of the face in this copy that sits where the picked face sat.
    pub fn find(&self, want: &FaceRef) -> Result<usize> {
        let near = 1e-4 * self.diagonal();
        let hits: Vec<usize> = (0..self.faces.len())
            .filter(|&i| dist(self.faces[i].centroid, want.centroid) < near && (self.faces[i].area - want.area).abs() < 1e-3 * want.area)
            .collect();
        match hits.as_slice() {
            [one] => Ok(*one),
            [] => Err(format!("face {} was not found in the copy sent to the solver", want.name)),
            _ => Err(format!("face {} matches more than one face", want.name)),
        }
    }
}

pub fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

pub fn vec3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}
