//! What the add-on asks for. Units: mm, N, MPa, °C, W, W/(m²K).
use serde::{Deserialize, Serialize};

/// A face as SolidCraft described it when it was picked. It is found again in the STEP copy by
/// its position and area, never by trusting a number.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FaceRef {
    pub area: f64,
    pub centroid: [f64; 3],
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudyKind {
    Stress,
    Vibration,
    Buckling,
    Heat,
    HeatStress,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Load {
    /// Total force along X, Y, Z, shared over the faces.
    Force { faces: Vec<FaceRef>, vector: [f64; 3] },
    /// Total push into the faces, in N.
    Push { faces: Vec<FaceRef>, newtons: f64 },
    Pressure { faces: Vec<FaceRef>, mpa: f64 },
    /// The part's own weight, pulling along this direction.
    Weight { direction: [f64; 3] },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Thermal {
    Temperature { faces: Vec<FaceRef>, celsius: f64 },
    Power { faces: Vec<FaceRef>, watts: f64 },
    /// Cooling by air. No faces means every face without another heat condition.
    Air { faces: Vec<FaceRef>, film: f64, celsius: f64 },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Transient {
    pub seconds: f64,
    pub steps: u32,
    pub start_celsius: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub study: StudyKind,
    /// STEP copy of the body, relative to the job's folder.
    pub step_file: String,
    #[serde(default)]
    pub body: String,
    pub material: String,
    #[serde(default)]
    pub fixed: Vec<FaceRef>,
    #[serde(default)]
    pub loads: Vec<Load>,
    #[serde(default)]
    pub thermal: Vec<Thermal>,
    #[serde(default)]
    pub transient: Option<Transient>,
    #[serde(default = "six")]
    pub modes: u32,
    /// Element size in mm; 0 chooses one.
    #[serde(default)]
    pub mesh_size: f64,
    /// Degrees of a curved face each element may span; smaller is finer around holes and fillets.
    #[serde(default = "curve")]
    pub curve_angle: f64,
    /// Solve again on a finer mesh and report how much the answer moved.
    #[serde(default = "yes")]
    pub check_mesh: bool,
    /// Draw the bending much larger than life so it can be seen.
    #[serde(default = "yes")]
    pub exaggerate: bool,
}

fn curve() -> f64 {
    15.0
}
fn six() -> u32 {
    6
}
fn yes() -> bool {
    true
}
