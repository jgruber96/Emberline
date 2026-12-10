//! A job on the rotary: how the object is set up, and what follows from it.
//!
//! A [`RotarySetup`] says what `ember_core::job::Job` leaves to this crate:
//! where the design sits on the object, which way the object lies on the
//! rotary, and how it is held. [`RotarySetup::plan`] works out everything
//! brief section 4.4 asks for a cylinder or a tapered tumbler:
//!
//! - the wrap, as a share of the way round and as an angle, against a limit;
//! - whether the design keeps off a handle;
//! - the compensation for a taper, for the chuck and for the rollers, as a
//!   [`RotaryWarp`] that `ember-photo` applies to a photo and this crate to
//!   vector artwork;
//! - how far the object is tilted, and how to level it;
//! - how far the focus drifts over the design, against the laser's depth of
//!   focus.
//!
//! `docs/geometry.md` derives each of them, and its worked examples are this
//! module's tests.
//!
//! ```
//! use ember_core::geometry::Size;
//! use ember_core::machine::{LaserKind, MachineProfile, RotaryMode};
//! use ember_core::object::ObjectShape;
//! use ember_core::units::Mm;
//! use ember_core::warp::Warp;
//! use ember_geom::rotary::RotarySetup;
//! use ember_geom::turn::{Side, Turn};
//!
//! // A tumbler in the chuck, its top at the right-hand end of the rotary.
//! let tumbler = ObjectShape::Tapered {
//!     top_diameter_mm: Mm::new(88.0),
//!     bottom_diameter_mm: Mm::new(70.0),
//!     height_mm: Mm::new(150.0),
//! };
//! let mut setup = RotarySetup::new(
//!     tumbler,
//!     RotaryMode::Chuck,
//!     Size::new(80.0, 100.0),
//!     Turn::for_top_toward(Side::Right),
//! );
//! setup.offset_from_top_mm = Some(Mm::new(25.0));
//!
//! let plan = setup.plan(&MachineProfile::default(), LaserKind::BlueDiode)?;
//! // The diameter to type into the control software: under the middle of
//! // the design.
//! assert!((plan.report().reference.diameter_mm.get() - 79.016).abs() < 0.001);
//! // The file is the design turned on its side, a little wider at the end
//! // where the tumbler is narrow.
//! let output = plan.warp().output_size();
//! assert!((output.width.get() - 99.82).abs() < 0.01);
//! assert!((output.height.get() - 86.56).abs() < 0.01);
//! # Ok::<(), ember_core::Error>(())
//! ```

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Job;
use ember_core::json::Document;
use ember_core::machine::{LaserKind, MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;

use crate::notice::{self, Notice};
use crate::support::{self, RollerCradle, Support, Tilt};
use crate::surface::Surface;
use crate::text::{degrees, mm, number, percent};
use crate::turn::{Heading, Turn};
use crate::warp::{RotaryWarp, WarpParts};
use crate::wrap::{DEFAULT_MAX_WRAP_PERCENT, HandleReport, HandleZone, WrapReport};

/// Whether an engraving has confirmed which way the canvas of the control
/// software lies on the rotary.
///
/// xTool's documents put the object's axis along the canvas's X and its
/// turning along the canvas's Y, unmirrored (`docs/xtool-facts.md`, "The
/// rotary on the S1"; `docs/geometry.md`, section 2). That is drawn from
/// four statements and a figure of xTool's, not from a sentence that says
/// it, so until the owner has engraved the test of `docs/geometry.md`,
/// section 15, every plan carries a note saying so. Set this to `true` when
/// the test has been made, and record it in `docs/xtool-facts.md`.
pub const AXIS_CONFIRMED: bool = false;

/// A depth of focus, and where the figure comes from.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DepthOfFocus {
    /// The range of heights over which the laser still marks.
    pub depth_mm: Mm,
    /// Where the figure was published.
    pub source: &'static str,
}

/// xTool's published depth of focus for a kind of laser: the range of
/// heights over which a material "can be processed".
///
/// Where xTool gives a range or two figures, this is the smaller, because a
/// warning too many costs less than a blurred engraving.
/// `docs/xtool-facts.md`, "Depth of focus", has the pages and what each
/// says.
pub const fn published_depth_of_focus(kind: LaserKind) -> DepthOfFocus {
    match kind {
        LaserKind::BlueDiode => DepthOfFocus {
            depth_mm: Mm::new(4.0),
            source: "xTool gives about 4 mm to 6 mm for its 455 nm modules \
                     (support.xtool.com/article/270); the smaller figure is used",
        },
        LaserKind::Infrared => DepthOfFocus {
            depth_mm: Mm::new(1.0),
            source: "xTool gives 1 mm for its 1064 nm module (support.xtool.com/article/270) and \
                     3.6 mm for the S1's (support.xtool.com/article/1032); the smaller figure is \
                     used",
        },
    }
}

