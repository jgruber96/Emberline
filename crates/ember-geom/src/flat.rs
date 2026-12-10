//! A flat piece on the bed: where the design goes, and whether it clears
//! the edges of the working area (brief section 4.4).
//!
//! `docs/geometry.md`, "A flat piece on the bed", has the sums. A flat job
//! needs no correction: its warp is [`ember_core::warp::Identity`].

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::machine::MachineProfile;
use ember_core::units::Mm;
use ember_core::warp::Identity;

use crate::notice::{self, Notice};
use crate::text::mm;

/// Where a design is put on the bed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FlatPosition {
    /// In the middle of the working area.
    Centred,
    /// With its top-left corner at this point of the working area, measured
    /// from the area's top-left corner.
    At {
        /// Distance from the left edge.
        x_mm: Mm,
        /// Distance from the top edge.
        y_mm: Mm,
    },
}

/// A design on the bed, to be checked.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlatSetup {
    /// The size of the design.
    pub design_size_mm: Size,
    /// Where it is put.
    pub position: FlatPosition,
    /// How far from every edge of the working area it must stay. Zero asks
    /// only that it be on the bed.
    #[serde(default)]
    pub margin_mm: Mm,
}

/// The room between a design and the four edges of the working area. A
/// figure below zero is how far the design hangs over that edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Margins {
    /// Room to the left of the design.
    pub left: Mm,
    /// Room above it.
    pub top: Mm,
    /// Room to its right.
    pub right: Mm,
    /// Room below it.
    pub bottom: Mm,
}

impl Margins {
    /// The smallest of the four.
    pub fn least(&self) -> Mm {
        self.left.min(self.top).min(self.right).min(self.bottom)
    }
}

/// A point of the working area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BedPoint {
    /// Distance from the left edge.
    pub x: Mm,
    /// Distance from the top edge.
    pub y: Mm,
}

/// What a flat placement comes to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatReport {
    /// The working area the design was held against.
    pub working_area_mm: Size,
    /// Whether that figure has been confirmed on the machine.
    pub working_area_confirmed: bool,
    /// Where the design's top-left corner is.
    pub position_mm: BedPoint,
    /// The room on each side.
    pub margins_mm: Margins,
    /// The margin asked for.
    pub margin_mm: Mm,
    /// Whether the design is on the bed and keeps the margin asked for.
    pub fits: bool,
    /// The largest design of the same proportions that fits with the
    /// margin asked for; absent if the margin leaves no room at all.
    pub largest_size_mm: Option<Size>,
    /// What the check found, in words.
    pub notices: Vec<Notice>,
}

impl FlatReport {
    /// `Ok` if the design fits, otherwise an error that lists what stops
    /// it.
    pub fn require_ok(&self) -> Result<()> {
        notice::refuse_problems("flat placement", &self.notices)
    }
}

impl FlatSetup {
    /// A design of `design_size` in the middle of the bed, with no margin
    /// asked for.
    pub fn centred(design_size: Size) -> Self {
        Self {
            design_size_mm: design_size,
            position: FlatPosition::Centred,
            margin_mm: Mm::ZERO,
        }
    }

    /// The warp of a flat job: none.
    pub fn warp(&self) -> Identity {
        Identity::new(self.design_size_mm)
    }

