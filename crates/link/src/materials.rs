//! Room-temperature material values, each with where it came from.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Steel,
    Aluminium,
    Resin,
    #[default]
    Other,
}

/// MPa, g/cm³, W/(m·K), J/(kg·K), 1/K.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub family: Family,
    pub young: f64,
    pub poisson: f64,
    pub density: f64,
    /// Yield strength; for a resin, the tensile strength at break.
    pub strength: f64,
    #[serde(default)]
    pub tensile: Option<f64>,
    #[serde(default)]
    pub conductivity: Option<f64>,
    #[serde(default)]
    pub specific_heat: Option<f64>,
    #[serde(default)]
    pub expansion: Option<f64>,
    pub source: String,
}

const LIB: &str = "FieldCraft's cited material library, minimum values";
const LIB_K: &str = "FieldCraft's cited material library, minimum values; heat conductivity and heat capacity are common handbook values, not checked against a source";
const RES: &str = "Poisson's ratio 0.38, conductivity 0.2, heat capacity 1400 and expansion 9e-5 are typical values for cured acrylic resins, assumed, not from the sheet";

#[allow(clippy::too_many_arguments)]
fn m(id: &str, name: &str, family: Family, e: f64, nu: f64, rho: f64, s: f64, uts: f64, k: f64, cp: f64, a: f64, source: &str) -> Material {
    Material {
        id: id.into(), name: name.into(), family, young: e, poisson: nu, density: rho, strength: s, tensile: Some(uts),
        conductivity: Some(k), specific_heat: Some(cp), expansion: Some(a), source: source.into(),
    }
}

pub fn builtin() -> Vec<Material> {
    use Family::*;
    let resin = |id: &str, name: &str, e: f64, rho: f64, s: f64, sheet: &str| m(id, name, Resin, e, 0.38, rho, s, s, 0.2, 1400.0, 9e-5, &format!("{sheet}. {RES}"));
    vec![
        m("steel-s235", "Structural steel S235", Steel, 210e3, 0.3, 7.85, 235.0, 360.0, 50.0, 460.0, 1.2e-5, LIB_K),
        m("steel-s355", "Structural steel S355", Steel, 210e3, 0.3, 7.85, 355.0, 510.0, 50.0, 460.0, 1.2e-5, LIB_K),
        m("steel-42crmo4", "Alloy steel 42CrMo4 (4140), hardened", Steel, 210e3, 0.3, 7.8, 900.0, 1100.0, 42.0, 460.0, 1.2e-5, LIB_K),
        m("stainless-304", "Stainless steel 304 (1.4301)", Other, 200e3, 0.3, 7.9, 210.0, 520.0, 15.0, 500.0, 1.6e-5, LIB),
        m("stainless-316", "Stainless steel 316 (1.4401)", Other, 200e3, 0.3, 8.0, 220.0, 520.0, 15.0, 500.0, 1.6e-5, LIB),
        m("al-6061-t6", "Aluminium 6061-T6", Aluminium, 68.9e3, 0.33, 2.7, 240.0, 260.0, 167.0, 896.0, 2.34e-5,
          "stiffness, density and expansion from FieldCraft's cited library; strength (extrusion minimum) and heat values are common handbook values, not checked against a source"),
        m("al-6082-t6", "Aluminium 6082-T6", Aluminium, 70e3, 0.3, 2.7, 260.0, 310.0, 172.0, 896.0, 2.3e-5, LIB_K),
        m("al-6063-t6", "Aluminium 6063-T6", Aluminium, 70e3, 0.3, 2.7, 170.0, 215.0, 201.0, 901.0, 2.3e-5, LIB),
        m("copper", "Copper, half hard", Other, 115e3, 0.34, 8.94, 180.0, 240.0, 390.0, 386.0, 1.77e-5, LIB),
        m("brass", "Brass CuZn37", Other, 105e3, 0.34, 8.44, 170.0, 350.0, 120.0, 377.0, 2.02e-5, LIB),
        m("ti-6al-4v", "Titanium Ti-6Al-4V", Other, 110.3e3, 0.31, 4.42, 828.0, 895.0, 6.6, 580.0, 9e-6, LIB),
        resin("resin-aqua-4k", "Phrozen Aqua 4K resin (UV cured)", 1260.0, 1.11, 26.0, "Phrozen Aqua 4K user guide, low end of 1260-1520 MPa and 26-28 MPa (matterhackers.com/r/6rhzC5); density is the liquid's"),
        resin("resin-aqua-8k", "Phrozen Aqua 8K V4 resin (UV cured)", 2433.0, 1.15, 35.0, "Phrozen Aqua 8K V4 user guide, low end of 2433-2848 MPa and 35-46 MPa; density assumed"),
        resin("resin-tr300", "Phrozen TR300 resin (UV cured)", 2745.4, 1.17, 56.5, "Phrozen TR300 user guide (matterhackers.com/r/RVVmYa); density is the liquid's"),
        resin("resin-tr300-baked", "Phrozen TR300 resin (UV + 150 C bake)", 4671.3, 1.17, 88.6, "Phrozen TR300 user guide (matterhackers.com/r/RVVmYa); density is the liquid's"),
        resin("resin-pc-gf", "Phrozen PC/GF-like Black resin (UV cured)", 2567.0, 1.12, 48.4, "Phrozen Rigid PC/GF-like Black user guide; density is the liquid's"),
    ]
}