fn default_max_wrap_percent() -> f64 {
    DEFAULT_MAX_WRAP_PERCENT
}

/// How a round object is set up on the rotary and where the design goes on
/// it: everything the warp and the checks need.
///
/// It is stored as a JSON document (`emberline.rotary-setup`), so that one
/// subcommand can make it and another use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotarySetup {
    /// The object: a cylinder or a tapered tumbler.
    pub object: ObjectShape,
    /// How it is held: on the rollers or in the chuck.
    pub mode: RotaryMode,
    /// The size of the design on the object's surface: its width runs round
    /// the object and its height down the object's side.
    pub design_size_mm: Size,
    /// How far the top edge of the design is below the top edge of a
    /// tapered tumbler (where its top diameter is measured), along its
    /// side. Required for a tapered tumbler. Absent for a cylinder, which
    /// is the same all the way down.
    pub offset_from_top_mm: Option<Mm>,
    /// How the output is turned to lie along the rotary on the canvas.
    /// [`Turn::for_top_toward`] gives it from the end of the rotary the
    /// object's top is at.
    pub turn: Turn,
    /// Whether the surface under the laser has been levelled: the chuck
    /// tilted with the L-shaped module, or the narrow end raised on the
    /// support module. Makes no difference to a cylinder.
    #[serde(default)]
    pub levelled: bool,
    /// The diameter at which a distance on the canvas is the same distance
    /// on the object: the one typed into the control software for the
    /// chuck, or the one the rollers drive. Absent to let Emberline choose
    /// (see [`ReferenceBasis`]).
    pub reference_diameter_mm: Option<Mm>,
    /// The rollers, if they have been measured, for the tilt of a tapered
    /// tumbler that lies on them. Roller mode only.
    pub roller_cradle: Option<RollerCradle>,
    /// A strip of the surface the design must keep off, if there is one.
    pub handle: Option<HandleZone>,
    /// The share of the way round, in percent, past which the design draws
    /// a warning. 40 unless given.
    #[serde(default = "default_max_wrap_percent")]
    pub max_wrap_percent: f64,
    /// The laser's depth of focus, to hold the drift of the focus against.
    /// Absent to use xTool's published figure for the laser in use
    /// ([`published_depth_of_focus`]).
    pub depth_of_focus_mm: Option<Mm>,
}

impl Document for RotarySetup {
    const FORMAT: &'static str = "emberline.rotary-setup";
    const VERSION: u32 = 1;
}

impl RotarySetup {
    /// A setup with nothing given beyond what every setup needs: not
    /// levelled, the reference left to Emberline, no measured rollers, no
    /// handle, the default wrap limit and the published depth of focus.
    ///
    /// For a tapered tumbler, set `offset_from_top_mm` as well.
    pub fn new(object: ObjectShape, mode: RotaryMode, design_size: Size, turn: Turn) -> Self {
        Self {
            object,
            mode,
            design_size_mm: design_size,
            offset_from_top_mm: None,
            turn,
            levelled: false,
            reference_diameter_mm: None,
            roller_cradle: None,
            handle: None,
            max_wrap_percent: DEFAULT_MAX_WRAP_PERCENT,
            depth_of_focus_mm: None,
        }
    }

    /// The setup for `job`, taking its object, its rotary mode and its
    /// design size, with the output turned by `turn`. Fails for a job on a
    /// flat object, which has no rotary setup.
    ///
    /// For a tapered tumbler, set `offset_from_top_mm` as well.
    pub fn for_job(job: &Job, turn: Turn) -> Result<Self> {
        let mode = job.rotary_mode.ok_or_else(|| {
            Error::invalid(
                "rotary setup",
                "rotary_mode",
                "the job has no rotary mode: it is for a flat object",
            )
        })?;
        Ok(Self::new(job.object, mode, job.design_size_mm, turn))
    }

