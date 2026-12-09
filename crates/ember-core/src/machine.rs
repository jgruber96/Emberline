//! The machine profile: the laser, its modules, the riser and the rotary.
//!
//! The profile is plain data. [`MachineProfile::xtool_s1`] is the built-in
//! default, seeded from section 2 of `docs/brief.md`; every value in it is
//! editable, because published figures vary between sources. Figures the
//! brief marks as unknown or inferred carry that status in the data (see
//! [`Unconfirmed`]), so code that relies on one can say so.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Problems, Result};
use crate::geometry::Size;
use crate::id::ModuleId;
use crate::json::{self, Document};
use crate::units::{LineInterval, Mm};

/// The kind of laser source in a module. Materials name the kinds that mark
/// them, so a material stays valid when the machine or its modules change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaserKind {
    /// A blue diode laser, the general-purpose module.
    BlueDiode,
    /// An infrared laser (1064 nm on the xTool S1), for metal, plastic and
    /// black acrylic.
    Infrared,
}

impl LaserKind {
    /// Every kind of laser, blue diode first.
    pub const ALL: [LaserKind; 2] = [LaserKind::BlueDiode, LaserKind::Infrared];

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            LaserKind::BlueDiode => "blue diode",
            LaserKind::Infrared => "infrared",
        }
    }
}

impl fmt::Display for LaserKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The published dimensions of a laser spot: its longer and shorter axis.
///
/// Which machine axis each one lies along is a separate fact,
/// [`SpotOrientation`]. Use [`LaserModule::effective_spot`] for calculations.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpotSize {
    /// The longer axis of the spot.
    pub long: Mm,
    /// The shorter axis of the spot; equal to `long` for a round spot.
    pub short: Mm,
}

impl SpotSize {
    /// A spot from bare millimetre values, longer axis first.
    pub const fn new(long_mm: f64, short_mm: f64) -> Self {
        Self {
            long: Mm::new(long_mm),
            short: Mm::new(short_mm),
        }
    }

    /// Whether both axes are the same, so orientation does not matter.
    pub fn is_round(self) -> bool {
        self.long == self.short
    }
}

/// How a module's spot axes run relative to the machine's X and Y.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotOrientation {
    /// Not yet confirmed on the real machine. Calculations then treat the
    /// spot as its longer axis in both directions, as the brief instructs.
    Unconfirmed,
    /// The longer axis runs along the machine's X.
    LongAxisAlongX,
    /// The longer axis runs along the machine's Y.
    LongAxisAlongY,
}

/// One laser module that can be fitted to the machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaserModule {
    /// Key by which jobs and logbook entries refer to this module.
    pub id: ModuleId,
    /// Display name, such as `20 W blue diode`.
    pub name: String,
    /// The kind of laser source.
    pub kind: LaserKind,
    /// Optical output power in watts.
    pub optical_power_w: f64,
    /// Wavelength in nanometres, when the source of the profile states it.
    pub wavelength_nm: Option<f64>,
    /// Published spot dimensions.
    pub spot_mm: SpotSize,
    /// Which way the spot's axes run, if that has been confirmed.
    pub spot_orientation: SpotOrientation,
}

impl LaserModule {
    /// The spot extent to calculate with: `width` along X, `height` along Y.
    ///
    /// While the orientation is [`SpotOrientation::Unconfirmed`] the longer
    /// axis is used in both directions, which is what brief section 2 says
    /// to do until the orientation has been checked on the machine.
    pub fn effective_spot(&self) -> Size {
        let SpotSize { long, short } = self.spot_mm;
        match self.spot_orientation {
            SpotOrientation::Unconfirmed => Size {
                width: long,
                height: long,
            },
            SpotOrientation::LongAxisAlongX => Size {
                width: long,
                height: short,
            },
            SpotOrientation::LongAxisAlongY => Size {
                width: short,
                height: long,
            },
        }
    }

