//! The job: what is being engraved, on what, with which laser module and on
//! which grid.
//!
//! A [`Job`] is the context every engine crate shares. It deliberately holds
//! no pixels, no paths and no per-algorithm parameters (threshold, dither
//! method, font, ...): artwork is passed to the engine crates alongside it,
//! and each crate owns the parameters of its own algorithms.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Problems, Result};
use crate::geometry::{PixelSize, Size};
use crate::id::{MaterialId, ModuleId};
use crate::json::{self, Document};
use crate::machine::{LaserModule, MachineProfile, RotaryMode};
use crate::material::{BurnResult, Material, MaterialFamily};
use crate::object::ObjectShape;
use crate::settings::LaserSettings;
use crate::tone::ToneCurve;
use crate::units::LineInterval;

/// What the artwork started as. The four kinds are the four source
/// workspaces of the app (brief section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// A photograph: continuous tone, turned into laser dots.
    Photo,
    /// Clip art, a logo or a silhouette: traced to filled shapes.
    ClipArt,
    /// A name or other text: set in a font and converted to outlines.
    Text,
    /// A hand drawing photographed on paper: traced to outlines or
    /// centrelines.
    Drawing,
}

impl SourceKind {
    /// Every source kind, in the order the brief lists them.
    pub const ALL: [SourceKind; 4] = [
        SourceKind::Photo,
        SourceKind::ClipArt,
        SourceKind::Text,
        SourceKind::Drawing,
    ];

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            SourceKind::Photo => "photo",
            SourceKind::ClipArt => "clip art",
            SourceKind::Text => "text",
            SourceKind::Drawing => "drawing",
        }
    }
}

impl fmt::Display for SourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What the laser does with one layer of artwork. The logbook keeps one
/// entry per material, module and operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// Raster engraving of a 1-bit image: each pixel is a dot that is either
    /// burned or not.
    DitherEngrave,
    /// Raster engraving with the power varied by grey level, for materials
    /// where that gives real tone (mainly wood).
    GrayscaleEngrave,
    /// Closed vector shapes filled in by scanning back and forth.
    FillEngrave,
    /// Vector paths followed once by the beam, for centreline traces and
    /// outlines.
    Score,
}

impl Operation {
    /// Every operation.
    pub const ALL: [Operation; 4] = [
        Operation::DitherEngrave,
        Operation::GrayscaleEngrave,
        Operation::FillEngrave,
        Operation::Score,
    ];

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            Operation::DitherEngrave => "dithered engrave",
            Operation::GrayscaleEngrave => "grayscale engrave",
            Operation::FillEngrave => "filled engrave",
            Operation::Score => "score",
        }
    }

    /// Whether the layer's artwork is a raster on the machine grid.
    pub const fn is_raster(self) -> bool {
        matches!(self, Operation::DitherEngrave | Operation::GrayscaleEngrave)
    }

    /// Whether the layer's artwork is vector paths.
    pub const fn is_vector(self) -> bool {
        !self.is_raster()
    }

    /// Whether the operation scans line by line and so has a line interval.
    /// Only scoring, which follows the path itself, does not.
    pub const fn needs_line_interval(self) -> bool {
        !matches!(self, Operation::Score)
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// One layer of a job: one operation with its own settings, which becomes
/// one layer in the control software.
///
/// A photo job has a single raster layer. A multi-tone trace has one filled
/// layer per grey level, each with its own power. A layer of vector artwork
/// ([`crate::vector::VectorLayer`]) belongs to the job layer of the same
/// name, which is why names are unique within a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobLayer {
    /// Display name, unique within the job.
    pub name: String,
    /// What the laser does with this layer.
    pub operation: Operation,
    /// Spacing of the scan lines. Required for every operation except
    /// [`Operation::Score`], where it must be absent. For a raster layer it
    /// is also the pixel pitch of the output image. It must be one of the
    /// intervals Emberline offers ([`LineInterval::check_offered`]), which
    /// [`Job::validate`] checks.
    pub line_interval_mm: Option<LineInterval>,
    /// Power, speed and passes, each with its origin; absent where unknown.
    pub settings: LaserSettings,
    /// The material's measured tone response for this operation, from the
    /// logbook. Raster layers only; `None` means no correction is applied.
    pub tone_curve: Option<ToneCurve>,
}