    /// Checks that the setup makes sense in itself, listing every problem
    /// found. A mode for which no geometry is built (sphere or ring, in
    /// version 1) is reported as unsupported.
    pub fn validate(&self) -> Result<()> {
        if !matches!(self.mode, RotaryMode::Roller | RotaryMode::Chuck) {
            return Err(Error::unsupported(format!(
                "geometry for the {} mode: version 1 builds none (cylinders and tapered tumblers \
                 on the rollers or in the chuck only)",
                self.mode
            )));
        }
        let mut problems = Problems::new();

        if let Err(error) = self.object.validate() {
            for problem in error.problems() {
                problems.add(
                    &format!("object.{}", problem.field),
                    problem.message.clone(),
                );
            }
        }
        let size = self.design_size_mm;
        problems.scope("design_size_mm", |p| {
            p.require_positive("width", size.width.get());
            p.require_positive("height", size.height.get());
        });

        match (self.object, self.offset_from_top_mm) {
            (ObjectShape::Flat, _) => {
                problems.add("object.shape", "a flat object is not turned on the rotary");
            }
            (ObjectShape::Cylinder { .. }, Some(_)) => problems.add(
                "offset_from_top_mm",
                "must be absent for a cylinder, which is the same all the way down",
            ),
            (ObjectShape::Cylinder { .. }, None) => {}
            (ObjectShape::Tapered { .. }, None) => problems.add(
                "offset_from_top_mm",
                "is required for a tapered tumbler: how far the top of the design is below the \
                 tumbler's top edge, along its side",
            ),
            (ObjectShape::Tapered { .. }, Some(offset)) => {
                problems.require(
                    offset.is_finite(),
                    "offset_from_top_mm",
                    "must be a number of millimetres",
                );
            }
        }

        // Only once the pieces are sound can the two be held together: the
        // object must have a surface under every row of the design.
        if problems.is_empty()
            && let Ok(surface) = Surface::of(&self.object)
        {
            let top = self.offset_from_top_mm.unwrap_or(Mm::ZERO);
            problems.require(
                surface.has_surface(top, top + size.height),
                "design_size_mm.height",
                "reaches past the point where the taper would close; the object has no surface \
                 there",
            );
        }

        if let Some(diameter) = self.reference_diameter_mm {
            problems.require_positive("reference_diameter_mm", diameter.get());
        }
        if let Some(cradle) = &self.roller_cradle {
            problems.scope("roller_cradle", |p| {
                p.require(
                    self.mode == RotaryMode::Roller,
                    "",
                    "applies to roller mode only",
                );
                cradle.collect(p);
            });
        }
        if let Some(handle) = &self.handle {
            problems.scope("handle", |p| handle.collect(p));
        }
        problems.require(
            self.max_wrap_percent > 0.0 && self.max_wrap_percent <= 100.0,
            "max_wrap_percent",
            "must be greater than zero and no more than 100",
        );
        if let Some(depth) = self.depth_of_focus_mm {
            problems.require_positive("depth_of_focus_mm", depth.get());
        }
        problems.finish("rotary setup")
    }