    /// The offered line interval nearest to the one at which adjacent scan
    /// lines exactly touch, which is the effective spot height.
    ///
    /// Emberline offers whole numbers of lines per cm from 10 to 300 only
    /// ([`LineInterval::check_offered`]), so a spot of 0.08 mm gives 125
    /// lines per cm exactly, one of 0.06 mm gives 167 (it would be 166.67),
    /// and the infrared module's 0.03 mm gives 300, the finest offered,
    /// where the lines no longer quite touch.
    ///
    /// It is a neutral place to start when the logbook has nothing for a
    /// material, not a recommendation; the line-interval calibration card is
    /// how the owner finds the right value.
    ///
    /// This takes the scan lines to run along X, so that their spacing is
    /// across Y. That is an assumption about the machine still to be
    /// confirmed; `docs/xtool-facts.md` lists it.
    pub fn spot_matched_interval(&self) -> Result<LineInterval> {
        Ok(LineInterval::new(self.effective_spot().height)?.nearest_offered())
    }

    fn collect(&self, problems: &mut Problems) {
        problems.require_text("name", &self.name);
        problems.require_positive("optical_power_w", self.optical_power_w);
        if let Some(wavelength) = self.wavelength_nm {
            problems.require_positive("wavelength_nm", wavelength);
        }
        problems.scope("spot_mm", |p| {
            p.require_positive("long", self.spot_mm.long.get());
            p.require_positive("short", self.spot_mm.short.get());
            p.require(
                self.spot_mm.long >= self.spot_mm.short,
                "long",
                "must not be smaller than short",
            );
        });
    }
}

/// A way of holding an object on the rotary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RotaryMode {
    /// The object rests on two driven rollers.
    Roller,
    /// The object is gripped by a chuck and turned about its axis.
    Chuck,
    /// The sphere attachment.
    Sphere,
    /// The ring attachment.
    Ring,
}

impl RotaryMode {
    /// Every mode, in the order the brief lists them.
    pub const ALL: [RotaryMode; 4] = [
        RotaryMode::Roller,
        RotaryMode::Chuck,
        RotaryMode::Sphere,
        RotaryMode::Ring,
    ];

    /// A short name for messages and lists.
    pub const fn label(self) -> &'static str {
        match self {
            RotaryMode::Roller => "roller",
            RotaryMode::Chuck => "chuck",
            RotaryMode::Sphere => "sphere",
            RotaryMode::Ring => "ring",
        }
    }
}

impl fmt::Display for RotaryMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The object diameters one rotary mode accepts, as published.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotaryRange {
    /// The mode this range is for.
    pub mode: RotaryMode,
    /// Smallest object diameter.
    pub min_diameter_mm: Mm,
    /// Largest object diameter.
    pub max_diameter_mm: Mm,
}

impl RotaryRange {
    /// Whether an object of this diameter is within the range, ends included.
    pub fn accepts(&self, diameter: Mm) -> bool {
        diameter >= self.min_diameter_mm && diameter <= self.max_diameter_mm
    }
}

/// A rotary attachment and the modes it offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rotary {
    /// Display name, such as `RA2 Pro`.
    pub name: String,
    /// The modes on offer, each with its diameter range.
    pub modes: Vec<RotaryRange>,
}

impl Rotary {
    /// The diameter range for `mode`, if this rotary offers it.
    pub fn range(&self, mode: RotaryMode) -> Option<&RotaryRange> {
        self.modes.iter().find(|range| range.mode == mode)
    }
}

/// A riser base that lifts the machine to make room for taller objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Riser {
    /// Display name.
    pub name: String,
    /// Whether fitting it opens the enclosure, so the setup is no longer a
    /// Class 1 laser product.
    pub opens_enclosure: bool,
    /// Height of the riser itself.
    pub height_mm: Mm,
    /// How many height positions its base plate adjusts across.
    pub base_plate_positions: u8,
    /// Tallest object that fits with the riser in place.
    pub max_object_height_mm: Mm,
    /// Whether `max_object_height_mm` has been measured on the real machine.
    /// The built-in figure is inferred, so this starts out `false`.
    pub max_object_height_confirmed: bool,
}