impl JobLayer {
    /// A layer with no settings and no tone curve yet.
    pub fn new(
        name: impl Into<String>,
        operation: Operation,
        line_interval: Option<LineInterval>,
    ) -> Self {
        Self {
            name: name.into(),
            operation,
            line_interval_mm: line_interval,
            settings: LaserSettings::empty(),
            tone_curve: None,
        }
    }

    /// The pixel dimensions of this layer's raster for a design of
    /// `design_size`: the size snapped to the machine grid.
    ///
    /// Fails for a vector layer, for a layer without a line interval, and for
    /// a size the grid cannot represent.
    pub fn grid_size(&self, design_size: Size) -> Result<PixelSize> {
        if !self.operation.is_raster() {
            return Err(Error::invalid(
                "layer",
                "operation",
                format!("a {} layer has no pixel grid", self.operation),
            ));
        }
        let interval = self.line_interval_mm.ok_or_else(|| {
            Error::invalid(
                "layer",
                "line_interval_mm",
                "is required for a raster layer",
            )
        })?;
        interval.grid_size(design_size)
    }

    fn collect(&self, design_size: Size, top_speed_mm_per_s: f64, problems: &mut Problems) {
        problems.require_text("name", &self.name);
        match (self.operation.needs_line_interval(), self.line_interval_mm) {
            (true, None) => {
                problems.add(
                    "line_interval_mm",
                    format!("is required for {}", self.operation),
                );
            }
            (false, Some(_)) => {
                problems.add(
                    "line_interval_mm",
                    format!("must be absent for {}", self.operation),
                );
            }
            (true, Some(interval)) => {
                // Only the intervals Emberline offers: a whole number of
                // lines per cm that the control software takes as typed and
                // a PNG records exactly.
                if let Err(error) = interval.check_offered() {
                    for problem in error.problems() {
                        problems.add("line_interval_mm", problem.message.clone());
                    }
                }
            }
            (false, None) => {}
        }
        if self.tone_curve.is_some() && !self.operation.is_raster() {
            problems.add("tone_curve", "applies only to raster layers");
        }
        // A bad design size is reported once, on the job; here only a size
        // that is fine in itself but does not fit this layer's grid.
        if self.operation.is_raster()
            && design_size.is_positive()
            && let Some(interval) = self.line_interval_mm
            && let Err(error) = interval.grid_size(design_size)
        {
            for problem in error.problems() {
                problems.add(
                    "line_interval_mm",
                    format!("design {}: {}", problem.field, problem.message),
                );
            }
        }
        problems.scope("settings", |p| self.settings.collect(top_speed_mm_per_s, p));
    }
}

/// The shared description of one engraving job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    /// Display name of the job.
    pub name: String,
    /// What the artwork started as.
    pub source: SourceKind,
    /// The material, copied into the job so the job stands on its own.
    pub material: Material,
    /// The laser module to use, by its id in the machine profile.
    pub module: ModuleId,
    /// The object being engraved.
    pub object: ObjectShape,
    /// How a round object is held on the rotary. Required for a cylinder or
    /// tapered tumbler, absent for a flat object.
    pub rotary_mode: Option<RotaryMode>,
    /// The size of the design as engraved, measured on the object's surface:
    /// for a round object the width runs round the circumference.
    pub design_size_mm: Size,
    /// The layers of the job, at least one.
    pub layers: Vec<JobLayer>,
}