    /// Works out the warp and the report for this setup on the machine of
    /// `profile`, with a laser of kind `laser`.
    ///
    /// Fails only for a setup that makes no sense in itself
    /// ([`RotarySetup::validate`]). A job that cannot be engraved as it
    /// stands (a design that meets itself, a diameter the mode does not
    /// take) still has a plan, whose report says so:
    /// [`RotaryReport::is_ok`].
    pub fn plan(&self, profile: &MachineProfile, laser: LaserKind) -> Result<RotaryPlan> {
        self.validate()?;
        let surface = Surface::of(&self.object)?;
        let size = self.design_size_mm;
        let (width, height) = (size.width, size.height);
        let mut notices = Vec::new();

        // The rows of the design, as distances down the object's side.
        let offset = self.offset_from_top_mm.unwrap_or(Mm::ZERO);
        let radius_at = |down: Mm| surface.radius_at(offset + down);
        let (top_radius, middle_radius, bottom_radius) = (
            radius_at(Mm::ZERO),
            radius_at(height / 2.0),
            radius_at(height),
        );
        let narrowest = top_radius.min(bottom_radius);
        let widest = top_radius.max(bottom_radius);

        // The reference: the radius at which the canvas is true.
        let (reference_radius, basis) = self.reference(&surface, middle_radius);

        // How the object is held, and so how far it is tilted.
        let (tilt, tilt_basis) = self.tilt(&surface, &mut notices);
        let along_scale = tilt.along_scale();
        if along_scale.is_nan() || along_scale <= 0.05 {
            return Err(Error::invalid(
                "rotary setup",
                "object",
                format!(
                    "held this way its surface would stand {} from level, too steep to engrave; \
                     level it first",
                    degrees(tilt.surface.to_degrees())
                ),
            ));
        }

        let warp = RotaryWarp::new(WarpParts {
            design: size,
            top_radius,
            bottom_radius,
            reference_radius,
            along_scale,
            turn: self.turn,
        })?;

        // The machine: is there a rotary, does it have the mode, and does
        // the mode take the object?
        self.check_machine(profile, &surface, &mut notices);

        let row = |down: Mm, radius: Mm| Row {
            distance_from_top_mm: self.offset_from_top_mm.map(|offset| offset + down),
            diameter_mm: radius * 2.0,
            scale: reference_radius / radius,
            drawn_width_mm: width * (reference_radius / radius),
            line_spacing: radius / reference_radius,
        };
        let rows = Rows {
            top: row(Mm::ZERO, top_radius),
            middle: row(height / 2.0, middle_radius),
            bottom: row(height, bottom_radius),
        };

        // Wrap and handle.
        let wrap = WrapReport::new(width, narrowest, widest, self.max_wrap_percent);
        if wrap.meets_itself {
            notices.push(Notice::problem(
                "wraps_onto_itself",
                format!(
                    "The design is {} wide and the object is {} round where it is narrowest \
                     under it: the design would go all the way round and meet itself.",
                    mm(width.get()),
                    mm(wrap.most.circumference_mm.get())
                ),
            ));
        } else if wrap.over_limit {
            notices.push(Notice::warning(
                "wrap_over_limit",
                format!(
                    "The design covers {} of the way round ({}), more than the {} set as the \
                     limit; seen from one side, its edges will be out of sight. The widest \
                     design within the limit is {}.",
                    percent(wrap.most.percent),
                    degrees(wrap.most.degrees),
                    percent(wrap.limit_percent),
                    mm(wrap.widest_within_limit_mm.get())
                ),
            ));
        }
        let handle = self
            .handle
            .as_ref()
            .map(|zone| HandleReport::new(zone, width, narrowest));
        if let Some(report) = &handle
            && !report.clear
        {
            notices.push(Notice::problem(
                "handle_overlap",
                format!(
                    "The design reaches {} into the strip to be kept clear for the handle. The \
                     widest design that stays off it is {}.",
                    mm(-report.clearance_mm.get()),
                    mm(report.widest_design_mm.get())
                ),
            ));
        }

        // A design that hangs over the end of the tapered section.
        if let Some(side) = surface.side_length() {
            let over_top = -offset.get();
            let over_bottom = (offset + height - side).get();
            if over_top > 1e-9 || over_bottom > 1e-9 {
                let mut places = Vec::new();
                if over_top > 1e-9 {
                    places.push(format!("{} above its top edge", mm(over_top)));
                }
                if over_bottom > 1e-9 {
                    places.push(format!("{} below its bottom edge", mm(over_bottom)));
                }
                notices.push(Notice::warning(
                    "off_the_taper",
                    format!(
                        "The design reaches {}. The tapered section is {} long down its side; \
                         beyond it the object's shape is not known, and the taper is taken to \
                         carry on.",
                        places.join(" and "),
                        mm(side.get())
                    ),
                ));
            }
        }

        // The reference, and what has to be done with it.
        let reference = ReferenceReport {
            diameter_mm: reference_radius * 2.0,
            circumference_mm: reference_radius * (2.0 * PI),
            basis,
            enter_in_software: self.mode == RotaryMode::Chuck,
        };
        self.note_reference(&reference, &surface, &mut notices);

        // Tilt and focus.
        let side = surface.side_length().map_or(0.0, Mm::get);
        let tilt_report = TiltReport {
            basis: tilt_basis,
            level: tilt.surface == 0.0,
            axis_tilt_deg: tilt.axis.to_degrees(),
            surface_tilt_deg: tilt.surface.to_degrees(),
            drop_mm: Mm::new(side * libm::sin(tilt.surface)),
            level_underside_rise_mm: Mm::new(side * libm::sin(2.0 * surface.half_angle())),
            along_scale,
        };
        let depth = match self.depth_of_focus_mm {
            Some(depth_mm) => (depth_mm, "given with the setup".to_owned()),
            None => {
                let published = published_depth_of_focus(laser);
                (published.depth_mm, published.source.to_owned())
            }
        };
        let span = height.get() * libm::sin(tilt.surface);
        let focus = FocusReport {
            span_mm: Mm::new(span),
            error_mm: Mm::new(span / 2.0),
            depth_of_focus_mm: depth.0,
            depth_of_focus_source: depth.1,
            exceeds: span > depth.0.get(),
        };
        self.note_tilt(&tilt_report, &focus, &surface, &mut notices);

        if surface.is_tapered() {
            let (closest, furthest) = (
                rows.top.line_spacing.min(rows.bottom.line_spacing),
                rows.top.line_spacing.max(rows.bottom.line_spacing),
            );
            notices.push(Notice::note(
                "line_spacing_varies",
                format!(
                    "The rotary steps by an angle, so on the surface the laser's lines are from \
                     {} to {} times the line interval apart: closer where the object is narrow, \
                     which will come out stronger there.",
                    number(closest, 3),
                    number(furthest, 3)
                ),
            ));
        }

        // The output.
        let output = OutputReport {
            size_mm: ember_core::warp::Warp::output_size(&warp),
            upright_size_mm: warp.upright_size(),
            turn: self.turn,
            top_points: self.turn.top_points(),
            around: if self.turn.is_quarter() {
                Axis::Y
            } else {
                Axis::X
            },
        };
        self.note_output(&output, profile, &mut notices);

        let report = RotaryReport {
            mode: self.mode,
            shape: ShapeReport {
                tapered: surface.is_tapered(),
                half_angle_deg: surface.half_angle_deg(),
                side_length_mm: surface.side_length(),
            },
            rows,
            wrap,
            handle,
            reference,
            tilt: tilt_report,
            focus,
            output,
            notices,
        };
        Ok(RotaryPlan { report, warp })
    }

