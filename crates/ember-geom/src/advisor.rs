//! Which rotary mode? Roller, chuck, sphere or ring, from what the object
//! is and the diameters the machine profile's rotary takes (brief section
//! 4.4).
//!
//! `docs/geometry.md`, "Which rotary mode?", has the rules and the reasons.
//! Spheres and rings are named and no more: version 1 builds no shape, fit
//! check or warp for either (the owner, 2026-12-08).

use serde::Serialize;

use ember_core::error::{Problems, Result};
use ember_core::machine::{MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;

use crate::notice::{self, Notice};
use crate::surface::Surface;
use crate::text::mm;

/// What is to be engraved, as far as choosing a mode goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    /// A flat piece, a cylinder or a tapered tumbler.
    Shape(ObjectShape),
    /// A ball.
    Sphere {
        /// Its diameter.
        diameter_mm: Mm,
    },
    /// A ring.
    Ring {
        /// Its diameter.
        diameter_mm: Mm,
    },
}

/// What the advisor makes of one mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The mode to use.
    Recommended,
    /// It would hold the object, but another mode is better.
    Possible,
    /// It cannot hold the object.
    No,
}

/// The advisor's word on one mode of the rotary.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModeAdvice {
    /// The mode.
    pub mode: RotaryMode,
    /// What the advisor makes of it.
    pub verdict: Verdict,
    /// The smallest diameter the mode takes.
    pub min_diameter_mm: Mm,
    /// The largest.
    pub max_diameter_mm: Mm,
    /// Why, in a sentence.
    pub reason: String,
}

/// What the advisor recommends.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Advice {
    /// The mode to use; absent for a flat piece, and when no mode can hold
    /// the object.
    pub recommended: Option<RotaryMode>,
    /// Every mode the rotary has, with the advisor's word on each.
    pub modes: Vec<ModeAdvice>,
    /// What else there is to say.
    pub notices: Vec<Notice>,
}

impl Advice {
    /// Whether the object can be engraved: it is flat, or a mode holds it.
    pub fn is_ok(&self) -> bool {
        notice::no_problems(&self.notices)
    }

    /// `Ok` if the object can be engraved, otherwise an error that says
    /// why not.
    pub fn require_ok(&self) -> Result<()> {
        notice::refuse_problems("object", &self.notices)
    }
}