/// A figure in a machine profile that has not been confirmed on the real
/// machine. See [`MachineProfile::unconfirmed`].
///
/// It is derived from the profile and reported, never read from a file, so it
/// can be written as JSON but not read back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "fact", content = "module", rename_all = "snake_case")]
pub enum Unconfirmed {
    /// The working area is a published figure that sources disagree on; check
    /// it against the bed size xTool Studio shows.
    WorkingArea,
    /// The riser's object-height limit is inferred rather than measured.
    RiserMaxObjectHeight,
    /// Which way the long and short spot axes of this module run is unknown.
    SpotOrientation(ModuleId),
}

impl fmt::Display for Unconfirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unconfirmed::WorkingArea => f.write_str(
                "working area: published figure; check it against the bed size the control \
                 software shows",
            ),
            Unconfirmed::RiserMaxObjectHeight => {
                f.write_str("riser object-height limit: inferred, not measured; measure it once")
            }
            Unconfirmed::SpotOrientation(module) => write!(
                f,
                "spot orientation of module {module}: unknown, so the longer spot axis is \
                 assumed in both directions"
            ),
        }
    }
}

/// Everything Emberline knows about the laser it prepares artwork for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineProfile {
    /// Display name of the machine.
    pub name: String,
    /// Whether the machine is enclosed as shipped (a Class 1 laser product).
    pub enclosed: bool,
    /// The area the laser head can reach.
    pub working_area_mm: Size,
    /// Whether `working_area_mm` has been checked against the bed size the
    /// control software shows.
    pub working_area_confirmed: bool,
    /// Fastest head speed, in millimetres per second.
    pub top_speed_mm_per_s: f64,
    /// Tallest object that fits without a riser.
    pub max_object_height_mm: Mm,
    /// The laser modules available, main module first.
    pub modules: Vec<LaserModule>,
    /// The riser base in use, if any.
    pub riser: Option<Riser>,
    /// The rotary attachment available, if any.
    pub rotary: Option<Rotary>,
    /// The software that drives the laser; Emberline only prepares files for
    /// it.
    pub control_software: String,
}

impl MachineProfile {
    /// The built-in default profile: the owner's xTool S1 with its 20 W blue
    /// and 2 W infrared modules, the open riser base and the RA2 Pro rotary,
    /// exactly as listed in section 2 of `docs/brief.md`.
    ///
    /// The blue module's wavelength is left out because the brief does not
    /// state it.
    pub fn xtool_s1() -> Self {
        let module_id = |text: &str| ModuleId::new(text).expect("built-in module ids are valid");
        let range = |mode, min: f64, max: f64| RotaryRange {
            mode,
            min_diameter_mm: Mm::new(min),
            max_diameter_mm: Mm::new(max),
        };
        Self {
            name: "xTool S1".to_owned(),
            enclosed: true,
            working_area_mm: Size::new(498.0, 319.0),
            working_area_confirmed: false,
            top_speed_mm_per_s: 600.0,
            max_object_height_mm: Mm::new(42.0),
            modules: vec![
                LaserModule {
                    id: module_id("blue-20w"),
                    name: "20 W blue diode".to_owned(),
                    kind: LaserKind::BlueDiode,
                    optical_power_w: 20.0,
                    wavelength_nm: None,
                    spot_mm: SpotSize::new(0.08, 0.06),
                    spot_orientation: SpotOrientation::Unconfirmed,
                },
                LaserModule {
                    id: module_id("ir-2w"),
                    name: "2 W infrared".to_owned(),
                    kind: LaserKind::Infrared,
                    optical_power_w: 2.0,
                    wavelength_nm: Some(1064.0),
                    spot_mm: SpotSize::new(0.03, 0.03),
                    spot_orientation: SpotOrientation::Unconfirmed,
                },
            ],
            riser: Some(Riser {
                name: "xTool S1 Riser Base".to_owned(),
                opens_enclosure: true,
                height_mm: Mm::new(106.0),
                base_plate_positions: 4,
                max_object_height_mm: Mm::new(133.5),
                max_object_height_confirmed: false,
            }),
            rotary: Some(Rotary {
                name: "RA2 Pro".to_owned(),
                modes: vec![
                    range(RotaryMode::Roller, 3.0, 198.0),
                    range(RotaryMode::Chuck, 0.0, 100.0),
                    range(RotaryMode::Sphere, 25.0, 100.0),
                    range(RotaryMode::Ring, 11.0, 70.0),
                ],
            }),
            control_software: "xTool Studio".to_owned(),
        }
    }