    /// The reference radius and where it comes from.
    fn reference(&self, surface: &Surface, middle_radius: Mm) -> (Mm, ReferenceBasis) {
        if let Some(diameter) = self.reference_diameter_mm {
            return (diameter / 2.0, ReferenceBasis::Given);
        }
        if !surface.is_tapered() {
            return (surface.wide_radius(), ReferenceBasis::Cylinder);
        }
        match (self.mode, self.levelled) {
            // Levelled, the object touches the rollers at its wide end.
            (RotaryMode::Roller, true) => (surface.wide_radius(), ReferenceBasis::WideEnd),
            // Lying along them, it is driven where the turning forces of an
            // even pressure balance: the root mean square of its ends.
            (RotaryMode::Roller, false) => {
                let (wide, narrow) = (surface.wide_radius().get(), surface.narrow_radius().get());
                let mean_square = (wide * wide + narrow * narrow) / 2.0;
                (Mm::new(mean_square.sqrt()), ReferenceBasis::RestingLength)
            }
            // In the chuck the reference is whatever is typed in, so the
            // best is chosen: the diameter under the middle of the design.
            _ => (middle_radius, ReferenceBasis::DesignMiddle),
        }
    }

    /// How far the object is tilted as it is held, and on what footing the
    /// figure stands.
    fn tilt(&self, surface: &Surface, notices: &mut Vec<Notice>) -> (Tilt, TiltBasis) {
        // An object that drops between the rollers is not held at all.
        // Levelled, only its wide end rests on them; lying along them, its
        // narrow end must rest there too.
        let resting = if self.levelled {
            surface.wide_radius()
        } else {
            surface.narrow_radius()
        };
        if let Some(cradle) = self.roller_cradle
            && cradle.centre_height(resting).is_none()
        {
            notices.push(Notice::problem(
                "falls_between_rollers",
                format!(
                    "The rollers' axes are {} apart with {} between the rollers, and the object \
                     is {} across where it would rest on them: it would drop between them.",
                    mm(cradle.roller_spacing_mm.get()),
                    mm(cradle.gap().get()),
                    mm(resting.get() * 2.0)
                ),
            ));
        }
        if !surface.is_tapered() {
            return (Tilt::LEVEL, TiltBasis::Cylinder);
        }
        if self.levelled {
            return (Tilt::LEVEL, TiltBasis::Levelled);
        }
        let (held, basis) = match (self.mode, self.roller_cradle) {
            (RotaryMode::Roller, Some(cradle)) => (Support::Cradle(cradle), TiltBasis::Rollers),
            (RotaryMode::Roller, None) => (Support::Flat, TiltBasis::FlatSurface),
            _ => (Support::AxisLevel, TiltBasis::ChuckAxisLevel),
        };
        match support::tilt(surface, held) {
            Some(tilt) => (tilt, basis),
            // It does not rest on these rollers (said above); give the
            // least it could be tilted, so that the rest can be reported.
            None => (
                support::tilt(surface, Support::Flat).unwrap_or(Tilt::LEVEL),
                TiltBasis::FlatSurface,
            ),
        }
    }