/// Recommends a rotary mode for `held` on the machine of `profile`.
/// `has_handle` says whether a round object has a handle, which cannot pass
/// over the rollers.
pub fn advise(profile: &MachineProfile, held: &Held, has_handle: bool) -> Result<Advice> {
    // The diameters to hold against each mode's range, narrowest and
    // widest, and the one mode that is meant for this kind of object.
    let mut problems = Problems::new();
    let (narrow, wide, tapered, only) = match *held {
        Held::Shape(shape) => {
            if let Err(error) = shape.validate() {
                for problem in error.problems() {
                    problems.add(&problem.field, problem.message.clone());
                }
            }
            problems.finish("object")?;
            if shape.is_flat() {
                return Ok(Advice {
                    recommended: None,
                    modes: Vec::new(),
                    notices: vec![Notice::note(
                        "flat",
                        "A flat piece lies on the bed and needs no rotary.",
                    )],
                });
            }
            let surface = Surface::of(&shape)?;
            (
                surface.narrow_radius() * 2.0,
                surface.wide_radius() * 2.0,
                surface.is_tapered(),
                None,
            )
        }
        Held::Sphere { diameter_mm } | Held::Ring { diameter_mm } => {
            problems.require_positive("diameter_mm", diameter_mm.get());
            problems.finish("object")?;
            let mode = if matches!(held, Held::Sphere { .. }) {
                RotaryMode::Sphere
            } else {
                RotaryMode::Ring
            };
            (diameter_mm, diameter_mm, false, Some(mode))
        }
    };

    let Some(rotary) = &profile.rotary else {
        return Ok(Advice {
            recommended: None,
            modes: Vec::new(),
            notices: vec![Notice::problem(
                "no_rotary",
                format!(
                    "The machine profile of {} has no rotary, and a round object needs one.",
                    profile.name
                ),
            )],
        });
    };

    let size = if narrow == wide {
        format!("{} across", mm(wide.get()))
    } else {
        format!("{} to {} across", mm(narrow.get()), mm(wide.get()))
    };
    let kind = match held {
        Held::Sphere { .. } => "sphere",
        Held::Ring { .. } => "ring",
        Held::Shape(_) if tapered => "tapered object",
        Held::Shape(_) => "cylinder",
    };

    // First, which modes can hold it at all.
    let mut modes: Vec<ModeAdvice> = rotary
        .modes
        .iter()
        .map(|range| {
            let takes = format!(
                "takes {} to {}",
                mm(range.min_diameter_mm.get()),
                mm(range.max_diameter_mm.get())
            );
            let meant_for = match only {
                Some(mode) => range.mode == mode,
                None => matches!(range.mode, RotaryMode::Roller | RotaryMode::Chuck),
            };
            let in_range = range.accepts(narrow) && range.accepts(wide);
            let (verdict, reason) = if !meant_for {
                (
                    Verdict::No,
                    format!("The {} mode is not for a {kind}.", range.mode),
                )
            } else if !in_range {
                (Verdict::No, format!("It {takes}; the {kind} is {size}."))
            } else {
                (Verdict::Possible, format!("It {takes}."))
            };
            ModeAdvice {
                mode: range.mode,
                verdict,
                min_diameter_mm: range.min_diameter_mm,
                max_diameter_mm: range.max_diameter_mm,
                reason,
            }
        })
        .collect();

    // Then, which of them is best.
    let possible = |modes: &[ModeAdvice], mode: RotaryMode| {
        modes
            .iter()
            .any(|advice| advice.mode == mode && advice.verdict == Verdict::Possible)
    };
    let (chuck, roller) = (
        possible(&modes, RotaryMode::Chuck),
        possible(&modes, RotaryMode::Roller),
    );
    let mut notices = Vec::new();
    let choice: Option<(RotaryMode, &str)> = match only {
        Some(mode) if possible(&modes, mode) => Some((mode, "Nothing else holds one.")),
        Some(_) => None,
        None if tapered && chuck => Some((
            RotaryMode::Chuck,
            "The chuck turns every row of a tapered object through the same known angle, so the \
             correction is exact.",
        )),
        None if has_handle && chuck => Some((
            RotaryMode::Chuck,
            "A handle cannot pass over the rollers; the chuck holds the object clear of them.",
        )),
        None if roller && !tapered && !has_handle => Some((
            RotaryMode::Roller,
            "Nothing has to be gripped or typed in, and the surface moves exactly as the canvas \
             says.",
        )),
        None if roller => {
            if tapered {
                notices.push(Notice::warning(
                    "taper_on_rollers",
                    "Only the rollers take this object. On rollers a tapered object is driven at \
                     an uncertain diameter and creeps along them as it turns: level it with the \
                     support module, and engrave a test first.",
                ));
            }
            if has_handle {
                notices.push(Notice::warning(
                    "handle_on_rollers",
                    "Only the rollers take this object, and its handle cannot pass over them: \
                     the design has to fit in the part of a turn that the handle leaves free.",
                ));
            }
            Some((RotaryMode::Roller, "It is the only mode that takes it."))
        }
        None if chuck => Some((RotaryMode::Chuck, "It is the only mode that takes it.")),
        None => None,
    };

    match choice {
        Some((mode, why)) => {
            for advice in &mut modes {
                if advice.mode == mode {
                    advice.verdict = Verdict::Recommended;
                    advice.reason = format!("{} {why}", advice.reason);
                }
            }
            if only.is_some() {
                notices.push(Notice::note(
                    "no_geometry_in_version_1",
                    format!(
                        "The {mode} mode holds it, and that is as far as version 1 goes: no \
                         wrap, fit check or correction is built for a {kind}."
                    ),
                ));
            }
        }
        None => notices.push(Notice::problem(
            "no_mode_fits",
            format!("No mode of {} takes a {kind} {size}.", rotary.name),
        )),
    }

    Ok(Advice {
        recommended: choice.map(|(mode, _)| mode),
        modes,
        notices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cylinder(diameter: f64) -> Held {
        Held::Shape(ObjectShape::Cylinder {
            diameter_mm: Mm::new(diameter),
        })
    }

    fn tapered(top: f64, bottom: f64) -> Held {
        Held::Shape(ObjectShape::Tapered {
            top_diameter_mm: Mm::new(top),
            bottom_diameter_mm: Mm::new(bottom),
            height_mm: Mm::new(150.0),
        })
    }

    fn advice(held: Held, has_handle: bool) -> Advice {
        advise(&MachineProfile::default(), &held, has_handle).unwrap()
    }

    fn verdicts(advice: &Advice) -> Vec<(RotaryMode, Verdict)> {
        advice
            .modes
            .iter()
            .map(|mode| (mode.mode, mode.verdict))
            .collect()
    }

    fn codes(advice: &Advice) -> Vec<&'static str> {
        advice.notices.iter().map(|notice| notice.code).collect()
    }

    use RotaryMode::{Chuck, Ring, Roller, Sphere};
    use Verdict::{No, Possible, Recommended};

    /// The table of `docs/geometry.md`, section 14, row by row, against the
    /// RA2 Pro's ranges: roller 3 to 198, chuck 0 to 100, sphere 25 to 100,
    /// ring 11 to 70 mm.
    #[test]
    fn a_cylinder_goes_on_the_rollers() {
        let advice = advice(cylinder(88.0), false);
        assert_eq!(advice.recommended, Some(Roller));
        assert_eq!(
            verdicts(&advice),
            [
                (Roller, Recommended),
                (Chuck, Possible),
                (Sphere, No),
                (Ring, No)
            ]
        );
        assert!(advice.is_ok() && advice.notices.is_empty());
        assert_eq!(
            advice.modes[0].reason,
            "It takes 3 mm to 198 mm. Nothing has to be gripped or typed in, and the surface \
             moves exactly as the canvas says."
        );
        assert_eq!(
            advice.modes[2].reason,
            "The sphere mode is not for a cylinder."
        );

        // Too thin for the rollers: the chuck, which takes anything up to
        // 100 mm.
        let thin = super::advise(&MachineProfile::default(), &cylinder(2.0), false).unwrap();
        assert_eq!(thin.recommended, Some(Chuck));
        assert_eq!(thin.modes[0].verdict, No);
        assert_eq!(
            thin.modes[0].reason,
            "It takes 3 mm to 198 mm; the cylinder is 2 mm across."
        );
        // Too wide for the chuck: the rollers.
        assert_eq!(advice_for(150.0).recommended, Some(Roller));
        // Too wide for anything.
        let huge = advice_for(250.0);
        assert_eq!(huge.recommended, None);
        assert!(!huge.is_ok());
        assert_eq!(codes(&huge), ["no_mode_fits"]);
        assert_eq!(
            huge.notices[0].message,
            "No mode of RA2 Pro takes a cylinder 250 mm across."
        );
        assert!(huge.require_ok().is_err());
    }

    fn advice_for(diameter: f64) -> Advice {
        advice(cylinder(diameter), false)
    }

    #[test]
    fn a_tapered_tumbler_or_a_handle_goes_in_the_chuck() {
        let tumbler = advice(tapered(88.0, 70.0), false);
        assert_eq!(tumbler.recommended, Some(Chuck));
        assert_eq!(
            verdicts(&tumbler),
            [
                (Roller, Possible),
                (Chuck, Recommended),
                (Sphere, No),
                (Ring, No)
            ]
        );
        assert!(tumbler.modes[1].reason.contains("the correction is exact"));
        assert!(tumbler.notices.is_empty());

        let mug = advice(cylinder(82.0), true);
        assert_eq!(mug.recommended, Some(Chuck));
        assert!(
            mug.modes[1]
                .reason
                .contains("A handle cannot pass over the rollers")
        );

        // Wider than the chuck takes at one end: the rollers, with a
        // warning.
        let wide = advice(tapered(110.0, 90.0), false);
        assert_eq!(wide.recommended, Some(Roller));
        assert_eq!(codes(&wide), ["taper_on_rollers"]);
        assert!(wide.is_ok());
        assert_eq!(
            wide.modes[1].reason,
            "It takes 0 mm to 100 mm; the tapered object is 90 mm to 110 mm across."
        );
        let jug = advice(cylinder(120.0), true);
        assert_eq!(jug.recommended, Some(Roller));
        assert_eq!(codes(&jug), ["handle_on_rollers"]);
        let both = advice(tapered(120.0, 105.0), true);
        assert_eq!(codes(&both), ["taper_on_rollers", "handle_on_rollers"]);
    }

    /// The advisor may name the sphere and ring modes; no geometry is built
    /// for them in version 1.
    #[test]
    fn a_sphere_and_a_ring_are_named_and_no_more() {
        let ball = advice(
            Held::Sphere {
                diameter_mm: Mm::new(60.0),
            },
            false,
        );
        assert_eq!(ball.recommended, Some(Sphere));
        assert_eq!(
            verdicts(&ball),
            [(Roller, No), (Chuck, No), (Sphere, Recommended), (Ring, No)]
        );
        assert_eq!(codes(&ball), ["no_geometry_in_version_1"]);
        assert!(ball.is_ok());
        assert_eq!(ball.modes[0].reason, "The roller mode is not for a sphere.");

        let ring = advice(
            Held::Ring {
                diameter_mm: Mm::new(20.0),
            },
            false,
        );
        assert_eq!(ring.recommended, Some(Ring));
        // Outside the ring mode's 11 to 70 mm, nothing holds it.
        let bangle = advice(
            Held::Ring {
                diameter_mm: Mm::new(75.0),
            },
            false,
        );
        assert_eq!(bangle.recommended, None);
        assert_eq!(
            bangle.notices[0].message,
            "No mode of RA2 Pro takes a ring 75 mm across."
        );
        assert_eq!(
            bangle.modes[3].reason,
            "It takes 11 mm to 70 mm; the ring is 75 mm across."
        );
    }

    #[test]
    fn a_flat_piece_needs_no_rotary_and_a_round_one_needs_one() {
        let flat = advice(Held::Shape(ObjectShape::Flat), false);
        assert_eq!(flat.recommended, None);
        assert!(flat.modes.is_empty());
        assert!(flat.is_ok());
        assert_eq!(codes(&flat), ["flat"]);

        let profile = MachineProfile {
            rotary: None,
            ..MachineProfile::default()
        };
        let none = advise(&profile, &cylinder(88.0), false).unwrap();
        assert_eq!(codes(&none), ["no_rotary"]);
        assert!(!none.is_ok());
        // A flat piece is still fine there.
        assert!(
            advise(&profile, &Held::Shape(ObjectShape::Flat), false)
                .unwrap()
                .is_ok()
        );
    }

    /// The ranges are the machine profile's, not built in: a rotary with
    /// rollers only never recommends a chuck.
    #[test]
    fn the_ranges_come_from_the_machine_profile() {
        let mut profile = MachineProfile::default();
        profile.rotary.as_mut().unwrap().modes.truncate(1);
        let advice = advise(&profile, &tapered(88.0, 70.0), false).unwrap();
        assert_eq!(advice.recommended, Some(Roller));
        assert_eq!(verdicts(&advice), [(Roller, Recommended)]);
        assert_eq!(codes(&advice), ["taper_on_rollers"]);
    }

    #[test]
    fn dimensions_that_make_no_sense_are_refused() {
        let error = advise(&MachineProfile::default(), &cylinder(0.0), false).unwrap_err();
        assert_eq!(error.problems()[0].field, "diameter_mm");
        let error = advise(
            &MachineProfile::default(),
            &Held::Sphere {
                diameter_mm: Mm::new(f64::NAN),
            },
            false,
        )
        .unwrap_err();
        assert_eq!(error.problems()[0].field, "diameter_mm");
    }

    #[test]
    fn the_advice_has_stable_json() {
        let value = serde_json::to_value(advice(tapered(88.0, 70.0), false)).unwrap();
        assert_eq!(value["recommended"], "chuck");
        assert_eq!(value["modes"][0]["mode"], "roller");
        assert_eq!(value["modes"][0]["verdict"], "possible");
        assert_eq!(value["modes"][1]["verdict"], "recommended");
        assert_eq!(value["modes"][2]["verdict"], "no");
        assert_eq!(value["modes"][1]["min_diameter_mm"], 0.0);
        assert_eq!(value["modes"][1]["max_diameter_mm"], 100.0);
        assert!(value["modes"][1]["reason"].is_string());
        assert!(value["notices"].as_array().unwrap().is_empty());
        let none = serde_json::to_value(advice(cylinder(250.0), false)).unwrap();
        assert!(none["recommended"].is_null());
    }
}
