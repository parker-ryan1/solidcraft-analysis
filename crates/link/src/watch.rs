//! Waits for studies the add-on leaves in the shared folder and solves them one at a time.
use crate::Result;
use crate::job::Job;
use crate::tools::{Tools, write};
use crate::{report, study};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn run_job(tools: &Tools, file: &Path) -> Result<Value> {
    let folder = file.parent().ok_or("the job has no folder")?;
    let job: Job = serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?).map_err(|e| format!("the study file is damaged: {e}"))?;
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !s.contains("..");
    if !plain(&job.id) || !plain(&job.step_file) {
        return Err("the study file names a file outside its folder".into());
    }
    let solved = study::run(tools, &job, folder)?;
    report::save(tools, &job, &solved, folder)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `<id>.job.json` becomes `<id>.report.json`; a failed study's report says why.
pub fn watch(tools: &Tools, folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    println!("SolidCraft Analysis is running. Leave this window open while you use it.\nFolder: {}", folder.display());
    loop {
        let alive = |busy: Option<&str>| write(&folder.join("runner.json"), json!({"time": now(), "busy": busy}).to_string());
        alive(None)?;
        let mut waiting: Vec<_> = std::fs::read_dir(folder).map_err(|e| e.to_string())?.flatten().map(|e| e.path())
            .filter(|p| p.to_string_lossy().ends_with(".job.json")).collect();
        waiting.sort();
        for file in waiting {
            let id = file.file_name().unwrap_or_default().to_string_lossy().trim_end_matches(".job.json").to_string();
            let done = folder.join(format!("{id}.report.json"));
            if done.exists() {
                continue;
            }
            println!("Solving {id} ...");
            alive(Some(&id))?;
            match run_job(tools, &file) {
                Ok(_) => println!("{}", std::fs::read_to_string(folder.join(format!("{id}.txt"))).unwrap_or_default()),
                Err(e) => {
                    println!("Could not solve {id}: {e}");
                    write(&done, json!({"id": id, "ok": false, "error": e}).to_string())?;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}
