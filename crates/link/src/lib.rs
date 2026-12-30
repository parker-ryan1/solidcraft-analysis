//! Link between SolidCraft (the CAD app) and FieldCraft (the finite-element solver).
//!
//! A study is a `Job`: a STEP copy of one body plus the faces, loads and material the user chose.
//! `study::run` hands it to FieldCraft, checks the answer and writes a report and a coloured model.
pub mod bench;
pub mod job;
pub mod materials;
pub mod plot;
pub mod report;
pub mod study;
pub mod tools;
pub mod vtu;
pub mod watch;

pub type Result<T> = std::result::Result<T, String>;