    /// The module with this id, if the profile has one.
    pub fn module(&self, id: &ModuleId) -> Option<&LaserModule> {
        self.modules.iter().find(|module| &module.id == id)
    }

    /// The first module of this kind, if the profile has one.
    pub fn module_of_kind(&self, kind: LaserKind) -> Option<&LaserModule> {
        self.modules.iter().find(|module| module.kind == kind)
    }

    /// Whether the setup is still a Class 1 laser product: the machine is
    /// enclosed and no fitted riser opens the enclosure.
    ///
    /// When this is `false` the first-run checklist says so once and reminds
    /// the owner about laser safety glasses (brief section 2).
    pub fn is_class_1(&self) -> bool {
        self.enclosed
            && !self
                .riser
                .as_ref()
                .is_some_and(|riser| riser.opens_enclosure)
    }

    /// The tallest object that fits in the current setup: the riser's limit
    /// when a riser is fitted, otherwise the machine's own.
    pub fn max_object_height(&self) -> Mm {
        match &self.riser {
            Some(riser) => riser.max_object_height_mm,
            None => self.max_object_height_mm,
        }
    }

    /// The figures in this profile that still need confirming on the real
    /// machine, in a stable order. Empty once everything has been checked.
    pub fn unconfirmed(&self) -> Vec<Unconfirmed> {
        let mut list = Vec::new();
        if !self.working_area_confirmed {
            list.push(Unconfirmed::WorkingArea);
        }
        if self
            .riser
            .as_ref()
            .is_some_and(|riser| !riser.max_object_height_confirmed)
        {
            list.push(Unconfirmed::RiserMaxObjectHeight);
        }
        for module in &self.modules {
            let unknown = module.spot_orientation == SpotOrientation::Unconfirmed;
            if unknown && !module.spot_mm.is_round() {
                list.push(Unconfirmed::SpotOrientation(module.id.clone()));
            }
        }
        list
    }

    /// Checks that the profile is usable, listing every problem found.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("machine profile")
    }

    fn collect(&self, problems: &mut Problems) {
        problems.require_text("name", &self.name);
        problems.require_text("control_software", &self.control_software);
        problems.scope("working_area_mm", |p| self.working_area_mm.collect(p));
        problems.require_positive("top_speed_mm_per_s", self.top_speed_mm_per_s);
        problems.require_positive("max_object_height_mm", self.max_object_height_mm.get());

        problems.require(
            !self.modules.is_empty(),
            "modules",
            "must list at least one module",
        );
        for (index, module) in self.modules.iter().enumerate() {
            problems.scope(&format!("modules[{index}]"), |p| {
                module.collect(p);
                let duplicate = self.modules[..index]
                    .iter()
                    .any(|other| other.id == module.id);
                p.require(
                    !duplicate,
                    "id",
                    format!("{} is used more than once", module.id),
                );
            });
        }

        if let Some(riser) = &self.riser {
            problems.scope("riser", |p| {
                p.require_text("name", &riser.name);
                p.require_positive("height_mm", riser.height_mm.get());
                p.require(
                    riser.base_plate_positions >= 1,
                    "base_plate_positions",
                    "must be 1 or more",
                );
                p.require_positive("max_object_height_mm", riser.max_object_height_mm.get());
            });
        }

        if let Some(rotary) = &self.rotary {
            problems.scope("rotary", |p| {
                p.require_text("name", &rotary.name);
                p.require(
                    !rotary.modes.is_empty(),
                    "modes",
                    "must list at least one mode",
                );
                for (index, range) in rotary.modes.iter().enumerate() {
                    p.scope(&format!("modes[{index}]"), |p| {
                        p.require_non_negative("min_diameter_mm", range.min_diameter_mm.get());
                        p.require_positive("max_diameter_mm", range.max_diameter_mm.get());
                        p.require(
                            range.max_diameter_mm >= range.min_diameter_mm,
                            "max_diameter_mm",
                            "must not be smaller than min_diameter_mm",
                        );
                        let duplicate = rotary.modes[..index]
                            .iter()
                            .any(|other| other.mode == range.mode);
                        p.require(
                            !duplicate,
                            "mode",
                            format!("{} is listed more than once", range.mode),
                        );
                    });
                }
            });
        }
    }

    /// Reads a profile from its JSON document form and validates it.
    pub fn from_json(text: &str) -> Result<Self> {
        let profile: Self = json::from_json(text)?;
        profile.validate()?;
        Ok(profile)
    }

    /// Reads a profile from the JSON document at `path` and validates it.
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let profile: Self = json::read_file(path)?;
        profile.validate()?;
        Ok(profile)
    }

    /// Writes the profile in its JSON document form.
    pub fn to_json(&self) -> Result<String> {
        json::to_json(self)
    }
}