impl Job {
    /// A small, valid job for documentation, tests and `emberline-cli job
    /// example`: a photo dithered onto a flat piece of wood with the 20 W
    /// blue module, at a line interval equal to that module's spot.
    ///
    /// Its settings are empty, because Emberline ships no invented power or
    /// speed numbers.
    pub fn example() -> Self {
        let wood = Material::new(
            MaterialId::new("wood").expect("the example material id is valid"),
            "Wood",
            MaterialFamily::Wood,
            BurnResult::Dark,
        );
        let interval = LineInterval::offered(125).expect("125 lines per cm is offered");
        Self {
            name: "Photo on a wooden coaster".to_owned(),
            source: SourceKind::Photo,
            material: wood,
            module: ModuleId::new("blue-20w").expect("the example module id is valid"),
            object: ObjectShape::Flat,
            rotary_mode: None,
            design_size_mm: Size::new(90.0, 90.0),
            layers: vec![JobLayer::new(
                "Photo",
                Operation::DitherEngrave,
                Some(interval),
            )],
        }
    }

    /// The laser module this job uses, looked up in `profile`.
    pub fn module_in<'a>(&self, profile: &'a MachineProfile) -> Result<&'a LaserModule> {
        profile.module(&self.module).ok_or_else(|| {
            Error::invalid(
                "job",
                "module",
                format!("{} is not a module of {}", self.module, profile.name),
            )
        })
    }

    /// Checks the job against the machine it is for, listing every problem
    /// found.
    ///
    /// This is a check that the description is complete and consistent: the
    /// module exists and is of a kind that marks the material, the rotary
    /// mode agrees with the object and is one the machine has, every layer
    /// has what its operation needs, and every setting is within range.
    ///
    /// It is not a check that the job physically fits. Margins, wrap, focus,
    /// clearance, and whether the object's diameter is within the range of
    /// its rotary mode are `ember-geom`'s checks.
    pub fn validate(&self, profile: &MachineProfile) -> Result<()> {
        let mut problems = Problems::new();

        problems.require_text("name", &self.name);
        problems.scope("material", |p| self.material.collect(p));
        match profile.module(&self.module) {
            None => problems.add(
                "module",
                format!("{} is not a module of {}", self.module, profile.name),
            ),
            Some(module) => {
                let marks: Vec<&str> = self.material.lasers.iter().map(|k| k.label()).collect();
                problems.require(
                    self.material.lasers.contains(&module.kind),
                    "module",
                    format!(
                        "the laser of {} is {}, but {} is marked by: {}",
                        module.id,
                        module.kind,
                        self.material.name,
                        marks.join(", ")
                    ),
                );
            }
        }
        problems.scope("object", |p| self.object.collect(p));

        match (self.object.needs_rotary(), self.rotary_mode) {
            (false, None) => {}
            (false, Some(_)) => problems.add("rotary_mode", "must be absent for a flat object"),
            (true, None) => {
                problems.add(
                    "rotary_mode",
                    "is required for an object turned on the rotary",
                );
            }
            (true, Some(mode)) => match &profile.rotary {
                None => problems.add("rotary_mode", format!("{} has no rotary", profile.name)),
                Some(rotary) => problems.require(
                    rotary.range(mode).is_some(),
                    "rotary_mode",
                    format!("{} has no {mode} mode", rotary.name),
                ),
            },
        }

        problems.scope("design_size_mm", |p| self.design_size_mm.collect(p));

        problems.require(
            !self.layers.is_empty(),
            "layers",
            "must have at least one layer",
        );
        for (index, layer) in self.layers.iter().enumerate() {
            problems.scope(&format!("layers[{index}]"), |p| {
                layer.collect(self.design_size_mm, profile.top_speed_mm_per_s, p);
                let duplicate = self.layers[..index]
                    .iter()
                    .any(|other| other.name == layer.name);
                p.require(
                    !duplicate,
                    "name",
                    format!("{:?} is used more than once", layer.name),
                );
            });
        }

        problems.finish("job")
    }

    /// Reads a job from its JSON document form. The result is not yet
    /// checked against a machine; call [`Job::validate`].
    pub fn from_json(text: &str) -> Result<Self> {
        json::from_json(text)
    }

    /// Writes the job in its JSON document form.
    pub fn to_json(&self) -> Result<String> {
        json::to_json(self)
    }
}

impl Document for Job {
    const FORMAT: &'static str = "emberline.job";
    const VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::settings::Setting;
    use crate::units::Mm;