    fn check_machine(
        &self,
        profile: &MachineProfile,
        surface: &Surface,
        notices: &mut Vec<Notice>,
    ) {
        let Some(rotary) = &profile.rotary else {
            notices.push(Notice::problem(
                "no_rotary",
                format!("The machine profile of {} has no rotary.", profile.name),
            ));
            return;
        };
        let Some(range) = rotary.range(self.mode) else {
            notices.push(Notice::problem(
                "mode_not_offered",
                format!("{} has no {} mode.", rotary.name, self.mode),
            ));
            return;
        };
        let (wide, narrow) = (surface.wide_radius() * 2.0, surface.narrow_radius() * 2.0);
        if !(range.accepts(wide) && range.accepts(narrow)) {
            let object = if surface.is_tapered() {
                format!("{} to {} across", mm(narrow.get()), mm(wide.get()))
            } else {
                format!("{} across", mm(wide.get()))
            };
            notices.push(Notice::problem(
                "diameter_out_of_range",
                format!(
                    "The {} mode of {} takes {} to {}; the object is {}.",
                    self.mode,
                    rotary.name,
                    mm(range.min_diameter_mm.get()),
                    mm(range.max_diameter_mm.get()),
                    object
                ),
            ));
        }
    }

    fn note_reference(
        &self,
        reference: &ReferenceReport,
        surface: &Surface,
        notices: &mut Vec<Notice>,
    ) {
        let diameter = mm(reference.diameter_mm.get());
        if self.mode == RotaryMode::Chuck {
            let which = match reference.basis {
                ReferenceBasis::Given => "the diameter given with the setup",
                ReferenceBasis::Cylinder => "the cylinder's diameter",
                _ => "the tumbler's diameter under the middle of the design",
            };
            notices.push(Notice::note(
                "enter_diameter",
                format!(
                    "In the control software, give the object's diameter as {diameter} \
                     (perimeter {}): {which}. The file is drawn for exactly that figure.",
                    mm(reference.circumference_mm.get())
                ),
            ));
            return;
        }
        if !surface.is_tapered() {
            return;
        }
        match reference.basis {
            ReferenceBasis::RestingLength => notices.push(Notice::warning(
                "roller_drive_estimated",
                format!(
                    "On rollers a tapered object is driven wherever it grips them. The file is \
                     drawn for a drive at {diameter} across, which is right if it rests evenly \
                     along its whole side; the width of the engraving is only as true as that. \
                     The chuck turns every row through a known angle and is exact."
                ),
            )),
            ReferenceBasis::WideEnd => notices.push(Notice::note(
                "roller_drive_wide_end",
                format!(
                    "Levelled, a tapered object touches the rollers at its wide end, so the \
                     file is drawn for a drive at {diameter} across. If it rests on them \
                     somewhere else, give the diameter there."
                ),
            )),
            _ => {}
        }
    }

    fn note_tilt(
        &self,
        tilt: &TiltReport,
        focus: &FocusReport,
        surface: &Surface,
        notices: &mut Vec<Notice>,
    ) {
        if tilt.level {
            return;
        }
        let how = if self.mode == RotaryMode::Chuck {
            format!(
                "tilt the chuck by {} with the L-shaped module, until the top of the object is \
                 level",
                degrees(surface.half_angle_deg())
            )
        } else {
            format!(
                "raise the narrow end by about {} on the support module, until the top of the \
                 object is level (its underside is then {} higher at the narrow end than at the \
                 wide one)",
                mm(tilt.drop_mm.get()),
                mm(tilt.level_underside_rise_mm.get())
            )
        };
        if tilt.basis == TiltBasis::FlatSurface {
            notices.push(Notice::note(
                "tilt_is_least",
                "The rollers have not been measured, so the tilt is given as it would be on a \
                 flat surface, which is the least it can be on rollers. Give the rollers' \
                 diameter and the distance between their axes for the real figure.",
            ));
        }
        let slope = format!(
            "The surface under the laser slopes by {}, so over the height of the design it \
             rises or falls by {}",
            degrees(tilt.surface_tilt_deg),
            mm(focus.span_mm.get())
        );
        if focus.exceeds {
            notices.push(Notice::warning(
                "focus_exceeds",
                format!(
                    "{slope}: more than the {} depth of focus. Part of the design will be out \
                     of focus. To level it, {how}; then say so in the setup.",
                    mm(focus.depth_of_focus_mm.get())
                ),
            ));
        } else {
            notices.push(Notice::note(
                "not_level",
                format!(
                    "{slope}, within the {} depth of focus. Set the focus at the middle of the \
                     design. To level it, {how}.",
                    mm(focus.depth_of_focus_mm.get())
                ),
            ));
        }
    }