/// The default profile is the built-in xTool S1.
impl Default for MachineProfile {
    fn default() -> Self {
        Self::xtool_s1()
    }
}

impl Document for MachineProfile {
    const FORMAT: &'static str = "emberline.machine-profile";
    const VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    fn id(text: &str) -> ModuleId {
        ModuleId::new(text).unwrap()
    }

    /// Every figure of section 2 of the brief, value by value. If the brief
    /// changes, this test and `xtool_s1` change together.
    #[test]
    fn default_profile_matches_the_brief() {
        let profile = MachineProfile::default();
        assert_eq!(profile, MachineProfile::xtool_s1());

        // Machine: xTool S1, enclosed.
        assert_eq!(profile.name, "xTool S1");
        assert!(profile.enclosed);
        // Working area 498 x 319 mm, to be confirmed against Studio.
        assert_eq!(profile.working_area_mm, Size::new(498.0, 319.0));
        assert!(!profile.working_area_confirmed);
        // Top speed 600 mm/s.
        assert_eq!(profile.top_speed_mm_per_s, 600.0);
        // 42 mm without the riser.
        assert_eq!(profile.max_object_height_mm, Mm::new(42.0));
        // Control software.
        assert_eq!(profile.control_software, "xTool Studio");

        // Main module: 20 W blue diode, spot 0.08 x 0.06 mm.
        assert_eq!(profile.modules.len(), 2);
        let blue = &profile.modules[0];
        assert_eq!(blue.id, id("blue-20w"));
        assert_eq!(blue.kind, LaserKind::BlueDiode);
        assert_eq!(blue.optical_power_w, 20.0);
        assert_eq!(blue.wavelength_nm, None);
        assert_eq!(blue.spot_mm, SpotSize::new(0.08, 0.06));
        assert_eq!(blue.spot_orientation, SpotOrientation::Unconfirmed);

        // Second module: 2 W infrared, 1064 nm, spot 0.03 x 0.03 mm.
        let infrared = &profile.modules[1];
        assert_eq!(infrared.id, id("ir-2w"));
        assert_eq!(infrared.kind, LaserKind::Infrared);
        assert_eq!(infrared.optical_power_w, 2.0);
        assert_eq!(infrared.wavelength_nm, Some(1064.0));
        assert_eq!(infrared.spot_mm, SpotSize::new(0.03, 0.03));

        // Riser base: open, 106 mm tall, four base plate positions, max object
        // height 133.5 mm (inferred).
        let riser = profile.riser.as_ref().unwrap();
        assert_eq!(riser.name, "xTool S1 Riser Base");
        assert!(riser.opens_enclosure);
        assert_eq!(riser.height_mm, Mm::new(106.0));
        assert_eq!(riser.base_plate_positions, 4);
        assert_eq!(riser.max_object_height_mm, Mm::new(133.5));
        assert!(!riser.max_object_height_confirmed);

        // Rotary: RA2 Pro; roller 3-198, chuck 0-100, sphere 25-100, ring 11-70.
        let rotary = profile.rotary.as_ref().unwrap();
        assert_eq!(rotary.name, "RA2 Pro");
        let ranges: Vec<_> = rotary
            .modes
            .iter()
            .map(|r| (r.mode, r.min_diameter_mm.get(), r.max_diameter_mm.get()))
            .collect();
        assert_eq!(
            ranges,
            [
                (RotaryMode::Roller, 3.0, 198.0),
                (RotaryMode::Chuck, 0.0, 100.0),
                (RotaryMode::Sphere, 25.0, 100.0),
                (RotaryMode::Ring, 11.0, 70.0),
            ]
        );
    }

