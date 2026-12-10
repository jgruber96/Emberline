//! How far round the object a design reaches, and whether it keeps clear of
//! a handle.
//!
//! `docs/geometry.md`, "A cylinder: the wrap", has the derivation. On a
//! tapered tumbler the same design covers a larger share of the narrow rows
//! than of the wide ones, so both ends of the range are reported and the
//! limits are held against the narrowest row.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::units::Mm;

/// The share of the way round, in percent, past which a design draws a
/// warning unless another limit is given: brief section 4.4's figure for a
/// design meant to be seen from one side.
pub const DEFAULT_MAX_WRAP_PERCENT: f64 = 40.0;

/// How far round the object a design reaches on one row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RowWrap {
    /// The object's diameter on this row.
    pub diameter_mm: Mm,
    /// The distance round the object on this row.
    pub circumference_mm: Mm,
    /// The share of the way round that the design covers, in percent.
    pub percent: f64,
    /// The same as an angle, in degrees.
    pub degrees: f64,
}

impl RowWrap {
    /// The wrap of a design `width` wide on a row of `radius`.
    pub fn new(width: Mm, radius: Mm) -> Self {
        let circumference = 2.0 * PI * radius.get();
        let share = width.get() / circumference;
        Self {
            diameter_mm: radius * 2.0,
            circumference_mm: Mm::new(circumference),
            percent: share * 100.0,
            degrees: share * 360.0,
        }
    }
}

/// How far round the object a design reaches, over all its rows.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WrapReport {
    /// The row on which the design reaches furthest round: the narrowest
    /// under it.
    pub most: RowWrap,
    /// The row on which it reaches least far round: the widest under it.
    /// The same as `most` on a cylinder.
    pub least: RowWrap,
    /// The limit the wrap was held against, in percent of the way round.
    pub limit_percent: f64,
    /// The widest design that stays within the limit on every row.
    pub widest_within_limit_mm: Mm,
    /// Whether the design reaches further round than the limit.
    pub over_limit: bool,
    /// Whether the design goes all the way round and meets itself.
    pub meets_itself: bool,
}

impl WrapReport {
    /// The wrap of a design `width` wide whose rows run from
    /// `narrowest_radius` to `widest_radius`, held against a limit of
    /// `limit_percent` of the way round.
    pub fn new(width: Mm, narrowest_radius: Mm, widest_radius: Mm, limit_percent: f64) -> Self {
        let most = RowWrap::new(width, narrowest_radius);
        let least = RowWrap::new(width, widest_radius);
        Self {
            most,
            least,
            limit_percent,
            widest_within_limit_mm: most.circumference_mm * (limit_percent / 100.0),
            // A design at the limit to the last bit is within it.
            over_limit: most.percent - limit_percent > 1e-9,
            // A hair short of the whole way round is still a design whose
            // two edges touch.
            meets_itself: most.percent >= 100.0 - 1e-9,
        }
    }
}

/// A strip of the object's surface that the design must keep off, such as
/// the place a handle joins it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandleZone {
    /// Where the middle of the strip is: the angle round the object from
    /// the design's centre line, in degrees. 180 is a handle opposite the
    /// design; 90 is a quarter of the way round. Either way round is the
    /// same to the check, which measures the shorter way.
    pub angle_from_design_deg: f64,
    /// How wide a strip to keep clear, measured round the surface: the
    /// handle's own width and whatever room is wanted beside it.
    pub width_mm: Mm,
}

impl HandleZone {
    /// A strip `width` wide centred `angle_from_design_deg` round the
    /// object from the design's centre line.
    pub fn new(angle_from_design_deg: f64, width: Mm) -> Result<Self> {
        let zone = Self {
            angle_from_design_deg,
            width_mm: width,
        };
        let mut problems = Problems::new();
        zone.collect(&mut problems);
        problems.finish("handle zone")?;
        Ok(zone)
    }

    /// A strip `width` wide opposite the design.
    pub fn opposite(width: Mm) -> Result<Self> {
        Self::new(180.0, width)
    }

    pub(crate) fn collect(&self, problems: &mut Problems) {
        problems.require(
            self.angle_from_design_deg.is_finite(),
            "angle_from_design_deg",
            "must be a number of degrees",
        );
        problems.require_positive("width_mm", self.width_mm.get());
    }

    /// The angle between the design's centre line and the middle of the
    /// strip going the shorter way round, from 0 to 180 degrees.
    pub fn shorter_angle_deg(&self) -> f64 {
        let turned = self.angle_from_design_deg.rem_euclid(360.0);
        if turned > 180.0 {
            360.0 - turned
        } else {
            turned
        }
    }
}

