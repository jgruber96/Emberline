//! Materials and what a burn does to them.
//!
//! The one property every conversion depends on is [`BurnResult`]: whether
//! the laser leaves the material lighter or darker. It drives automatic
//! inversion (brief section 3), and this module is the only place that rule
//! is written down.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Problems, Result};
use crate::id::MaterialId;
use crate::machine::LaserKind;

/// What the burn looks like against the untouched material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BurnResult {
    /// The burn comes out lighter than the material: powder coat removed to
    /// bare metal, slate or glass fractured to pale grey.
    Light,
    /// The burn comes out darker than the material: wood, leather.
    Dark,
}

impl BurnResult {
    /// Both results.
    pub const ALL: [BurnResult; 2] = [BurnResult::Light, BurnResult::Dark];

    /// How strongly a point must be marked (0 = untouched, 1 = fully marked)
    /// for the finished piece to show the picture luminance `luminance`
    /// (0 = black, 1 = white). Both are linear-light quantities; see
    /// [`crate::tone`].
    ///
    /// On a dark-burning material the dark parts of the picture are burned;
    /// on a light-burning one the bright parts are. The input is clamped to
    /// 0..=1.
    ///
    /// ```
    /// use ember_core::material::BurnResult;
    ///
    /// // A white highlight: left alone on wood, fully burned on slate.
    /// assert_eq!(BurnResult::Dark.mark_for_luminance(1.0), 0.0);
    /// assert_eq!(BurnResult::Light.mark_for_luminance(1.0), 1.0);
    /// ```
    pub fn mark_for_luminance(self, luminance: f64) -> f64 {
        let luminance = luminance.clamp(0.0, 1.0);
        match self {
            BurnResult::Light => luminance,
            BurnResult::Dark => 1.0 - luminance,
        }
    }

    /// The inverse of [`BurnResult::mark_for_luminance`]: the picture
    /// luminance that a mark of strength `mark` shows as. The burn preview
    /// uses it to turn a predicted burn back into a picture.
    pub fn luminance_for_mark(self, mark: f64) -> f64 {
        // The mapping is its own inverse.
        self.mark_for_luminance(mark)
    }

    /// Whether a photo must be inverted before it is sent to the laser, so
    /// that the bright areas of the picture are the areas that get burned.
    pub const fn inverts_photo(self) -> bool {
        matches!(self, BurnResult::Light)
    }

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            BurnResult::Light => "light",
            BurnResult::Dark => "dark",
        }
    }
}

impl fmt::Display for BurnResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The families of material the owner engraves, one per row of the table in
/// section 3 of the brief.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialFamily {
    /// Powder-coated metal, typically tumblers on the rotary.
    PowderCoat,
    /// Wood: boards, coasters, cutting boards.
    Wood,
    /// Slate, stone and glass.
    StoneAndGlass,
    /// Leather patches and tags.
    Leather,
    /// Acrylic sheet; the burn result depends on its colour.
    Acrylic,
    /// Bare and anodized metal, and plastics; the burn result varies.
    MetalAndPlastic,
}

impl MaterialFamily {
    /// Every family, in the order of the brief's table.
    pub const ALL: [MaterialFamily; 6] = [
        MaterialFamily::PowderCoat,
        MaterialFamily::Wood,
        MaterialFamily::StoneAndGlass,
        MaterialFamily::Leather,
        MaterialFamily::Acrylic,
        MaterialFamily::MetalAndPlastic,
    ];

    /// A display name.
    pub const fn label(self) -> &'static str {
        match self {
            MaterialFamily::PowderCoat => "Powder coat",
            MaterialFamily::Wood => "Wood",
            MaterialFamily::StoneAndGlass => "Slate, stone and glass",
            MaterialFamily::Leather => "Leather",
            MaterialFamily::Acrylic => "Acrylic",
            MaterialFamily::MetalAndPlastic => "Metal and plastic",
        }
    }

    /// The burn result the brief gives for the whole family, or `None` where
    /// it depends on the particular material (acrylic by colour; metals and
    /// plastics vary) and has to be chosen per material.
    pub const fn typical_burn_result(self) -> Option<BurnResult> {
        match self {
            MaterialFamily::PowderCoat | MaterialFamily::StoneAndGlass => Some(BurnResult::Light),
            MaterialFamily::Wood | MaterialFamily::Leather => Some(BurnResult::Dark),
            MaterialFamily::Acrylic | MaterialFamily::MetalAndPlastic => None,
        }
    }

    /// The kinds of laser the brief lists for the family, in the order it
    /// lists them. The order is not a preference: the brief states none.
    pub const fn typical_lasers(self) -> &'static [LaserKind] {
        match self {
            MaterialFamily::PowderCoat
            | MaterialFamily::Wood
            | MaterialFamily::StoneAndGlass
            | MaterialFamily::Leather => &[LaserKind::BlueDiode],
            MaterialFamily::Acrylic => &[LaserKind::BlueDiode, LaserKind::Infrared],
            MaterialFamily::MetalAndPlastic => &[LaserKind::Infrared],
        }
    }
}