    #[test]
    fn default_profile_is_valid() {
        MachineProfile::default().validate().unwrap();
    }

    #[test]
    fn module_lookup() {
        let profile = MachineProfile::default();
        assert_eq!(profile.module(&id("ir-2w")).unwrap().name, "2 W infrared");
        assert!(profile.module(&id("co2-55w")).is_none());
        assert_eq!(
            profile.module_of_kind(LaserKind::BlueDiode).unwrap().id,
            id("blue-20w")
        );
        assert_eq!(
            profile.module_of_kind(LaserKind::Infrared).unwrap().id,
            id("ir-2w")
        );
    }

    #[test]
    fn unconfirmed_spot_is_treated_as_the_longer_axis_both_ways() {
        let mut module = MachineProfile::default().modules.remove(0);
        assert_eq!(module.effective_spot(), Size::new(0.08, 0.08));
        assert_eq!(module.spot_matched_interval().unwrap().mm(), 0.08);

        module.spot_orientation = SpotOrientation::LongAxisAlongX;
        assert_eq!(module.effective_spot(), Size::new(0.08, 0.06));
        // 0.06 mm is 166.67 lines per cm, which is not offered; the nearest
        // that is, 167, is what a job may use.
        assert_eq!(
            module.spot_matched_interval().unwrap(),
            LineInterval::offered(167).unwrap()
        );

        module.spot_orientation = SpotOrientation::LongAxisAlongY;
        assert_eq!(module.effective_spot(), Size::new(0.06, 0.08));
        assert_eq!(module.spot_matched_interval().unwrap().mm(), 0.08);
    }

    #[test]
    fn the_spot_matched_interval_is_always_one_that_is_offered() {
        let profile = MachineProfile::default();
        for module in &profile.modules {
            let interval = module.spot_matched_interval().unwrap();
            assert!(interval.is_offered(), "{}: {interval}", module.id);
        }
        // The infrared module's 0.03 mm spot would be 333.33 lines per cm,
        // past the finest offered.
        let infrared = profile.module_of_kind(LaserKind::Infrared).unwrap();
        assert_eq!(
            infrared.spot_matched_interval().unwrap(),
            LineInterval::offered(300).unwrap()
        );
    }

    #[test]
    fn the_open_riser_takes_the_setup_out_of_class_1() {
        let mut profile = MachineProfile::xtool_s1();
        assert!(!profile.is_class_1());
        assert_eq!(profile.max_object_height(), Mm::new(133.5));

        profile.riser = None;
        assert!(profile.is_class_1());
        assert_eq!(profile.max_object_height(), Mm::new(42.0));

        profile.enclosed = false;
        assert!(!profile.is_class_1());
    }

    #[test]
    fn unconfirmed_lists_the_open_questions_and_shrinks_as_they_are_settled() {
        let mut profile = MachineProfile::xtool_s1();
        // The infrared spot is round, so its orientation is not a question.
        assert_eq!(
            profile.unconfirmed(),
            [
                Unconfirmed::WorkingArea,
                Unconfirmed::RiserMaxObjectHeight,
                Unconfirmed::SpotOrientation(id("blue-20w")),
            ]
        );

        profile.working_area_confirmed = true;
        profile.riser.as_mut().unwrap().max_object_height_confirmed = true;
        profile.modules[0].spot_orientation = SpotOrientation::LongAxisAlongX;
        assert!(profile.unconfirmed().is_empty());
    }