    fn note_output(
        &self,
        output: &OutputReport,
        profile: &MachineProfile,
        notices: &mut Vec<Notice>,
    ) {
        if output.around == Axis::X {
            notices.push(Notice::warning(
                "turn_not_along_rotary",
                "The output is not turned onto its side, so its width runs round the object \
                 along the canvas's X. On the xTool S1 the rotary takes the place of the \
                 canvas's Y: turn it a quarter, towards the end the object's top is at.",
            ));
            return;
        }
        let along = output.size_mm.width.get();
        let bed = profile.working_area_mm.width.get();
        if along > bed {
            notices.push(Notice::problem(
                "longer_than_the_bed",
                format!(
                    "The design is {} long along the object, and the laser's head travels {} at \
                     most.",
                    mm(along),
                    mm(bed)
                ),
            ));
        }
        if !AXIS_CONFIRMED {
            notices.push(Notice::note(
                "canvas_axis_inferred",
                format!(
                    "The file lies on its side, with the top of the design to the {}, to match \
                     an object whose top is at that end of the rotary. That the canvas's Y is \
                     the turning of the rotary is drawn from xTool's documents and not stated \
                     in them: engrave a small test before a real piece.",
                    output.top_points.label()
                ),
            ));
        }
    }
}

/// Where the reference diameter comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceBasis {
    /// It was given with the setup.
    Given,
    /// The object is a cylinder: its own diameter.
    Cylinder,
    /// Chuck, tapered: the diameter under the middle row of the design,
    /// which keeps the output nearest the design and the laser's lines most
    /// evenly spread.
    DesignMiddle,
    /// Roller, tapered, levelled: the diameter of the wide end, where a
    /// levelled object touches the rollers.
    WideEnd,
    /// Roller, tapered, not levelled: the root mean square of the two end
    /// diameters, at which an object resting evenly along its side is
    /// driven. An estimate.
    RestingLength,
}

/// On what footing the tilt stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TiltBasis {
    /// The object is a cylinder, which lies level.
    Cylinder,
    /// The setup says the surface has been levelled.
    Levelled,
    /// In the chuck with its axis level: the surface leans by the taper's
    /// half-angle.
    ChuckAxisLevel,
    /// On the rollers, from their measured diameter and spacing.
    Rollers,
    /// On the rollers, which have not been measured: as on a flat surface,
    /// the least it can be.
    FlatSurface,
}

/// An axis of the output file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// Left to right.
    X,
    /// Top to bottom.
    Y,
}

/// The object's shape, as far as a round job cares.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ShapeReport {
    /// Whether the two ends differ.
    pub tapered: bool,
    /// How far the side leans from the axis, in degrees; 0 for a cylinder.
    pub half_angle_deg: f64,
    /// The length of the side between the two diameters; absent for a
    /// cylinder, whose length is not known.
    pub side_length_mm: Option<Mm>,
}

/// One row of the design on the object.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Row {
    /// How far down the object's side from its top edge the row is; absent
    /// for a cylinder.
    pub distance_from_top_mm: Option<Mm>,
    /// The object's diameter under the row.
    pub diameter_mm: Mm,
    /// How much wider (above 1) or narrower (below 1) the row is drawn than
    /// it engraves: the reference diameter over this one.
    pub scale: f64,
    /// How wide the row is drawn in the output.
    pub drawn_width_mm: Mm,
    /// How far apart the laser's lines are on the surface on this row, as a
    /// multiple of the line interval: this diameter over the reference.
    pub line_spacing: f64,
}

