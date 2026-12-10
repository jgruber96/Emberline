//! What holds a round object up, and how far that tilts it.
//!
//! In the chuck an object's axis is level. On the rollers a cylinder lies
//! level too, but a tapered tumbler does not: its wide end stands higher in
//! the cradle the two rollers make, so its top line, where the laser works,
//! slopes. `docs/geometry.md`, "Tilt", derives what is here.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::units::Mm;

use crate::surface::Surface;

/// The two rollers of the rotary: what has to be measured of them to say
/// how an object lies on them.
///
/// The RA2's rollers can be set at three distances from each other; give
/// the distance in use.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollerCradle {
    /// The diameter of each roller.
    pub roller_diameter_mm: Mm,
    /// The distance between the two rollers' axes.
    pub roller_spacing_mm: Mm,
}

impl RollerCradle {
    /// Two rollers `roller_diameter` across, their axes `roller_spacing`
    /// apart.
    pub fn new(roller_diameter: Mm, roller_spacing: Mm) -> Result<Self> {
        let cradle = Self {
            roller_diameter_mm: roller_diameter,
            roller_spacing_mm: roller_spacing,
        };
        cradle.validate()?;
        Ok(cradle)
    }

    /// Checks that both dimensions are finite and greater than zero, and
    /// that the rollers do not overlap.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        self.collect(&mut problems);
        problems.finish("roller cradle")
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        let (diameter, spacing) = (self.roller_diameter_mm.get(), self.roller_spacing_mm.get());
        problems.require_positive("roller_diameter_mm", diameter);
        problems.require_positive("roller_spacing_mm", spacing);
        if diameter > 0.0 && spacing > 0.0 {
            problems.require(
                spacing >= diameter,
                "roller_spacing_mm",
                "is the distance between the rollers' axes, which cannot be less than a roller's \
                 diameter",
            );
        }
    }

    /// The gap between the two rollers: an object no wider than this falls
    /// between them.
    pub fn gap(&self) -> Mm {
        self.roller_spacing_mm - self.roller_diameter_mm
    }

    /// How high the centre of a round section of `radius` stands above the
    /// rollers' axes when it rests on both, or `None` if it falls between
    /// them.
    ///
    /// The centre is the section's radius plus a roller's radius from each
    /// roller's axis, and half the spacing to one side of it.
    pub fn centre_height(&self, radius: Mm) -> Option<Mm> {
        let reach = radius.get() + self.roller_diameter_mm.get() / 2.0;
        let half_spacing = self.roller_spacing_mm.get() / 2.0;
        let squared = reach * reach - half_spacing * half_spacing;
        (squared > 0.0 && squared.is_finite()).then(|| Mm::new(squared.sqrt()))
    }

    /// How high the top of a round section of `radius` stands above the
    /// rollers' axes, or `None` if it falls between them.
    pub fn top_height(&self, radius: Mm) -> Option<Mm> {
        self.centre_height(radius).map(|centre| centre + radius)
    }
}

/// How an object is held, as far as its tilt goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Support {
    /// The surface under the laser has been levelled: the chuck tilted, or
    /// the narrow end raised.
    Levelled,
    /// Held by the chuck with its axis level.
    AxisLevel,
    /// Lying on a flat surface: the least that rollers can tilt it.
    Flat,
    /// Lying on two rollers.
    Cradle(RollerCradle),
}

/// How far an object is tilted, as it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tilt {
    /// The tilt of the object's axis from level, in radians.
    pub axis: f64,
    /// The tilt of the surface under the laser from level, in radians: the
    /// axis's tilt plus the half-angle of the taper.
    pub surface: f64,
}

impl Tilt {
    /// No tilt: a cylinder, or an object that has been levelled.
    pub const LEVEL: Tilt = Tilt {
        axis: 0.0,
        surface: 0.0,
    };

    /// The cosine of the surface's tilt: by how much the head's travel is
    /// shorter than the surface it covers.
    pub fn along_scale(&self) -> f64 {
        libm::cos(self.surface)
    }
}