    #[test]
    fn unconfirmed_reads_as_a_sentence_and_serializes_by_fact() {
        let question = Unconfirmed::SpotOrientation(id("blue-20w"));
        assert!(question.to_string().contains("blue-20w"));
        assert_eq!(
            serde_json::to_value(&question).unwrap(),
            serde_json::json!({ "fact": "spot_orientation", "module": "blue-20w" })
        );
        assert_eq!(
            serde_json::to_value(Unconfirmed::WorkingArea).unwrap(),
            serde_json::json!({ "fact": "working_area" })
        );
    }

    #[test]
    fn rotary_ranges() {
        let profile = MachineProfile::default();
        let rotary = profile.rotary.as_ref().unwrap();
        let roller = rotary.range(RotaryMode::Roller).unwrap();
        assert!(roller.accepts(Mm::new(3.0)));
        assert!(roller.accepts(Mm::new(88.0)));
        assert!(roller.accepts(Mm::new(198.0)));
        assert!(!roller.accepts(Mm::new(2.9)));
        assert!(!roller.accepts(Mm::new(198.1)));
        assert!(!roller.accepts(Mm::new(f64::NAN)));
        let ring = rotary.range(RotaryMode::Ring).unwrap();
        assert!(!ring.accepts(Mm::new(88.0)));

        let only_chuck = Rotary {
            name: "Chuck only".to_owned(),
            modes: vec![rotary.modes[1]],
        };
        assert!(only_chuck.range(RotaryMode::Roller).is_none());
    }