impl fmt::Display for MaterialFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A material that artwork is prepared for.
///
/// Power and speed are deliberately not here: proven settings live in the
/// logbook, keyed by material, module and operation, and Emberline ships no
/// invented numbers (brief section 5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// Key the logbook files this material's entries under.
    pub id: MaterialId,
    /// Display name. The do-not-laser list of brief section 5 is matched
    /// against it: [`Material::do_not_laser`], in [`crate::safety`].
    pub name: String,
    /// The family the material belongs to.
    pub family: MaterialFamily,
    /// Whether a burn comes out lighter or darker than the material.
    pub burn_result: BurnResult,
    /// The kinds of laser that mark it, in no order of preference. A job on
    /// this material must use a module of one of these kinds
    /// ([`crate::job::Job::validate`]).
    pub lasers: Vec<LaserKind>,
    /// Anything the owner should know before burning it. May be empty.
    pub notes: String,
}

impl Material {
    /// A material in `family` with that family's usual lasers and no notes.
    pub fn new(
        id: MaterialId,
        name: impl Into<String>,
        family: MaterialFamily,
        burn_result: BurnResult,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            family,
            burn_result,
            lasers: family.typical_lasers().to_vec(),
            notes: String::new(),
        }
    }

    /// The built-in materials: one for each kind of material whose burn
    /// result the brief states outright. Metals and plastics are absent
    /// because their result varies; the owner adds those himself and says
    /// which way each one burns.
    pub fn builtin() -> Vec<Material> {
        let material = |id: &str, name: &str, family: MaterialFamily, burn_result, notes: &str| {
            let id = MaterialId::new(id).expect("built-in material ids are valid");
            Material {
                notes: notes.to_owned(),
                ..Material::new(id, name, family, burn_result)
            }
        };
        vec![
            material(
                "powder-coat",
                "Powder coat",
                MaterialFamily::PowderCoat,
                BurnResult::Light,
                "The coating is removed and bare metal shows.",
            ),
            material("wood", "Wood", MaterialFamily::Wood, BurnResult::Dark, ""),
            material(
                "slate",
                "Slate",
                MaterialFamily::StoneAndGlass,
                BurnResult::Light,
                "",
            ),
            material(
                "stone",
                "Stone",
                MaterialFamily::StoneAndGlass,
                BurnResult::Light,
                "",
            ),
            material(
                "glass",
                "Glass",
                MaterialFamily::StoneAndGlass,
                BurnResult::Light,
                "May need a coating before it will mark.",
            ),
            material(
                "leather",
                "Leather",
                MaterialFamily::Leather,
                BurnResult::Dark,
                "",
            ),
            material(
                "black-acrylic",
                "Black acrylic",
                MaterialFamily::Acrylic,
                BurnResult::Light,
                "Marks pale. Other colours of acrylic burn differently.",
            ),
        ]
    }

    /// Checks that the material is usable, listing every problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("material")
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        problems.require_text("name", &self.name);
        problems.require(
            !self.lasers.is_empty(),
            "lasers",
            "must list at least one laser kind",
        );
        for (index, kind) in self.lasers.iter().enumerate() {
            problems.require(
                !self.lasers[..index].contains(kind),
                &format!("lasers[{index}]"),
                format!("{kind} is listed more than once"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_burn_marks_the_dark_parts() {
        let dark = BurnResult::Dark;
        assert_eq!(dark.mark_for_luminance(0.0), 1.0);
        assert_eq!(dark.mark_for_luminance(1.0), 0.0);
        assert_eq!(dark.mark_for_luminance(0.25), 0.75);
        assert!(!dark.inverts_photo());
    }

    #[test]
    fn light_burn_marks_the_bright_parts() {
        let light = BurnResult::Light;
        assert_eq!(light.mark_for_luminance(0.0), 0.0);
        assert_eq!(light.mark_for_luminance(1.0), 1.0);
        assert_eq!(light.mark_for_luminance(0.25), 0.25);
        assert!(light.inverts_photo());
    }

    #[test]
    fn mark_and_luminance_are_inverse_and_clamped() {
        assert_eq!(BurnResult::ALL.map(BurnResult::label), ["light", "dark"]);
        for burn in BurnResult::ALL {
            for step in 0..=20 {
                let luminance = f64::from(step) / 20.0;
                let back = burn.luminance_for_mark(burn.mark_for_luminance(luminance));
                assert!(
                    (back - luminance).abs() < 1e-12,
                    "{burn} {luminance} -> {back}"
                );
            }
            assert_eq!(burn.mark_for_luminance(-0.5), burn.mark_for_luminance(0.0));
            assert_eq!(burn.mark_for_luminance(1.5), burn.mark_for_luminance(1.0));
        }
    }

    /// The burn result and module columns of the table in brief section 3.
    #[test]
    fn families_match_the_brief() {
        use LaserKind::{BlueDiode, Infrared};
        use MaterialFamily::*;
        let table: [(MaterialFamily, Option<BurnResult>, &[LaserKind]); 6] = [
            (PowderCoat, Some(BurnResult::Light), &[BlueDiode]),
            (Wood, Some(BurnResult::Dark), &[BlueDiode]),
            (StoneAndGlass, Some(BurnResult::Light), &[BlueDiode]),
            (Leather, Some(BurnResult::Dark), &[BlueDiode]),
            (Acrylic, None, &[BlueDiode, Infrared]),
            (MetalAndPlastic, None, &[Infrared]),
        ];
        assert_eq!(MaterialFamily::ALL.len(), table.len());
        for ((family, burn, lasers), listed) in table.into_iter().zip(MaterialFamily::ALL) {
            assert_eq!(family, listed);
            assert_eq!(family.typical_burn_result(), burn, "{family}");
            assert_eq!(family.typical_lasers(), lasers, "{family}");
            assert!(!family.label().is_empty());
        }
    }

    #[test]
    fn builtin_materials_are_valid_unique_and_consistent_with_their_family() {
        let materials = Material::builtin();
        assert_eq!(materials.len(), 7);
        for (index, material) in materials.iter().enumerate() {
            material.validate().unwrap();
            assert!(
                materials[..index]
                    .iter()
                    .all(|other| other.id != material.id),
                "{} appears twice",
                material.id
            );
            assert_eq!(material.lasers, material.family.typical_lasers());
            if let Some(typical) = material.family.typical_burn_result() {
                assert_eq!(material.burn_result, typical, "{}", material.id);
            }
        }
        // No built-in claims a burn result for a family where it varies,
        // except black acrylic, which the brief states outright.
        let varies: Vec<_> = materials
            .iter()
            .filter(|m| m.family.typical_burn_result().is_none())
            .map(|m| (m.id.as_str(), m.burn_result))
            .collect();
        assert_eq!(varies, [("black-acrylic", BurnResult::Light)]);
    }

    #[test]
    fn builtin_burn_results() {
        let burn = |id: &str| {
            Material::builtin()
                .into_iter()
                .find(|m| m.id.as_str() == id)
                .unwrap()
                .burn_result
        };
        assert_eq!(burn("powder-coat"), BurnResult::Light);
        assert_eq!(burn("wood"), BurnResult::Dark);
        assert_eq!(burn("slate"), BurnResult::Light);
        assert_eq!(burn("stone"), BurnResult::Light);
        assert_eq!(burn("glass"), BurnResult::Light);
        assert_eq!(burn("leather"), BurnResult::Dark);
    }

    #[test]
    fn validation() {
        let id = MaterialId::new("oak").unwrap();
        let mut material = Material::new(id, "Oak", MaterialFamily::Wood, BurnResult::Dark);
        assert_eq!(material.lasers, [LaserKind::BlueDiode]);
        material.validate().unwrap();

        material.name.clear();
        material.lasers = vec![
            LaserKind::Infrared,
            LaserKind::BlueDiode,
            LaserKind::Infrared,
        ];
        let error = material.validate().unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["name", "lasers[2]"]);

        material.lasers.clear();
        let error = material.validate().unwrap_err();
        assert!(error.problems().iter().any(|p| p.field == "lasers"));
    }

    #[test]
    fn json_shape_is_stable() {
        let glass = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "glass")
            .unwrap();
        let value = serde_json::to_value(&glass).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "id": "glass",
                "name": "Glass",
                "family": "stone_and_glass",
                "burn_result": "light",
                "lasers": ["blue_diode"],
                "notes": "May need a coating before it will mark."
            })
        );
        assert_eq!(serde_json::from_value::<Material>(value).unwrap(), glass);
    }
}