/// Whether a design keeps off a [`HandleZone`], and by how much.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HandleReport {
    /// The angle from the design's centre line to the middle of the strip,
    /// going the shorter way round, in degrees.
    pub angle_from_design_deg: f64,
    /// The width of the strip.
    pub width_mm: Mm,
    /// The gap between the design's nearer edge and the strip, on the row
    /// where it is smallest. Below zero, the design reaches into the strip
    /// by that much.
    pub clearance_mm: Mm,
    /// The widest design that stays off the strip on every row.
    pub widest_design_mm: Mm,
    /// Whether the design keeps off the strip.
    pub clear: bool,
}

impl HandleReport {
    /// Checks a design `width` wide against `zone`, on an object whose
    /// narrowest row under the design has `narrowest_radius`.
    ///
    /// The gap is smallest on the narrowest row, where the same distance
    /// round the surface is the largest angle.
    pub fn new(zone: &HandleZone, width: Mm, narrowest_radius: Mm) -> Self {
        let angle = zone.shorter_angle_deg();
        let to_middle = angle.to_radians() * narrowest_radius.get();
        let reach = zone.width_mm.get() / 2.0;
        let clearance = to_middle - width.get() / 2.0 - reach;
        Self {
            angle_from_design_deg: angle,
            width_mm: zone.width_mm,
            clearance_mm: Mm::new(clearance),
            widest_design_mm: Mm::new((2.0 * (to_middle - reach)).max(0.0)),
            clear: clearance >= 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    /// Worked example 1 of `docs/geometry.md`: a cylinder 88 mm across.
    #[test]
    fn the_cylinder_of_the_worked_example() {
        let radius = Mm::new(44.0);
        let wrap = WrapReport::new(Mm::new(100.0), radius, radius, DEFAULT_MAX_WRAP_PERCENT);
        assert_eq!(wrap.most, wrap.least);
        assert_eq!(wrap.most.diameter_mm, Mm::new(88.0));
        assert!(close(
            wrap.most.circumference_mm.get(),
            276.460_153_515_902,
            1e-9
        ));
        assert!(close(wrap.most.percent, 36.171_577_975_430_8, 1e-9));
        assert!(close(wrap.most.degrees, 130.217_680_711_551, 1e-9));
        assert_eq!(wrap.limit_percent, 40.0);
        assert!(close(
            wrap.widest_within_limit_mm.get(),
            110.584_061_406_361,
            1e-9
        ));
        assert!(!wrap.over_limit && !wrap.meets_itself);

        // 120 mm is 43.41 percent: past the limit.
        let wide = WrapReport::new(Mm::new(120.0), radius, radius, 40.0);
        assert!(close(wide.most.percent, 43.405_893_570_516_9, 1e-9));
        assert!(wide.over_limit && !wide.meets_itself);
        // The widest design within the limit is exactly at it, not over.
        let at_limit = WrapReport::new(wrap.widest_within_limit_mm, radius, radius, 40.0);
        assert!(close(at_limit.most.percent, 40.0, 1e-12));
        // All the way round, and further.
        let whole = WrapReport::new(wrap.most.circumference_mm, radius, radius, 40.0);
        assert!(whole.meets_itself);
        assert!(WrapReport::new(Mm::new(300.0), radius, radius, 40.0).meets_itself);
        assert!(!WrapReport::new(Mm::new(276.0), radius, radius, 100.0).meets_itself);
    }

    /// On the tumbler of worked example 2 a design 80 mm wide covers more
    /// of the narrow bottom row than of the wide top row.
    #[test]
    fn a_taper_wraps_most_on_its_narrowest_row() {
        let wrap = WrapReport::new(
            Mm::new(80.0),
            Mm::new(36.513_463_659_006_7),
            Mm::new(42.502_692_731_801_3),
            40.0,
        );
        assert!(close(wrap.most.percent, 34.870_412_640_820_4, 1e-9));
        assert!(close(wrap.most.degrees, 125.533_485_506_953, 1e-9));
        assert!(close(wrap.least.percent, 29.956_679_516_036_9, 1e-9));
        assert!(close(wrap.least.degrees, 107.844_046_257_733, 1e-9));
        assert!(wrap.most.percent > wrap.least.percent);
        // The limit is held on the narrowest row.
        assert!(close(
            wrap.widest_within_limit_mm.get(),
            0.4 * 229.420_858_376_506,
            1e-9
        ));
        assert!(!wrap.over_limit);
        assert!(WrapReport::new(Mm::new(80.0), Mm::new(36.5), Mm::new(42.5), 33.0).over_limit);
    }

    /// Worked example 1: a handle opposite a design 100 mm wide, with a
    /// strip of 40 mm to keep clear.
    #[test]
    fn the_handle_of_the_worked_example() {
        let zone = HandleZone::opposite(Mm::new(40.0)).unwrap();
        let report = HandleReport::new(&zone, Mm::new(100.0), Mm::new(44.0));
        assert_eq!(report.angle_from_design_deg, 180.0);
        assert_eq!(report.width_mm, Mm::new(40.0));
        assert!(close(report.clearance_mm.get(), 68.230_076_757_950_9, 1e-9));
        assert!(close(
            report.widest_design_mm.get(),
            236.460_153_515_902,
            1e-9
        ));
        assert!(report.clear);

        // The widest design that stays off it has no room to spare, and one
        // a little wider reaches the strip.
        let widest = HandleReport::new(&zone, report.widest_design_mm, Mm::new(44.0));
        assert!(close(widest.clearance_mm.get(), 0.0, 1e-9));
        let too_wide = HandleReport::new(&zone, Mm::new(240.0), Mm::new(44.0));
        assert!(!too_wide.clear);
        assert!(close(
            too_wide.clearance_mm.get(),
            -(240.0 - 236.460_153_515_902) / 2.0,
            1e-9
        ));
    }

    #[test]
    fn a_handle_to_one_side_is_measured_the_shorter_way_round() {
        let radius = Mm::new(44.0);
        let quarter = 276.460_153_515_902 / 4.0;
        for angle in [90.0, -90.0, 270.0, 450.0, -270.0] {
            let zone = HandleZone::new(angle, Mm::new(30.0)).unwrap();
            assert!(close(zone.shorter_angle_deg(), 90.0, 1e-12), "{angle}");
            let report = HandleReport::new(&zone, Mm::new(60.0), radius);
            assert!(
                close(report.clearance_mm.get(), quarter - 30.0 - 15.0, 1e-9),
                "{angle}"
            );
        }
        assert_eq!(
            HandleZone::new(180.0, Mm::new(30.0))
                .unwrap()
                .shorter_angle_deg(),
            180.0
        );
        assert_eq!(
            HandleZone::new(0.0, Mm::new(30.0))
                .unwrap()
                .shorter_angle_deg(),
            0.0
        );
        // A handle behind the design itself leaves no width at all.
        let behind = HandleZone::new(0.0, Mm::new(30.0)).unwrap();
        let report = HandleReport::new(&behind, Mm::new(60.0), radius);
        assert!(!report.clear);
        assert_eq!(report.widest_design_mm, Mm::ZERO);
    }

    /// The same design and handle on a narrower row have less room: the
    /// check is made where the object is narrowest.
    #[test]
    fn the_gap_to_a_handle_is_smallest_on_the_narrowest_row() {
        let zone = HandleZone::opposite(Mm::new(40.0)).unwrap();
        let wide = HandleReport::new(&zone, Mm::new(80.0), Mm::new(42.5));
        let narrow = HandleReport::new(&zone, Mm::new(80.0), Mm::new(36.5));
        assert!(narrow.clearance_mm < wide.clearance_mm);
        assert!(close(
            narrow.clearance_mm.get(),
            PI * 36.5 - 40.0 - 20.0,
            1e-9
        ));
    }

    #[test]
    fn a_handle_zone_that_makes_no_sense_is_refused() {
        let fields = |angle: f64, width: f64| -> Vec<String> {
            HandleZone::new(angle, Mm::new(width))
                .unwrap_err()
                .problems()
                .iter()
                .map(|problem| problem.field.clone())
                .collect()
        };
        assert_eq!(fields(f64::NAN, 30.0), ["angle_from_design_deg"]);
        assert_eq!(fields(180.0, 0.0), ["width_mm"]);
        assert_eq!(
            fields(f64::INFINITY, -4.0),
            ["angle_from_design_deg", "width_mm"]
        );
    }

    #[test]
    fn the_handle_zone_reads_and_writes_as_json() {
        let zone = HandleZone::opposite(Mm::new(40.0)).unwrap();
        let value = serde_json::to_value(zone).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "angle_from_design_deg": 180.0, "width_mm": 40.0 })
        );
        assert_eq!(serde_json::from_value::<HandleZone>(value).unwrap(), zone);
        assert!(
            serde_json::from_str::<HandleZone>(r#"{ "angle_deg": 180.0, "width_mm": 40.0 }"#)
                .is_err()
        );
    }
}
