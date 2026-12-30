//! Needs solidcraft-cli and FieldCraft on this PC; takes a few minutes.
use analysis_link::{bench, tools::Tools};

#[test]
fn matches_textbook_answers() {
    let tools = Tools::find().unwrap();
    let cases = bench::all(&tools, &std::env::temp_dir().join("solidcraft-analysis-test")).unwrap();
    println!("{}", bench::table(&cases));
    let bad: Vec<_> = cases.iter().filter(|c| !c.passed()).map(|c| c.name).collect();
    assert!(bad.is_empty(), "outside their limit: {bad:?}");
}