/// The top, middle and bottom rows of the design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rows {
    /// The top row.
    pub top: Row,
    /// The row half-way down.
    pub middle: Row,
    /// The bottom row.
    pub bottom: Row,
}

/// The diameter at which the canvas is true.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ReferenceReport {
    /// The reference diameter.
    pub diameter_mm: Mm,
    /// The distance round the object at that diameter: the "perimeter" the
    /// control software also takes.
    pub circumference_mm: Mm,
    /// Where the figure comes from.
    pub basis: ReferenceBasis,
    /// Whether it has to be typed into the control software: true for the
    /// chuck, false for the rollers, which need no diameter.
    pub enter_in_software: bool,
}

/// How far the object is tilted as it is held.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TiltReport {
    /// On what footing the figures stand.
    pub basis: TiltBasis,
    /// Whether the surface under the laser is level.
    pub level: bool,
    /// The tilt of the object's axis from level, in degrees.
    pub axis_tilt_deg: f64,
    /// The tilt of the surface under the laser from level, in degrees.
    pub surface_tilt_deg: f64,
    /// How far the surface under the laser drops from the wide end of the
    /// tapered section to the narrow end, as it is held. Raising the narrow
    /// end by this much levels it.
    pub drop_mm: Mm,
    /// Once the surface is level: how much higher the underside of the
    /// narrow end is than the underside of the wide end.
    pub level_underside_rise_mm: Mm,
    /// By how much the length along the object is drawn shorter: the
    /// cosine of the surface's tilt.
    pub along_scale: f64,
}

/// How far the focus drifts over the design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FocusReport {
    /// How far the surface under the laser rises or falls from the top row
    /// of the design to the bottom row.
    pub span_mm: Mm,
    /// The furthest the surface is from the focus when the focus is set at
    /// the middle row: half the span.
    pub error_mm: Mm,
    /// The depth of focus the span was held against.
    pub depth_of_focus_mm: Mm,
    /// Where that figure comes from.
    pub depth_of_focus_source: String,
    /// Whether the span is more than the depth of focus.
    pub exceeds: bool,
}

/// The file the machine is given.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OutputReport {
    /// The size of the file's page.
    pub size_mm: Size,
    /// The size before it is turned: round the object by along it.
    pub upright_size_mm: Size,
    /// How it is turned.
    pub turn: Turn,
    /// Where the top of the design points in the file.
    pub top_points: Heading,
    /// The axis of the file that runs round the object.
    pub around: Axis,
}

/// Everything a rotary job's geometry comes to, as plain data for the
/// command line and the app.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RotaryReport {
    /// How the object is held.
    pub mode: RotaryMode,
    /// The object's shape.
    pub shape: ShapeReport,
    /// The top, middle and bottom rows of the design.
    pub rows: Rows,
    /// How far round the object the design reaches.
    pub wrap: WrapReport,
    /// Whether the design keeps off the handle, if one was given.
    pub handle: Option<HandleReport>,
    /// The diameter at which the canvas is true.
    pub reference: ReferenceReport,
    /// How far the object is tilted.
    pub tilt: TiltReport,
    /// How far the focus drifts over the design.
    pub focus: FocusReport,
    /// The file the machine is given.
    pub output: OutputReport,
    /// What the check found, in words.
    pub notices: Vec<Notice>,
}

impl RotaryReport {
    /// Whether the job can be engraved as it stands: no notice is a
    /// problem.
    pub fn is_ok(&self) -> bool {
        notice::no_problems(&self.notices)
    }

    /// `Ok` if the job can be engraved as it stands, otherwise an error
    /// that lists what stops it.
    pub fn require_ok(&self) -> Result<()> {
        notice::refuse_problems("rotary setup", &self.notices)
    }
}

/// The warp and the report made from a [`RotarySetup`].
#[derive(Debug, Clone, PartialEq)]
pub struct RotaryPlan {
    report: RotaryReport,
    warp: RotaryWarp,
}

impl RotaryPlan {
    /// What the setup comes to.
    pub fn report(&self) -> &RotaryReport {
        &self.report
    }

    /// The warp: hand it to whatever makes the raster or warps the paths.
    pub fn warp(&self) -> &RotaryWarp {
        &self.warp
    }

    /// The report and the warp, taken apart.
    pub fn into_parts(self) -> (RotaryReport, RotaryWarp) {
        (self.report, self.warp)
    }
}

#[cfg(test)]
mod tests;