    #[test]
    fn validation_lists_every_problem() {
        let mut profile = MachineProfile::xtool_s1();
        profile.name = " ".to_owned();
        profile.working_area_mm = Size::new(0.0, 319.0);
        profile.top_speed_mm_per_s = f64::NAN;
        profile.modules[0].spot_mm = SpotSize::new(0.05, 0.06);
        profile.modules[1].id = id("blue-20w");
        profile.modules[1].wavelength_nm = Some(0.0);
        profile.riser.as_mut().unwrap().base_plate_positions = 0;
        let rotary = profile.rotary.as_mut().unwrap();
        rotary.modes[0].max_diameter_mm = Mm::new(1.0);
        rotary.modes[3].mode = RotaryMode::Chuck;

        let error = profile.validate().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "name",
                "working_area_mm.width",
                "top_speed_mm_per_s",
                "modules[0].spot_mm.long",
                "modules[1].wavelength_nm",
                "modules[1].id",
                "riser.base_plate_positions",
                "rotary.modes[0].max_diameter_mm",
                "rotary.modes[3].mode",
            ]
        );
    }

    #[test]
    fn a_profile_needs_at_least_one_module_and_one_rotary_mode() {
        let mut profile = MachineProfile::xtool_s1();
        profile.modules.clear();
        profile.rotary.as_mut().unwrap().modes.clear();
        let error = profile.validate().unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["modules", "rotary.modes"]);
    }

    #[test]
    fn a_profile_without_riser_or_rotary_is_valid() {
        let mut profile = MachineProfile::xtool_s1();
        profile.riser = None;
        profile.rotary = None;
        profile.validate().unwrap();
        assert_eq!(
            MachineProfile::from_json(&profile.to_json().unwrap()).unwrap(),
            profile
        );
    }

    /// Pins the on-disk and over-the-wire shape. The app's TypeScript types
    /// are written against exactly these names.
    #[test]
    fn json_shape_is_stable() {
        let value = serde_json::to_value(MachineProfile::default()).unwrap();
        let expected = serde_json::json!({
            "name": "xTool S1",
            "enclosed": true,
            "working_area_mm": { "width": 498.0, "height": 319.0 },
            "working_area_confirmed": false,
            "top_speed_mm_per_s": 600.0,
            "max_object_height_mm": 42.0,
            "modules": [
                {
                    "id": "blue-20w",
                    "name": "20 W blue diode",
                    "kind": "blue_diode",
                    "optical_power_w": 20.0,
                    "wavelength_nm": null,
                    "spot_mm": { "long": 0.08, "short": 0.06 },
                    "spot_orientation": "unconfirmed"
                },
                {
                    "id": "ir-2w",
                    "name": "2 W infrared",
                    "kind": "infrared",
                    "optical_power_w": 2.0,
                    "wavelength_nm": 1064.0,
                    "spot_mm": { "long": 0.03, "short": 0.03 },
                    "spot_orientation": "unconfirmed"
                }
            ],
            "riser": {
                "name": "xTool S1 Riser Base",
                "opens_enclosure": true,
                "height_mm": 106.0,
                "base_plate_positions": 4,
                "max_object_height_mm": 133.5,
                "max_object_height_confirmed": false
            },
            "rotary": {
                "name": "RA2 Pro",
                "modes": [
                    { "mode": "roller", "min_diameter_mm": 3.0, "max_diameter_mm": 198.0 },
                    { "mode": "chuck", "min_diameter_mm": 0.0, "max_diameter_mm": 100.0 },
                    { "mode": "sphere", "min_diameter_mm": 25.0, "max_diameter_mm": 100.0 },
                    { "mode": "ring", "min_diameter_mm": 11.0, "max_diameter_mm": 70.0 }
                ]
            },
            "control_software": "xTool Studio"
        });
        assert_eq!(value, expected);
    }

    #[test]
    fn document_round_trip() {
        let profile = MachineProfile::default();
        let text = profile.to_json().unwrap();
        assert!(text.contains(r#""format": "emberline.machine-profile""#));
        assert!(text.contains(r#""version": 1"#));
        assert!(text.ends_with("}\n"));
        assert_eq!(MachineProfile::from_json(&text).unwrap(), profile);
    }

    #[test]
    fn from_json_rejects_an_invalid_profile() {
        let mut profile = MachineProfile::xtool_s1();
        profile.top_speed_mm_per_s = -1.0;
        let text = profile.to_json().unwrap();
        let error = MachineProfile::from_json(&text).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(error.problems()[0].field, "top_speed_mm_per_s");
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let text = MachineProfile::default().to_json().unwrap().replace(
            r#""enclosed": true,"#,
            r#""enclosed": true, "enclosd": false,"#,
        );
        // A profile with a misspelt key is the right kind of file with wrong
        // contents: invalid input, located in the text.
        let error = MachineProfile::from_json(&text).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        let message = error.to_string();
        assert!(message.contains("unknown field `enclosd`"), "{message}");
        assert!(message.contains("at line 6 column"), "{message}");
    }

    #[test]
    fn read_loads_and_validates_a_profile_file() {
        let dir = std::env::temp_dir();
        let unique = format!("emberline-core-profile-{}", std::process::id());

        let good = dir.join(format!("{unique}-good.json"));
        std::fs::write(&good, MachineProfile::xtool_s1().to_json().unwrap()).unwrap();
        let read = MachineProfile::read(&good);
        std::fs::remove_file(&good).unwrap();
        assert_eq!(read.unwrap(), MachineProfile::xtool_s1());

        let mut invalid = MachineProfile::xtool_s1();
        invalid.modules.clear();
        let bad = dir.join(format!("{unique}-bad.json"));
        std::fs::write(&bad, invalid.to_json().unwrap()).unwrap();
        let read = MachineProfile::read(&bad);
        std::fs::remove_file(&bad).unwrap();
        let error = read.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(error.problems()[0].field, "modules");

        let missing = MachineProfile::read(dir.join(format!("{unique}-missing.json")));
        assert_eq!(missing.unwrap_err().kind(), ErrorKind::Io);
    }

    #[test]
    fn labels() {
        let kinds: Vec<_> = LaserKind::ALL.iter().map(ToString::to_string).collect();
        assert_eq!(kinds, ["blue diode", "infrared"]);
        let labels: Vec<_> = RotaryMode::ALL.iter().map(|mode| mode.label()).collect();
        assert_eq!(labels, ["roller", "chuck", "sphere", "ring"]);
    }
}