    /// Checks that the setup makes sense in itself.
    pub fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.scope("design_size_mm", |p| {
            p.require_positive("width", self.design_size_mm.width.get());
            p.require_positive("height", self.design_size_mm.height.get());
        });
        if let FlatPosition::At { x_mm, y_mm } = self.position {
            problems.scope("position", |p| {
                p.require(x_mm.is_finite(), "x_mm", "must be a number of millimetres");
                p.require(y_mm.is_finite(), "y_mm", "must be a number of millimetres");
            });
        }
        problems.require_non_negative("margin_mm", self.margin_mm.get());
        problems.finish("flat placement")
    }

    /// Holds the design against the working area of `profile`.
    pub fn check(&self, profile: &MachineProfile) -> Result<FlatReport> {
        self.validate()?;
        let bed = profile.working_area_mm;
        let (width, height) = (self.design_size_mm.width, self.design_size_mm.height);
        let (x, y) = match self.position {
            FlatPosition::Centred => ((bed.width - width) / 2.0, (bed.height - height) / 2.0),
            FlatPosition::At { x_mm, y_mm } => (x_mm, y_mm),
        };
        let margins = Margins {
            left: x,
            top: y,
            right: bed.width - (x + width),
            bottom: bed.height - (y + height),
        };
        let margin = self.margin_mm;
        // The design scaled by whichever side has less room to spare.
        let (room_across, room_down) = (bed.width - margin * 2.0, bed.height - margin * 2.0);
        let largest_size_mm = (room_across.get() > 0.0 && room_down.get() > 0.0).then(|| {
            let scale = (room_across / width).min(room_down / height);
            Size {
                width: width * scale,
                height: height * scale,
            }
        });

        let mut notices = Vec::new();
        let sides = [
            ("left", margins.left),
            ("top", margins.top),
            ("right", margins.right),
            ("bottom", margins.bottom),
        ];
        // A hair of rounding is not hanging over.
        let over: Vec<String> = sides
            .iter()
            .filter(|(_, room)| room.get() < -1e-9)
            .map(|(side, room)| format!("{} past the {side} edge", mm(-room.get())))
            .collect();
        let tight: Vec<String> = sides
            .iter()
            .filter(|(_, room)| room.get() >= -1e-9 && room.get() < margin.get() - 1e-9)
            .map(|(side, room)| format!("{} from the {side} edge", mm(room.get())))
            .collect();
        if !over.is_empty() {
            notices.push(Notice::problem(
                "off_the_bed",
                format!(
                    "The design reaches {}. The working area is {bed}.",
                    over.join(" and ")
                ),
            ));
        }
        if !tight.is_empty() {
            notices.push(Notice::problem(
                "inside_the_margin",
                format!(
                    "The design is {}, closer than the {} asked for.",
                    tight.join(" and "),
                    mm(margin.get())
                ),
            ));
        }
        let fits = notices.is_empty();
        if !profile.working_area_confirmed {
            notices.push(Notice::note(
                "working_area_unconfirmed",
                format!(
                    "The working area of {bed} is a published figure, not yet checked against \
                     the bed size the control software shows."
                ),
            ));
        }
        Ok(FlatReport {
            working_area_mm: bed,
            working_area_confirmed: profile.working_area_confirmed,
            position_mm: BedPoint { x, y },
            margins_mm: margins,
            margin_mm: margin,
            fits,
            largest_size_mm,
            notices,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::vector::Point;
    use ember_core::warp::Warp;

    fn at(width: f64, height: f64, x: f64, y: f64, margin: f64) -> FlatSetup {
        FlatSetup {
            design_size_mm: Size::new(width, height),
            position: FlatPosition::At {
                x_mm: Mm::new(x),
                y_mm: Mm::new(y),
            },
            margin_mm: Mm::new(margin),
        }
    }

    fn codes(report: &FlatReport) -> Vec<&'static str> {
        report.notices.iter().map(|notice| notice.code).collect()
    }

    /// The worked example of `docs/geometry.md`, section 12: a design
    /// 200 by 100 mm on the default bed of 498 by 319 mm.
    #[test]
    fn the_worked_example() {
        let profile = MachineProfile::default();
        let report = at(200.0, 100.0, 20.0, 30.0, 5.0).check(&profile).unwrap();
        assert_eq!(report.working_area_mm, Size::new(498.0, 319.0));
        assert_eq!(
            report.margins_mm,
            Margins {
                left: Mm::new(20.0),
                top: Mm::new(30.0),
                right: Mm::new(278.0),
                bottom: Mm::new(189.0),
            }
        );
        assert_eq!(report.margins_mm.least(), Mm::new(20.0));
        assert!(report.fits);
        report.require_ok().unwrap();
        // The largest design of that shape with a 5 mm margin: the width
        // decides.
        assert_eq!(report.largest_size_mm, Some(Size::new(488.0, 244.0)));
        // The bed's size is still a published figure, and the report says
        // so.
        assert_eq!(codes(&report), ["working_area_unconfirmed"]);
        assert!(!report.working_area_confirmed);

        // Centred, it sits at (149, 109.5).
        let mut centred = FlatSetup::centred(Size::new(200.0, 100.0));
        centred.margin_mm = Mm::new(5.0);
        let report = centred.check(&profile).unwrap();
        assert_eq!(
            report.position_mm,
            BedPoint {
                x: Mm::new(149.0),
                y: Mm::new(109.5)
            }
        );
        assert_eq!(report.margins_mm.left, report.margins_mm.right);
        assert_eq!(report.margins_mm.top, report.margins_mm.bottom);
        assert!(report.fits);
    }

    #[test]
    fn a_design_off_the_bed_or_inside_the_margin_does_not_fit() {
        let profile = MachineProfile {
            working_area_confirmed: true,
            ..MachineProfile::default()
        };

        // 20 mm past the right edge and 11 mm past the bottom one.
        let report = at(200.0, 100.0, 318.0, 230.0, 0.0).check(&profile).unwrap();
        assert!(!report.fits);
        assert_eq!(report.margins_mm.right, Mm::new(-20.0));
        assert_eq!(report.margins_mm.bottom, Mm::new(-11.0));
        assert_eq!(codes(&report), ["off_the_bed"]);
        assert_eq!(
            report.notices[0].message,
            "The design reaches 20 mm past the right edge and 11 mm past the bottom edge. The \
             working area is 498 x 319 mm."
        );
        let error = report.require_ok().unwrap_err();
        assert_eq!(error.problems()[0].field, "off_the_bed");

        // On the bed, but 3 mm from the left edge where 5 were asked for.
        let report = at(200.0, 100.0, 3.0, 30.0, 5.0).check(&profile).unwrap();
        assert!(!report.fits);
        assert_eq!(codes(&report), ["inside_the_margin"]);
        assert_eq!(
            report.notices[0].message,
            "The design is 3 mm from the left edge, closer than the 5 mm asked for."
        );
        // With no margin asked for, the same place is fine, and so is a
        // design that fills the bed to its edges.
        assert!(
            at(200.0, 100.0, 3.0, 30.0, 0.0)
                .check(&profile)
                .unwrap()
                .fits
        );
        let full = at(498.0, 319.0, 0.0, 0.0, 0.0).check(&profile).unwrap();
        assert!(full.fits);
        assert!(full.notices.is_empty());

        // Too large for the bed even centred: over on both sides.
        let report = FlatSetup::centred(Size::new(600.0, 100.0))
            .check(&profile)
            .unwrap();
        assert!(!report.fits);
        assert_eq!(report.margins_mm.left, Mm::new(-51.0));
        assert_eq!(report.largest_size_mm, Some(Size::new(498.0, 83.0)));
        // A margin that leaves no bed at all.
        let report = at(10.0, 10.0, 200.0, 150.0, 160.0).check(&profile).unwrap();
        assert_eq!(report.largest_size_mm, None);
        assert!(!report.fits);
    }

    #[test]
    fn a_setup_that_makes_no_sense_is_refused() {
        let fields = |setup: FlatSetup| -> Vec<String> {
            setup
                .check(&MachineProfile::default())
                .unwrap_err()
                .problems()
                .iter()
                .map(|problem| problem.field.clone())
                .collect()
        };
        assert_eq!(
            fields(at(0.0, f64::NAN, f64::INFINITY, 0.0, -1.0)),
            [
                "design_size_mm.width",
                "design_size_mm.height",
                "position.x_mm",
                "margin_mm"
            ]
        );
    }

    #[test]
    fn a_flat_job_has_the_identity_for_its_warp() {
        let setup = FlatSetup::centred(Size::new(90.0, 90.0));
        let warp = setup.warp();
        assert!(warp.is_identity());
        assert_eq!(warp.output_size(), Size::new(90.0, 90.0));
        assert_eq!(
            warp.design_point(Point::new(12.5, 40.0)),
            Point::new(12.5, 40.0)
        );
    }

    #[test]
    fn the_setup_and_the_report_have_stable_json() {
        let setup = at(200.0, 100.0, 20.0, 30.0, 5.0);
        let value = serde_json::to_value(setup).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "design_size_mm": { "width": 200.0, "height": 100.0 },
                "position": { "kind": "at", "x_mm": 20.0, "y_mm": 30.0 },
                "margin_mm": 5.0
            })
        );
        assert_eq!(serde_json::from_value::<FlatSetup>(value).unwrap(), setup);
        let centred: FlatSetup = serde_json::from_value(serde_json::json!({
            "design_size_mm": { "width": 90.0, "height": 90.0 },
            "position": { "kind": "centred" }
        }))
        .unwrap();
        assert_eq!(centred, FlatSetup::centred(Size::new(90.0, 90.0)));

        let report = setup.check(&MachineProfile::default()).unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(
            value["position_mm"],
            serde_json::json!({ "x": 20.0, "y": 30.0 })
        );
        assert_eq!(
            value["margins_mm"],
            serde_json::json!({ "left": 20.0, "top": 30.0, "right": 278.0, "bottom": 189.0 })
        );
        assert_eq!(value["fits"], true);
        assert_eq!(
            value["largest_size_mm"],
            serde_json::json!({ "width": 488.0, "height": 244.0 })
        );
        assert_eq!(value["notices"][0]["code"], "working_area_unconfirmed");
    }
}