    fn profile() -> MachineProfile {
        MachineProfile::default()
    }

    fn interval(mm: f64) -> LineInterval {
        LineInterval::from_mm(mm).unwrap()
    }

    /// A name on a powder-coated tapered tumbler, scored, on the chuck.
    fn tumbler_job() -> Job {
        let powder_coat = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "powder-coat")
            .unwrap();
        Job {
            name: "Team tumbler".to_owned(),
            source: SourceKind::Text,
            material: powder_coat,
            module: ModuleId::new("blue-20w").unwrap(),
            object: ObjectShape::Tapered {
                top_diameter_mm: Mm::new(88.0),
                bottom_diameter_mm: Mm::new(70.0),
                height_mm: Mm::new(150.0),
            },
            rotary_mode: Some(RotaryMode::Chuck),
            design_size_mm: Size::new(70.0, 25.0),
            layers: vec![
                JobLayer::new("Name", Operation::FillEngrave, Some(interval(0.08))),
                JobLayer::new("Outline", Operation::Score, None),
            ],
        }
    }

    fn problem_fields(job: &Job, profile: &MachineProfile) -> Vec<String> {
        match job.validate(profile) {
            Ok(()) => Vec::new(),
            Err(error) => {
                assert_eq!(error.kind(), ErrorKind::Invalid);
                error.problems().iter().map(|p| p.field.clone()).collect()
            }
        }
    }

    #[test]
    fn the_example_job_is_valid_for_the_default_machine() {
        let job = Job::example();
        let profile = profile();
        job.validate(&profile).unwrap();
        // Its interval is the blue module's spot-matched interval.
        let module = job.module_in(&profile).unwrap();
        assert_eq!(
            job.layers[0].line_interval_mm,
            Some(module.spot_matched_interval().unwrap())
        );
        // No invented numbers.
        assert_eq!(job.layers[0].settings, LaserSettings::empty());
        // The example material is the built-in wood.
        let wood = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "wood")
            .unwrap();
        assert_eq!(job.material, wood);
    }

    #[test]
    fn a_rotary_job_is_valid() {
        assert!(problem_fields(&tumbler_job(), &profile()).is_empty());
    }

    #[test]
    fn operation_properties() {
        use Operation::*;
        let table = [
            (DitherEngrave, true, true),
            (GrayscaleEngrave, true, true),
            (FillEngrave, false, true),
            (Score, false, false),
        ];
        assert_eq!(Operation::ALL.len(), table.len());
        for (operation, raster, interval) in table {
            assert_eq!(operation.is_raster(), raster, "{operation}");
            assert_eq!(operation.is_vector(), !raster, "{operation}");
            assert_eq!(operation.needs_line_interval(), interval, "{operation}");
        }
        assert_eq!(
            SourceKind::ALL.map(SourceKind::label),
            ["photo", "clip art", "text", "drawing"]
        );
    }

    #[test]
    fn a_raster_layer_snaps_the_design_to_the_grid() {
        let job = Job::example();
        let grid = job.layers[0].grid_size(job.design_size_mm).unwrap();
        assert_eq!(grid, PixelSize::new(1125, 1125));
        let engraved = interval(0.08).physical_size(grid);
        assert!((engraved.width.get() - 90.0).abs() < 1e-9);
    }

    #[test]
    fn only_raster_layers_have_a_grid() {
        let job = tumbler_job();
        let error = job.layers[0].grid_size(job.design_size_mm).unwrap_err();
        assert_eq!(error.problems()[0].field, "operation");
        let missing = JobLayer::new("Photo", Operation::DitherEngrave, None);
        let error = missing.grid_size(Size::new(10.0, 10.0)).unwrap_err();
        assert_eq!(error.problems()[0].field, "line_interval_mm");
    }

    #[test]
    fn module_must_exist_in_the_profile() {
        let mut job = Job::example();
        job.module = ModuleId::new("co2-55w").unwrap();
        assert_eq!(problem_fields(&job, &profile()), ["module"]);
        let error = job.module_in(&profile()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("co2-55w is not a module of xTool S1"),
            "{error}"
        );
    }

    /// Wood is marked by the blue diode. A job that puts it under the
    /// infrared module contradicts its own material.
    #[test]
    fn the_module_must_be_of_a_kind_that_marks_the_material() {
        let mut job = Job::example();
        job.module = ModuleId::new("ir-2w").unwrap();
        let error = job.validate(&profile()).unwrap_err();
        assert_eq!(error.problems().len(), 1);
        assert_eq!(error.problems()[0].field, "module");
        assert_eq!(
            error.problems()[0].message,
            "the laser of ir-2w is infrared, but Wood is marked by: blue diode"
        );

        // Black acrylic takes either, as the brief says.
        job.material = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "black-acrylic")
            .unwrap();
        assert!(problem_fields(&job, &profile()).is_empty());
        job.module = ModuleId::new("blue-20w").unwrap();
        assert!(problem_fields(&job, &profile()).is_empty());

        // Once the owner has found that a material does take the other
        // module, adding the kind to the material makes the job valid.
        let mut job = Job::example();
        job.module = ModuleId::new("ir-2w").unwrap();
        job.material
            .lasers
            .push(crate::machine::LaserKind::Infrared);
        assert!(problem_fields(&job, &profile()).is_empty());
    }

    #[test]
    fn rotary_mode_must_agree_with_the_object() {
        let mut flat = Job::example();
        flat.rotary_mode = Some(RotaryMode::Roller);
        assert_eq!(problem_fields(&flat, &profile()), ["rotary_mode"]);

        let mut round = tumbler_job();
        round.rotary_mode = None;
        assert_eq!(problem_fields(&round, &profile()), ["rotary_mode"]);
    }

    #[test]
    fn rotary_mode_must_be_one_the_machine_offers() {
        let job = tumbler_job();

        let mut no_rotary = profile();
        no_rotary.rotary = None;
        let error = job.validate(&no_rotary).unwrap_err();
        assert_eq!(error.problems()[0].field, "rotary_mode");
        assert!(
            error.to_string().contains("xTool S1 has no rotary"),
            "{error}"
        );

        let mut roller_only = profile();
        roller_only.rotary.as_mut().unwrap().modes.truncate(1);
        let error = job.validate(&roller_only).unwrap_err();
        assert!(
            error.to_string().contains("RA2 Pro has no chuck mode"),
            "{error}"
        );
    }

    #[test]
    fn line_interval_must_match_the_operation() {
        let mut job = tumbler_job();
        job.layers[0].line_interval_mm = None;
        job.layers[1].line_interval_mm = Some(interval(0.1));
        assert_eq!(
            problem_fields(&job, &profile()),
            ["layers[0].line_interval_mm", "layers[1].line_interval_mm"]
        );
    }

    /// The owner's rule of 2026-12-08: whole numbers of lines per cm, from
    /// 10 to 300, for every layer that is scanned line by line.
    #[test]
    fn a_line_interval_must_be_one_that_is_offered() {
        // A raster layer at the blue module's shorter spot axis: 166.67
        // lines per cm.
        let mut photo = Job::example();
        photo.layers[0].line_interval_mm = Some(interval(0.06));
        let error = photo.validate(&profile()).unwrap_err();
        assert_eq!(error.problems().len(), 1, "{error}");
        assert_eq!(error.problems()[0].field, "layers[0].line_interval_mm");
        assert!(
            error.problems()[0]
                .message
                .ends_with("the nearest is 167 lines per cm, which is 0.059880239520958084 mm"),
            "{error}"
        );

        // A filled vector layer is scanned too, and past 300 is refused.
        let mut name = tumbler_job();
        name.layers[0].line_interval_mm = Some(interval(0.03));
        assert_eq!(
            problem_fields(&name, &profile()),
            ["layers[0].line_interval_mm"]
        );

        // Every offered interval is accepted.
        for lines in [10, 100, 125, 167, 300] {
            photo.layers[0].line_interval_mm = Some(LineInterval::offered(lines).unwrap());
            assert!(
                problem_fields(&photo, &profile()).is_empty(),
                "{lines} lines per cm"
            );
        }
    }

    #[test]
    fn tone_curves_are_for_raster_layers_only() {
        let mut job = tumbler_job();
        job.layers[0].tone_curve = Some(ToneCurve::identity());
        assert_eq!(problem_fields(&job, &profile()), ["layers[0].tone_curve"]);

        let mut photo = Job::example();
        photo.layers[0].tone_curve = Some(ToneCurve::identity());
        assert!(problem_fields(&photo, &profile()).is_empty());
    }

    #[test]
    fn settings_are_checked_against_the_machine() {
        let mut job = Job::example();
        job.layers[0].settings.speed_mm_per_s = Some(Setting::manual(650.0));
        job.layers[0].settings.power_percent = Some(Setting::manual(60.0));
        assert_eq!(
            problem_fields(&job, &profile()),
            ["layers[0].settings.speed_mm_per_s.value"]
        );

        // The same speed is fine on a faster machine.
        let mut faster = profile();
        faster.top_speed_mm_per_s = 800.0;
        assert!(problem_fields(&job, &faster).is_empty());
    }

    #[test]
    fn a_design_too_small_for_the_grid_is_reported_on_the_layer() {
        let mut job = Job::example();
        job.design_size_mm = Size::new(0.03, 90.0);
        let error = job.validate(&profile()).unwrap_err();
        assert_eq!(error.problems().len(), 1);
        assert_eq!(error.problems()[0].field, "layers[0].line_interval_mm");
        assert!(
            error.problems()[0].message.starts_with("design width:"),
            "{error}"
        );
    }

    #[test]
    fn validation_lists_every_problem() {
        let mut job = tumbler_job();
        job.name.clear();
        job.material.name.clear();
        job.object = ObjectShape::Cylinder {
            diameter_mm: Mm::new(-88.0),
        };
        job.design_size_mm = Size::new(0.0, 25.0);
        job.layers[1].name = "Name".to_owned();
        job.layers[1].settings.passes = Some(Setting::manual(0));
        assert_eq!(
            problem_fields(&job, &profile()),
            [
                "name",
                "material.name",
                "object.diameter_mm",
                "design_size_mm.width",
                "layers[1].settings.passes.value",
                "layers[1].name",
            ]
        );

        job.layers.clear();
        assert!(problem_fields(&job, &profile()).contains(&"layers".to_owned()));
    }

    /// Pins the on-disk and over-the-wire shape of a job.
    #[test]
    fn json_shape_is_stable() {
        let value = serde_json::to_value(Job::example()).unwrap();
        let expected = serde_json::json!({
            "name": "Photo on a wooden coaster",
            "source": "photo",
            "material": {
                "id": "wood",
                "name": "Wood",
                "family": "wood",
                "burn_result": "dark",
                "lasers": ["blue_diode"],
                "notes": ""
            },
            "module": "blue-20w",
            "object": { "shape": "flat" },
            "rotary_mode": null,
            "design_size_mm": { "width": 90.0, "height": 90.0 },
            "layers": [
                {
                    "name": "Photo",
                    "operation": "dither_engrave",
                    "line_interval_mm": 0.08,
                    "settings": { "power_percent": null, "speed_mm_per_s": null, "passes": null },
                    "tone_curve": null
                }
            ]
        });
        assert_eq!(value, expected);
    }

    #[test]
    fn document_round_trip() {
        let mut job = tumbler_job();
        job.layers[0].settings.power_percent = Some(Setting::proven(55.0));
        let text = job.to_json().unwrap();
        assert!(text.contains(r#""format": "emberline.job""#));
        let back = Job::from_json(&text).unwrap();
        assert_eq!(back, job);
        back.validate(&profile()).unwrap();
    }

    #[test]
    fn a_profile_document_is_not_a_job() {
        let text = profile().to_json().unwrap();
        let error = Job::from_json(&text).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error.to_string().contains("emberline.machine-profile"),
            "{error}"
        );
    }
}