/// The user's own `my_materials.json` in the study folder wins over the built-in list.
pub fn find(id: &str, folder: &Path) -> Result<Material> {
    let own = folder.join("my_materials.json");
    let mut all: Vec<Material> = match std::fs::read(&own) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", own.display()))?,
        Err(_) => Vec::new(),
    };
    all.extend(builtin());
    let found = all.into_iter().find(|m| m.id == id).ok_or_else(|| format!("there is no material called \"{id}\""))?;
    let ok = found.young > 0.0 && found.density > 0.0 && found.strength > 0.0 && (0.0..0.5).contains(&found.poisson);
    if ok { Ok(found) } else { Err(format!("material \"{id}\" has values that cannot be right")) }
}

/// Stress amplitude a machined part survives "for ever" (steel) or for 5e8 cycles (aluminium):
/// the usual textbook estimate from tensile strength. None where the estimate does not apply.
pub fn endurance(m: &Material) -> Option<f64> {
    let uts = m.tensile?;
    match m.family {
        Family::Steel => Some((0.5 * uts).min(700.0) * (4.51 * uts.powf(-0.265)).min(1.0)),
        Family::Aluminium => Some((0.4 * uts).min(130.0)),
        _ => None,
    }
}

/// Goodman margin for a load that goes from nothing to full and back.
pub fn fatigue_margin_zero_to_full(m: &Material, stress: f64) -> Option<f64> {
    let se = endurance(m)?;
    let half = stress / 2.0;
    (stress > 0.0).then(|| 1.0 / (half / se + half / m.tensile.unwrap_or(m.strength)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goodman_matches_a_hand_calculation() {
        // S355: Se = 0.5*510 * 4.51*510^-0.265 = 255*0.8644 = 220.4; at 100 MPa: 1/(50/220.4+50/510) = 3.078
        let s = builtin().into_iter().find(|m| m.id == "steel-s355").unwrap();
        assert!((endurance(&s).unwrap() - 220.4).abs() < 0.5, "{:?}", endurance(&s));
        assert!((fatigue_margin_zero_to_full(&s, 100.0).unwrap() - 3.078).abs() < 0.01);
    }
    #[test]
    fn resins_get_no_fatigue_number() {
        assert!(builtin().iter().filter(|m| m.family == Family::Resin).all(|m| endurance(m).is_none()));
    }
}