/// How far `surface` is tilted when it is held by `support`.
///
/// Returns `None` when the object does not rest on the rollers given: one
/// of its ends falls between them.
pub fn tilt(surface: &Surface, support: Support) -> Option<Tilt> {
    if !surface.is_tapered() {
        // A cylinder lies level whatever holds it, so long as it is held.
        if let Support::Cradle(cradle) = support {
            cradle.centre_height(surface.wide_radius())?;
        }
        return Some(Tilt::LEVEL);
    }
    let half_angle = surface.half_angle();
    match support {
        Support::Levelled => Some(Tilt::LEVEL),
        Support::AxisLevel => Some(Tilt {
            axis: 0.0,
            surface: half_angle,
        }),
        // Lying on one line of its side, the axis leans by the half-angle
        // and the line opposite by twice that.
        Support::Flat => Some(Tilt {
            axis: half_angle,
            surface: 2.0 * half_angle,
        }),
        Support::Cradle(cradle) => {
            let wide = cradle.centre_height(surface.wide_radius())?;
            let narrow = cradle.centre_height(surface.narrow_radius())?;
            // The two ends' centres are the height apart along the axis.
            let height = surface.side_length()?.get() * surface.cos_half_angle();
            let sine = (wide - narrow).get() / height;
            // A cradle so wide that the axis would stand past upright is
            // not one the object rests in.
            if !(sine > 0.0 && sine < 1.0) {
                return None;
            }
            let axis = libm::asin(sine);
            Some(Tilt {
                axis,
                surface: axis + half_angle,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    fn tumbler() -> Surface {
        Surface::cone(Mm::new(88.0), Mm::new(70.0), Mm::new(150.0)).unwrap()
    }

    /// Rollers 20 mm across with their axes 50 mm apart: the figures taken
    /// for the sake of the sum in worked example 4.
    fn example_cradle() -> RollerCradle {
        RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap()
    }

    #[test]
    fn a_section_rests_where_pythagoras_puts_it() {
        // Rollers 20 mm across and 48 mm apart: 24, 45, 51 and 24, 32, 40
        // are right triangles, so both heights are whole numbers.
        let cradle = RollerCradle::new(Mm::new(20.0), Mm::new(48.0)).unwrap();
        assert_eq!(cradle.centre_height(Mm::new(41.0)), Some(Mm::new(45.0)));
        assert_eq!(cradle.centre_height(Mm::new(30.0)), Some(Mm::new(32.0)));
        assert_eq!(cradle.top_height(Mm::new(41.0)), Some(Mm::new(86.0)));
        assert_eq!(cradle.gap(), Mm::new(28.0));
        // A section 28 mm across just touches both rollers with its centre
        // level with their axes: it does not rest on them.
        assert_eq!(cradle.centre_height(Mm::new(14.0)), None);
        assert_eq!(cradle.centre_height(Mm::new(10.0)), None);
        assert_eq!(cradle.top_height(Mm::new(10.0)), None);
        assert!(cradle.centre_height(Mm::new(14.01)).is_some());
        assert_eq!(cradle.centre_height(Mm::new(f64::NAN)), None);
    }

    /// The wide end stands higher in the cradle than the difference of the
    /// radii alone would put it.
    #[test]
    fn a_wider_section_stands_higher_by_more_than_its_extra_radius() {
        let cradle = example_cradle();
        let mut previous = cradle.centre_height(Mm::new(20.0)).unwrap().get();
        for tenth in 201..=600 {
            let radius = f64::from(tenth) / 10.0;
            let height = cradle.centre_height(Mm::new(radius)).unwrap().get();
            assert!(height - previous > 0.1, "{radius}");
            previous = height;
        }
    }

    #[test]
    fn rollers_that_make_no_sense_are_refused() {
        let fields = |diameter: f64, spacing: f64| -> Vec<String> {
            RollerCradle::new(Mm::new(diameter), Mm::new(spacing))
                .unwrap_err()
                .problems()
                .iter()
                .map(|problem| problem.field.clone())
                .collect()
        };
        assert_eq!(fields(0.0, 50.0), ["roller_diameter_mm"]);
        assert_eq!(
            fields(f64::NAN, -1.0),
            ["roller_diameter_mm", "roller_spacing_mm"]
        );
        // Axes closer together than a roller is wide: they would overlap.
        assert_eq!(fields(20.0, 19.0), ["roller_spacing_mm"]);
        RollerCradle::new(Mm::new(20.0), Mm::new(20.0)).unwrap();
    }

    #[test]
    fn a_cylinder_lies_level_however_it_is_held() {
        let cylinder = Surface::cylinder(Mm::new(88.0)).unwrap();
        for support in [
            Support::Levelled,
            Support::AxisLevel,
            Support::Flat,
            Support::Cradle(example_cradle()),
        ] {
            assert_eq!(tilt(&cylinder, support), Some(Tilt::LEVEL));
        }
        assert_eq!(Tilt::LEVEL.along_scale(), 1.0);
        // Unless it falls between the rollers.
        let thin = Surface::cylinder(Mm::new(25.0)).unwrap();
        assert_eq!(tilt(&thin, Support::Cradle(example_cradle())), None);
        assert_eq!(tilt(&thin, Support::Flat), Some(Tilt::LEVEL));
    }

    /// Worked example 4 of `docs/geometry.md`.
    #[test]
    fn the_tumbler_of_the_worked_example() {
        let tumbler = tumbler();
        let half_angle = 3.433_630_362_450_52_f64.to_radians();

        assert_eq!(tilt(&tumbler, Support::Levelled), Some(Tilt::LEVEL));

        let chuck = tilt(&tumbler, Support::AxisLevel).unwrap();
        assert_eq!(chuck.axis, 0.0);
        assert!(close(chuck.surface, half_angle, 1e-12));
        assert!(close(chuck.along_scale(), 0.998_204_845_465_779, 1e-12));

        let flat = tilt(&tumbler, Support::Flat).unwrap();
        assert!(close(flat.axis, half_angle, 1e-12));
        assert!(close(flat.surface.to_degrees(), 6.867_260_724_901_04, 1e-9));

        let cradle = example_cradle();
        let wide = cradle.centre_height(Mm::new(44.0)).unwrap().get();
        let narrow = cradle.centre_height(Mm::new(35.0)).unwrap().get();
        assert!(close(wide, 47.864_391_775_097_3, 1e-9));
        assert!(close(narrow, 37.416_573_867_739_4, 1e-9));
        let rollers = tilt(&tumbler, Support::Cradle(cradle)).unwrap();
        assert!(close(rollers.axis.to_degrees(), 3.994_006_357_143_11, 1e-9));
        assert!(close(
            rollers.surface.to_degrees(),
            7.427_636_719_593_63,
            1e-9
        ));
        // The top line drops by its length times the sine of its tilt.
        let side = tumbler.side_length().unwrap().get();
        assert!(close(side * libm::sin(chuck.surface), 9.0, 1e-9));
        assert!(close(
            side * libm::sin(flat.surface),
            17.967_687_218_384_0,
            1e-9
        ));
        assert!(close(
            side * libm::sin(rollers.surface),
            19.425_959_984_843_0,
            1e-9
        ));
    }

    /// The second case of worked example 4, in which every figure is exact:
    /// the sine of the axis's tilt is 13/60.
    #[test]
    fn the_cup_whose_tilt_is_exact() {
        let cup = Surface::cone(Mm::new(82.0), Mm::new(60.0), Mm::new(60.0)).unwrap();
        assert_eq!(cup.side_length(), Some(Mm::new(61.0)));
        let cradle = RollerCradle::new(Mm::new(20.0), Mm::new(48.0)).unwrap();
        let rollers = tilt(&cup, Support::Cradle(cradle)).unwrap();
        assert!(close(libm::sin(rollers.axis), 13.0 / 60.0, 1e-14));
        // sin(axis + half-angle), from the two right triangles.
        let expected =
            (13.0 / 60.0) * (60.0 / 61.0) + (1.0_f64 - 169.0 / 3600.0).sqrt() * (11.0 / 61.0);
        assert!(close(libm::sin(rollers.surface), expected, 1e-14));
    }

    /// Rollers always tilt a cone more than a table does, and rollers
    /// pushed together are a table.
    #[test]
    fn rollers_tilt_more_than_a_table_and_close_rollers_are_a_table() {
        let tumbler = tumbler();
        let flat = tilt(&tumbler, Support::Flat).unwrap();
        let mut previous = flat.surface;
        for spacing in [20.0, 30.0, 40.0, 50.0, 60.0, 70.0] {
            let cradle = RollerCradle::new(Mm::new(20.0), Mm::new(spacing)).unwrap();
            let rollers = tilt(&tumbler, Support::Cradle(cradle)).unwrap();
            assert!(rollers.surface > previous, "{spacing}");
            previous = rollers.surface;
        }
        // Thin rollers side by side: within the model's own error, which is
        // of the order of the half-angle squared, of lying on a table.
        let table = RollerCradle::new(Mm::new(0.001), Mm::new(0.001)).unwrap();
        let nearly_flat = tilt(&tumbler, Support::Cradle(table)).unwrap();
        let difference = (nearly_flat.surface - flat.surface).abs() / flat.surface;
        assert!(difference < 0.002, "{difference}");
    }

    #[test]
    fn a_flared_tumbler_tilts_as_much_as_one_that_narrows() {
        let narrows = tumbler();
        let flares = Surface::cone(Mm::new(70.0), Mm::new(88.0), Mm::new(150.0)).unwrap();
        for support in [
            Support::AxisLevel,
            Support::Flat,
            Support::Cradle(example_cradle()),
        ] {
            assert_eq!(tilt(&narrows, support), tilt(&flares, support));
        }
    }

    #[test]
    fn an_end_that_falls_between_the_rollers_is_no_resting_place() {
        // Rollers 20 mm across and 70 mm apart leave a gap of 50 mm: the
        // narrow end of a 60 to 40 mm cone drops through it.
        let cone = Surface::cone(Mm::new(60.0), Mm::new(40.0), Mm::new(100.0)).unwrap();
        let wide_apart = RollerCradle::new(Mm::new(20.0), Mm::new(70.0)).unwrap();
        assert_eq!(tilt(&cone, Support::Cradle(wide_apart)), None);
        assert!(tilt(&cone, Support::Cradle(example_cradle())).is_some());
    }

    #[test]
    fn the_cradle_reads_and_writes_as_json() {
        let cradle = example_cradle();
        let value = serde_json::to_value(cradle).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "roller_diameter_mm": 20.0, "roller_spacing_mm": 50.0 })
        );
        assert_eq!(
            serde_json::from_value::<RollerCradle>(value).unwrap(),
            cradle
        );
        assert!(
            serde_json::from_str::<RollerCradle>(
                r#"{ "roller_diameter_mm": 20.0, "roller_spacing_mm": 50.0, "level": "C" }"#
            )
            .is_err()
        );
    }
}
