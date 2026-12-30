use analysis_link::tools::Tools;
use analysis_link::{Result, bench, watch};
use std::path::PathBuf;

fn main() {
    if let Err(e) = go() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn go() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["watch", folder] => watch::watch(&Tools::find()?, &PathBuf::from(folder)),
        ["run", job] => {
            let file = std::path::absolute(job).map_err(|e| e.to_string())?;
            watch::run_job(&Tools::find()?, &file)?;
            print!("{}", std::fs::read_to_string(job.replace(".job.json", ".txt")).unwrap_or_default());
            Ok(())
        }
        ["bench"] => {
            let cases = bench::all(&Tools::find()?, &std::env::temp_dir().join("solidcraft-analysis-bench"))?;
            print!("{}", bench::table(&cases));
            if cases.iter().all(bench::Case::passed) { Ok(()) } else { Err("some checks are outside their limit".into()) }
        }
        _ => Err("usage:\n  solidcraft-analysis watch FOLDER    solve studies sent from SolidCraft\n  solidcraft-analysis run ID.job.json  solve one study\n  solidcraft-analysis bench            compare with textbook answers".into()),
    }
}
