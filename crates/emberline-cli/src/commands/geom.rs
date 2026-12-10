//! `emberline-cli geom`: object geometry (brief section 4.4).
//!
//! Everything `ember-geom` works out, from the command line:
//!
//! - `geom flat`: a design on the bed, and its margins;
//! - `geom rotary`: a design on a cylinder or a tapered tumbler: the wrap,
//!   the handle, the taper's compensation, the tilt and the focus;
//! - `geom warp`: vector artwork redrawn for that object, as the file to
//!   give xTool Studio;
//! - `geom fit`: whether the object fits under the laser, and which level
//!   of the riser's base plate to use;
//! - `geom advise`: which rotary mode to hold it in.
//!
//! A check that finds something that stops the job prints its report all
//! the same and then exits with status 2, so that a person sees the whole
//! picture and a script sees that the job cannot go ahead.
//!
//! `docs/geometry.md` derives the sums behind every figure printed here.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::id::ModuleId;
use ember_core::machine::{LaserKind, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;
use ember_core::warp::Warp;
use ember_geom::advisor::{self, Advice, Held, Verdict};
use ember_geom::fit::{FitObject, FitReport, FitSetup, Levels, Stack};
use ember_geom::flat::{FlatPosition, FlatReport, FlatSetup};
use ember_geom::notice::{Notice, Severity};
use ember_geom::rotary::{RotaryReport, RotarySetup};
use ember_geom::support::RollerCradle;
use ember_geom::turn::{Side, Turn};
use ember_geom::vector::{DEFAULT_TOLERANCE_MM, WarpOptions, warp_art};
use ember_geom::wrap::HandleZone;

use crate::context::{Context, print_json, print_text};
use crate::io::{self, Written};

/// The arguments of `geom`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Place a design on the bed and check its margins
    ///
    /// Says where the design sits on the working area, how much room is
    /// left on each side, and the largest design of the same shape that
    /// would fit.
    Flat(FlatArgs),
    /// Check a design on a cylinder or a tapered tumbler
    ///
    /// Reports how far round the object the design wraps, whether it keeps
    /// off a handle, how a taper is compensated for, how far the object is
    /// tilted, how far the focus drifts, and the size of the file xTool
    /// Studio is given.
    Rotary(Box<RotaryArgs>),
    /// Redraw vector artwork for a cylinder or a tapered tumbler
    ///
    /// Reads an SVG that Emberline wrote, takes its page as the design, and
    /// writes the artwork corrected for the object and turned to lie along
    /// the rotary: the file to give xTool Studio.
    Warp(Box<WarpArgs>),
    /// Check that an object fits under the laser
    ///
    /// Works out how high the surface to be engraved stands above the
    /// riser's base plate, and which level of the plate to use.
    Fit(Box<FitArgs>),
    /// Recommend a rotary mode for an object
    Advise(Box<AdviseArgs>),
}

/// The object: a cylinder by its diameter or circumference, or a tapered
/// tumbler by its two diameters and the height between them.
#[derive(Debug, clap::Args)]
struct ObjectArgs {
    /// A cylinder's diameter
    #[arg(long, value_name = "MM")]
    diameter_mm: Option<f64>,

    /// A cylinder's circumference, for a tape measure wrapped round it
    #[arg(long, value_name = "MM", conflicts_with = "diameter_mm")]
    circumference_mm: Option<f64>,

    /// A tapered tumbler's diameter at its top
    #[arg(long, value_name = "MM", requires_all = ["bottom_diameter_mm", "taper_height_mm"],
          conflicts_with_all = ["diameter_mm", "circumference_mm"])]
    top_diameter_mm: Option<f64>,

    /// A tapered tumbler's diameter at its bottom
    #[arg(long, value_name = "MM", requires = "top_diameter_mm")]
    bottom_diameter_mm: Option<f64>,

    /// The height between a tapered tumbler's two diameters, along its axis
    #[arg(long, value_name = "MM", requires = "top_diameter_mm")]
    taper_height_mm: Option<f64>,
}

impl ObjectArgs {
    /// The round object described, or `None` if nothing was given.
    fn shape(&self) -> Option<ObjectShape> {
        if let Some(diameter) = self.diameter_mm {
            Some(ObjectShape::Cylinder {
                diameter_mm: Mm::new(diameter),
            })
        } else if let Some(circumference) = self.circumference_mm {
            Some(ObjectShape::cylinder_from_circumference(Mm::new(
                circumference,
            )))
        } else {
            match (
                self.top_diameter_mm,
                self.bottom_diameter_mm,
                self.taper_height_mm,
            ) {
                (Some(top), Some(bottom), Some(height)) => Some(ObjectShape::Tapered {
                    top_diameter_mm: Mm::new(top),
                    bottom_diameter_mm: Mm::new(bottom),
                    height_mm: Mm::new(height),
                }),
                _ => None,
            }
        }
    }

    /// The round object described, which there must be.
    fn required(&self) -> Result<ObjectShape> {
        self.shape().ok_or_else(|| {
            Error::invalid(
                "arguments",
                "object",
                "give the object: --diameter-mm or --circumference-mm for a cylinder, or \
                 --top-diameter-mm, --bottom-diameter-mm and --taper-height-mm for a tapered \
                 tumbler",
            )
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum ModeArg {
    /// On the two driven rollers
    Roller,
    /// Gripped by the chuck
    Chuck,
}

impl From<ModeArg> for RotaryMode {
    fn from(mode: ModeArg) -> Self {
        match mode {
            ModeArg::Roller => RotaryMode::Roller,
            ModeArg::Chuck => RotaryMode::Chuck,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum SideArg {
    /// The left-hand end of the rotary, seen from the front of the machine
    Left,
    /// The right-hand end, where the motor and the chuck are on the xTool S1
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum TurnArg {
    /// Not turned
    None,
    /// A quarter turn clockwise: the top of the design to the right
    Clockwise,
    /// A half turn
    Half,
    /// A quarter turn anticlockwise: the top of the design to the left
    Counterclockwise,
}

/// How the object is set up on the rotary.
#[derive(Debug, clap::Args)]
struct SetupArgs {
    #[command(flatten)]
    object: ObjectArgs,

    /// How the object is held
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,

    /// How far the top of the design is below the top edge of a tapered
    /// tumbler, measured along its side
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    offset_from_top_mm: Option<f64>,

    /// The end of the rotary the top of the design points to, seen from
    /// the front of the machine. The file is turned to match
    #[arg(long, value_enum)]
    top: Option<SideArg>,

    /// Turn the file this way instead, for a machine whose rotary does not
    /// lie along the canvas's X
    #[arg(long, value_enum, conflicts_with = "top")]
    turn: Option<TurnArg>,

    /// The surface under the laser has been levelled: the chuck tilted, or
    /// the narrow end raised on the support module
    #[arg(long)]
    levelled: bool,

    /// The diameter typed into the control software (chuck), or the
    /// diameter at which the rollers drive the object. Chosen for you if
    /// not given
    #[arg(long, value_name = "MM")]
    reference_diameter_mm: Option<f64>,

    /// The diameter of the rotary's rollers, if measured
    #[arg(long, value_name = "MM", requires = "roller_spacing_mm")]
    roller_diameter_mm: Option<f64>,

    /// The distance between the rollers' axes, if measured
    #[arg(long, value_name = "MM", requires = "roller_diameter_mm")]
    roller_spacing_mm: Option<f64>,

    /// The width of a strip to keep clear for a handle, measured round the
    /// surface
    #[arg(long, value_name = "MM")]
    handle_width_mm: Option<f64>,

    /// Where the middle of the handle is, as an angle round the object
    /// from the middle of the design
    #[arg(
        long,
        value_name = "DEG",
        default_value_t = 180.0,
        requires = "handle_width_mm",
        allow_negative_numbers = true
    )]
    handle_angle_deg: f64,

    /// The share of the way round, in percent, past which the design draws
    /// a warning
    #[arg(long, value_name = "PERCENT", default_value_t = ember_geom::wrap::DEFAULT_MAX_WRAP_PERCENT)]
    max_wrap_percent: f64,

    /// The laser's depth of focus, in place of xTool's published figure
    #[arg(long, value_name = "MM")]
    depth_of_focus_mm: Option<f64>,

    /// The laser module in use, by its id in the machine profile. The
    /// profile's first module if not given
    #[arg(long, value_name = "ID")]
    module: Option<String>,

    /// Take the whole setup from this file, written by `geom rotary
    /// --save-setup`, instead of from the options above
    #[arg(long, value_name = "FILE", conflicts_with_all = ["diameter_mm", "circumference_mm",
          "top_diameter_mm", "mode", "offset_from_top_mm", "top", "turn", "levelled",
          "reference_diameter_mm", "roller_diameter_mm", "handle_width_mm",
          "max_wrap_percent", "depth_of_focus_mm"])]
    setup: Option<PathBuf>,
}

impl SetupArgs {
    /// The setup these options describe, for a design of `design_size`;
    /// from the file if one was named, with `design_size` then only checked
    /// against it when given.
    fn setup(&self, design_size: Option<Size>) -> Result<RotarySetup> {
        if let Some(path) = &self.setup {
            let setup: RotarySetup = io::read_document(path)?;
            if let Some(size) = design_size {
                let differs = |a: Mm, b: Mm| (a - b).abs().get() > 1e-3;
                if differs(size.width, setup.design_size_mm.width)
                    || differs(size.height, setup.design_size_mm.height)
                {
                    return Err(Error::invalid(
                        "arguments",
                        "setup",
                        format!(
                            "{} is for a design of {}, not of {size}",
                            path.display(),
                            setup.design_size_mm
                        ),
                    ));
                }
            }
            return Ok(setup);
        }
        let object = self.object.required()?;
        let missing = |option: &str, why: &str| Error::invalid("arguments", option, why);
        let mode = self
            .mode
            .ok_or_else(|| missing("mode", "say how the object is held: --mode roller or chuck"))?;
        let turn = match (self.top, self.turn) {
            (Some(SideArg::Left), _) => Turn::for_top_toward(Side::Left),
            (Some(SideArg::Right), _) => Turn::for_top_toward(Side::Right),
            (None, Some(TurnArg::None)) => Turn::None,
            (None, Some(TurnArg::Clockwise)) => Turn::Clockwise,
            (None, Some(TurnArg::Half)) => Turn::Half,
            (None, Some(TurnArg::Counterclockwise)) => Turn::Counterclockwise,
            (None, None) => {
                return Err(missing(
                    "top",
                    "say which end of the rotary the top of the design points to, seen from the \
                     front of the machine: --top left or --top right (on the xTool S1 the motor \
                     and the chuck are at the right)",
                ));
            }
        };
        let size = design_size
            .ok_or_else(|| missing("width-mm", "give the size of the design in millimetres"))?;
        let mut setup = RotarySetup::new(object, mode.into(), size, turn);
        setup.offset_from_top_mm = self.offset_from_top_mm.map(Mm::new);
        setup.levelled = self.levelled;
        setup.reference_diameter_mm = self.reference_diameter_mm.map(Mm::new);
        if let (Some(diameter), Some(spacing)) = (self.roller_diameter_mm, self.roller_spacing_mm) {
            setup.roller_cradle = Some(RollerCradle {
                roller_diameter_mm: Mm::new(diameter),
                roller_spacing_mm: Mm::new(spacing),
            });
        }
        setup.handle = self.handle_width_mm.map(|width| HandleZone {
            angle_from_design_deg: self.handle_angle_deg,
            width_mm: Mm::new(width),
        });
        setup.max_wrap_percent = self.max_wrap_percent;
        setup.depth_of_focus_mm = self.depth_of_focus_mm.map(Mm::new);
        Ok(setup)
    }

    /// The kind of laser in use: that of the module named, or of the
    /// profile's first.
    fn laser(&self, context: &Context) -> Result<LaserKind> {
        let profile = &context.profile;
        let module = match &self.module {
            Some(id) => {
                let id = ModuleId::new(id.as_str())?;
                profile.module(&id).ok_or_else(|| {
                    Error::invalid(
                        "arguments",
                        "module",
                        format!("{id} is not a module of {}", profile.name),
                    )
                })?
            }
            None => profile.modules.first().ok_or_else(|| {
                Error::invalid(
                    "machine profile",
                    "modules",
                    "must list at least one module",
                )
            })?,
        };
        Ok(module.kind)
    }
}

#[derive(Debug, clap::Args)]
struct FlatArgs {
    /// The width of the design
    #[arg(long, value_name = "MM")]
    width_mm: f64,

    /// The height of the design
    #[arg(long, value_name = "MM")]
    height_mm: f64,

    /// Where its left edge is, from the left edge of the working area.
    /// Centred if neither this nor --y-mm is given
    #[arg(
        long,
        value_name = "MM",
        requires = "y_mm",
        allow_negative_numbers = true
    )]
    x_mm: Option<f64>,

    /// Where its top edge is, from the top edge of the working area
    #[arg(
        long,
        value_name = "MM",
        requires = "x_mm",
        allow_negative_numbers = true
    )]
    y_mm: Option<f64>,

    /// How far from every edge of the working area it must stay
    #[arg(long, value_name = "MM", default_value_t = 0.0)]
    margin_mm: f64,
}

#[derive(Debug, clap::Args)]
struct RotaryArgs {
    /// The width of the design, round the object
    #[arg(long, value_name = "MM", required_unless_present = "setup")]
    width_mm: Option<f64>,

    /// The height of the design, down the object's side
    #[arg(long, value_name = "MM", required_unless_present = "setup")]
    height_mm: Option<f64>,

    #[command(flatten)]
    setup: SetupArgs,

    /// Write the setup to this file, for `geom warp --setup` and other
    /// subcommands to use
    #[arg(long, value_name = "FILE")]
    save_setup: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
struct WarpArgs {
    /// The artwork to redraw: an SVG that Emberline wrote. Its page is
    /// taken as the design
    art: PathBuf,

    /// The file to write: the artwork for xTool Studio
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    #[command(flatten)]
    setup: SetupArgs,

    /// How far, at most, the redrawn paths may lie from where the
    /// correction really puts them
    #[arg(long, value_name = "MM", default_value_t = DEFAULT_TOLERANCE_MM)]
    tolerance_mm: f64,
}

#[derive(Debug, clap::Args)]
struct FitArgs {
    #[command(flatten)]
    object: ObjectArgs,

    /// How a round object is held
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,

    /// The thickness of a flat piece, in place of a round object
    #[arg(long, value_name = "MM", conflicts_with_all = ["diameter_mm", "circumference_mm",
          "top_diameter_mm", "mode"])]
    thickness_mm: Option<f64>,

    /// The height of what a flat piece lies on: 26 for xTool's honeycomb
    /// panel, 8 for its slats
    #[arg(
        long,
        value_name = "MM",
        default_value_t = 0.0,
        requires = "thickness_mm"
    )]
    underlay_mm: f64,

    /// Measured: the height of the chuck's axis above the base plate
    #[arg(long, value_name = "MM", conflicts_with_all = ["measured_diameter_mm", "measured_top_mm"])]
    chuck_axis_height_mm: Option<f64>,

    /// Measured: the diameter of a straight cylinder held by the rotary
    #[arg(long, value_name = "MM", requires = "measured_top_mm")]
    measured_diameter_mm: Option<f64>,

    /// Measured: the height of that cylinder's top above the base plate
    #[arg(long, value_name = "MM", requires = "measured_diameter_mm")]
    measured_top_mm: Option<f64>,

    /// Measured: the diameter of the rotary's rollers
    #[arg(long, value_name = "MM", requires = "roller_spacing_mm")]
    roller_diameter_mm: Option<f64>,

    /// Measured: the distance between the rollers' axes
    #[arg(long, value_name = "MM", requires = "roller_diameter_mm")]
    roller_spacing_mm: Option<f64>,

    /// Measured: the tallest surface the laser focuses on at each position
    /// of the riser's base plate, highest position first, in place of
    /// xTool's published figures
    #[arg(
        long,
        value_name = "MM,MM,...",
        value_delimiter = ',',
        requires = "focus_travel_mm"
    )]
    clearances_mm: Vec<f64>,

    /// Measured: how far down from there the laser can still focus
    #[arg(long, value_name = "MM", requires = "clearances_mm")]
    focus_travel_mm: Option<f64>,

    /// The room a level must have to spare above and below the surface
    #[arg(long, value_name = "MM", default_value_t = ember_geom::fit::DEFAULT_MARGIN_MM)]
    margin_mm: f64,
}

#[derive(Debug, clap::Args)]
struct AdviseArgs {
    #[command(flatten)]
    object: ObjectArgs,

    /// A sphere's diameter, in place of a cylinder or a tumbler
    #[arg(long, value_name = "MM", conflicts_with_all = ["diameter_mm", "circumference_mm",
          "top_diameter_mm", "ring_diameter_mm"])]
    sphere_diameter_mm: Option<f64>,

    /// A ring's diameter, in place of a cylinder or a tumbler
    #[arg(long, value_name = "MM", conflicts_with_all = ["diameter_mm", "circumference_mm",
          "top_diameter_mm"])]
    ring_diameter_mm: Option<f64>,

    /// The object has a handle
    #[arg(long)]
    handle: bool,
}

/// Runs `geom`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Flat(args) => flat(args, context),
        Action::Rotary(args) => rotary(args, context),
        Action::Warp(args) => warp(args, context),
        Action::Fit(args) => fit(args, context),
        Action::Advise(args) => advise(args, context),
    }
}

fn flat(args: &FlatArgs, context: &Context) -> Result<()> {
    let setup = FlatSetup {
        design_size_mm: Size::new(args.width_mm, args.height_mm),
        position: match (args.x_mm, args.y_mm) {
            (Some(x), Some(y)) => FlatPosition::At {
                x_mm: Mm::new(x),
                y_mm: Mm::new(y),
            },
            _ => FlatPosition::Centred,
        },
        margin_mm: Mm::new(args.margin_mm),
    };
    let report = setup.check(&context.profile)?;
    if context.json {
        print_json(&report)?;
    } else {
        print_text(&flat_text(&setup, &report));
    }
    report.require_ok()
}

fn rotary(args: &RotaryArgs, context: &Context) -> Result<()> {
    let size = match (args.width_mm, args.height_mm) {
        (Some(width), Some(height)) => Some(Size::new(width, height)),
        _ => None,
    };
    let setup = args.setup.setup(size)?;
    let plan = setup.plan(&context.profile, args.setup.laser(context)?)?;
    let report = plan.report();
    let written = match &args.save_setup {
        Some(path) => vec![io::write_document(path, &setup)?],
        None => Vec::new(),
    };
    if context.json {
        print_json(&RotaryOutput {
            setup: &setup,
            report,
            wrote: &written,
        })?;
    } else {
        print_text(&rotary_text(&setup, report));
        io::report(&written, context)?;
    }
    report.require_ok()
}

fn warp(args: &WarpArgs, context: &Context) -> Result<()> {
    io::keep_apart(&args.art, &args.output)?;
    if let Some(setup) = &args.setup.setup {
        io::keep_apart(setup, &args.output)?;
    }
    let art = io::read_art(&args.art)?;
    let setup = args.setup.setup(Some(art.size_mm))?;
    let plan = setup.plan(&context.profile, args.setup.laser(context)?)?;
    let report = plan.report();
    // A job that cannot be engraved as it stands gets no file.
    report.require_ok()?;
    let warped = warp_art(
        &art,
        plan.warp(),
        &WarpOptions {
            tolerance_mm: args.tolerance_mm,
        },
    )?;
    let written = [io::write_art(&args.output, &warped)?];
    for notice in &report.notices {
        if notice.severity == Severity::Warning {
            context.note(&notice.message);
        }
    }
    if context.json {
        print_json(&WarpOutput {
            setup: &setup,
            report,
            design_size_mm: plan.warp().design_size(),
            segments_before: art.segment_count(),
            segments_after: warped.segment_count(),
            wrote: &written,
        })
    } else {
        io::report(&written, context)?;
        print_text(&warp_text(
            report,
            art.segment_count(),
            warped.segment_count(),
        ));
        Ok(())
    }
}

fn fit(args: &FitArgs, context: &Context) -> Result<()> {
    let object = match args.thickness_mm {
        Some(thickness) => FitObject::Flat {
            thickness_mm: Mm::new(thickness),
            underlay_mm: Mm::new(args.underlay_mm),
        },
        None => FitObject::Round {
            object: args.object.required()?,
            mode: args
                .mode
                .ok_or_else(|| {
                    Error::invalid(
                        "arguments",
                        "mode",
                        "say how the object is held: --mode roller or chuck",
                    )
                })?
                .into(),
        },
    };
    let levels = match args.focus_travel_mm {
        Some(travel) => {
            let heights: Vec<Mm> = args.clearances_mm.iter().copied().map(Mm::new).collect();
            Levels::measured(&heights, Mm::new(travel))?
        }
        None => Levels::for_profile(&context.profile).ok_or_else(|| {
            Error::invalid(
                "arguments",
                "clearances-mm",
                format!(
                    "nothing is published for the riser of {}: give the tallest surface the \
                     laser focuses on at each position of its base plate, and --focus-travel-mm",
                    context.profile.name
                ),
            )
        })?,
    };
    let cradle = match (args.roller_diameter_mm, args.roller_spacing_mm) {
        (Some(diameter), Some(spacing)) => {
            Some(RollerCradle::new(Mm::new(diameter), Mm::new(spacing))?)
        }
        _ => None,
    };
    let stack = match (
        args.chuck_axis_height_mm,
        args.measured_diameter_mm,
        args.measured_top_mm,
        args.mode,
    ) {
        (Some(axis), _, _, _) => Some(Stack::Chuck {
            axis_height_mm: Mm::new(axis),
        }),
        (None, Some(diameter), Some(top), Some(ModeArg::Chuck)) => {
            Some(Stack::chuck_from_top(Mm::new(diameter), Mm::new(top)))
        }
        (None, Some(diameter), Some(top), _) => Some(Stack::Rollers {
            reference_diameter_mm: Mm::new(diameter),
            reference_top_mm: Mm::new(top),
            cradle,
        }),
        _ => None,
    };
    let mut setup = FitSetup::new(object, levels);
    setup.stack = stack;
    setup.margin_mm = Mm::new(args.margin_mm);
    let report = setup.check()?;
    if context.json {
        print_json(&report)?;
    } else {
        print_text(&fit_text(&setup, &report));
    }
    report.require_ok()
}

fn advise(args: &AdviseArgs, context: &Context) -> Result<()> {
    let held = match (args.sphere_diameter_mm, args.ring_diameter_mm) {
        (Some(diameter), _) => Held::Sphere {
            diameter_mm: Mm::new(diameter),
        },
        (None, Some(diameter)) => Held::Ring {
            diameter_mm: Mm::new(diameter),
        },
        (None, None) => Held::Shape(args.object.shape().ok_or_else(|| {
            Error::invalid(
                "arguments",
                "object",
                "give the object: --diameter-mm, the three options of a tapered tumbler, \
                 --sphere-diameter-mm or --ring-diameter-mm",
            )
        })?),
    };
    let advice = advisor::advise(&context.profile, &held, args.handle)?;
    if context.json {
        print_json(&advice)?;
    } else {
        print_text(&advise_text(&advice));
    }
    advice.require_ok()
}

/// What `geom rotary` prints under `--json`.
#[derive(Debug, Serialize)]
struct RotaryOutput<'a> {
    setup: &'a RotarySetup,
    report: &'a RotaryReport,
    wrote: &'a [Written],
}

/// What `geom warp` prints under `--json`.
#[derive(Debug, Serialize)]
struct WarpOutput<'a> {
    setup: &'a RotarySetup,
    report: &'a RotaryReport,
    design_size_mm: Size,
    /// How many segments the artwork had, and has now.
    segments_before: usize,
    segments_after: usize,
    wrote: &'a [Written],
}

/// A number to at most `decimals` places, without trailing zeros.
fn number(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

fn mm(value: Mm) -> String {
    format!("{} mm", number(value.get(), 2))
}

fn size(size: Size) -> String {
    format!(
        "{} x {} mm",
        number(size.width.get(), 2),
        number(size.height.get(), 2)
    )
}

/// The notices of a report, one to a line, gravest first.
fn notices_text(notices: &[Notice]) -> String {
    let mut text = String::new();
    for severity in [Severity::Problem, Severity::Warning, Severity::Note] {
        for notice in notices.iter().filter(|notice| notice.severity == severity) {
            let label = match severity {
                Severity::Problem => "PROBLEM",
                Severity::Warning => "Warning",
                Severity::Note => "Note",
            };
            let _ = writeln!(text, "  {label}: {}", notice.message);
        }
    }
    text
}

fn object_text(object: &ObjectShape) -> String {
    match *object {
        ObjectShape::Flat => "flat piece".to_owned(),
        ObjectShape::Cylinder { diameter_mm } => format!("cylinder {} across", mm(diameter_mm)),
        ObjectShape::Tapered {
            top_diameter_mm,
            bottom_diameter_mm,
            height_mm,
        } => format!(
            "tapered tumbler {} across the top, {} across the bottom, {} tall",
            mm(top_diameter_mm),
            mm(bottom_diameter_mm),
            mm(height_mm)
        ),
    }
}

fn flat_text(setup: &FlatSetup, report: &FlatReport) -> String {
    const LABEL: usize = 10;
    let position = report.position_mm;
    let margins = report.margins_mm;
    let mut text = format!(
        "{} at ({}, {}) on a bed of {}: {}\n",
        size(setup.design_size_mm),
        number(position.x.get(), 2),
        number(position.y.get(), 2),
        size(report.working_area_mm),
        if report.fits { "fits" } else { "does not fit" }
    );
    let _ = writeln!(
        text,
        "  {:<LABEL$}left {}, top {}, right {}, bottom {}; asked for {}",
        "Margins",
        mm(margins.left),
        mm(margins.top),
        mm(margins.right),
        mm(margins.bottom),
        mm(report.margin_mm)
    );
    if let Some(largest) = report.largest_size_mm {
        let _ = writeln!(
            text,
            "  {:<LABEL$}{} is the largest of this shape that fits",
            "Largest",
            size(largest)
        );
    }
    text.push_str(&notices_text(&report.notices));
    text
}

fn rotary_text(setup: &RotarySetup, report: &RotaryReport) -> String {
    const LABEL: usize = 11;
    let mut text = format!(
        "{}, {}\n",
        capitalised(&object_text(&setup.object)),
        match report.mode {
            RotaryMode::Chuck => "in the chuck".to_owned(),
            RotaryMode::Roller => "on the rollers".to_owned(),
            other => format!("in the {other} mode"),
        }
    );
    let mut line = |label: &str, value: String| {
        let _ = writeln!(text, "  {label:<LABEL$}{value}");
    };
    if let Some(side) = report.shape.side_length_mm {
        line(
            "Shape",
            format!(
                "its side is {} long and leans {}° from its axis",
                mm(side),
                number(report.shape.half_angle_deg, 2)
            ),
        );
    }
    line(
        "Design",
        match setup.offset_from_top_mm {
            Some(offset) => format!(
                "{}, its top {} below the top edge",
                size(setup.design_size_mm),
                mm(offset)
            ),
            None => size(setup.design_size_mm),
        },
    );
    if report.shape.tapered {
        for (name, row) in [
            ("top", report.rows.top),
            ("middle", report.rows.middle),
            ("bottom", report.rows.bottom),
        ] {
            line(
                if name == "top" { "Rows" } else { "" },
                format!(
                    "{name:<7}{} across, drawn {} wide (x {})",
                    mm(row.diameter_mm),
                    mm(row.drawn_width_mm),
                    number(row.scale, 4)
                ),
            );
        }
    }
    let wrap = &report.wrap;
    line(
        "Wrap",
        format!(
            "{} percent of the way round ({}°){}; the limit is {} percent, {} wide",
            number(wrap.most.percent, 1),
            number(wrap.most.degrees, 1),
            if report.shape.tapered {
                " on the narrowest row"
            } else {
                ""
            },
            number(wrap.limit_percent, 1),
            mm(wrap.widest_within_limit_mm)
        ),
    );
    if let Some(handle) = &report.handle {
        line(
            "Handle",
            if handle.clear {
                format!("clear by {}", mm(handle.clearance_mm))
            } else {
                format!("the design reaches {} into it", mm(-handle.clearance_mm))
            },
        );
    }
    line(
        "Reference",
        format!(
            "{} across, {} round{}",
            mm(report.reference.diameter_mm),
            mm(report.reference.circumference_mm),
            if report.reference.enter_in_software {
                ": the diameter to give the control software"
            } else {
                ": where the rollers drive the object"
            }
        ),
    );
    line(
        "Tilt",
        if report.tilt.level {
            "the surface under the laser is level".to_owned()
        } else {
            format!(
                "the surface under the laser slopes {}°, dropping {} over the taper",
                number(report.tilt.surface_tilt_deg, 2),
                mm(report.tilt.drop_mm)
            )
        },
    );
    line(
        "Focus",
        format!(
            "drifts {} over the design; the depth of focus is {}",
            mm(report.focus.span_mm),
            mm(report.focus.depth_of_focus_mm)
        ),
    );
    line(
        "File",
        format!(
            "{}, the top of the design pointing {}",
            size(report.output.size_mm),
            report.output.top_points.label()
        ),
    );
    text.push_str(&notices_text(&report.notices));
    text
}

fn warp_text(report: &RotaryReport, before: usize, after: usize) -> String {
    let mut text = format!(
        "  The top of the design points {}; {before} segments became {after}.\n",
        report.output.top_points.label()
    );
    if report.reference.enter_in_software {
        let _ = writeln!(
            text,
            "  In the control software, give the object's diameter as {} (perimeter {}).",
            mm(report.reference.diameter_mm),
            mm(report.reference.circumference_mm)
        );
    }
    text
}

fn fit_text(setup: &FitSetup, report: &FitReport) -> String {
    let what = match &setup.object {
        FitObject::Flat { thickness_mm, .. } => format!("Flat piece {} thick", mm(*thickness_mm)),
        FitObject::Round { object, mode } => {
            format!("{} ({mode})", capitalised(&object_text(object)))
        }
    };
    let mut text = match (report.lowest_surface_mm, report.highest_surface_mm) {
        (Some(low), Some(high)) if low == high => {
            format!("{what}: its surface is {} above the base plate\n", mm(high))
        }
        (Some(low), Some(high)) => format!(
            "{what}: its surface is {} to {} above the base plate\n",
            mm(low),
            mm(high)
        ),
        _ => format!("{what}: how high it stands has not been measured\n"),
    };
    for level in &report.levels {
        let verdict = match (level.fits, level.room_above_mm, level.room_below_mm) {
            (Some(true), Some(above), Some(below)) => {
                format!("fits, with {} above and {} below", mm(above), mm(below))
            }
            (Some(false), Some(above), Some(below)) => {
                if above.get() < below.get() {
                    format!("too tall by {}", mm(-above))
                } else {
                    format!("too far from the laser by {}", mm(-below))
                }
            }
            _ => "not measured".to_owned(),
        };
        let listed = match level.listed {
            Some(true) => "; listed by xTool",
            Some(false) => "; not listed by xTool",
            None => "",
        };
        let _ = writeln!(
            text,
            "  Level {:<4}takes {} to {}: {verdict}{listed}",
            level.name,
            number(level.lowest_mm.get(), 2),
            mm(level.highest_mm)
        );
    }
    match &report.recommended {
        Some(level) => {
            let _ = writeln!(text, "  Use level {level}.");
        }
        None => text.push_str("  No level to recommend.\n"),
    }
    let _ = writeln!(text, "  Levels from: {}", report.levels_source);
    text.push_str(&notices_text(&report.notices));
    text
}

fn advise_text(advice: &Advice) -> String {
    let mut text = match advice.recommended {
        Some(mode) => format!("Use the {mode} mode.\n"),
        None if advice.modes.is_empty() => String::new(),
        None => "No mode holds it.\n".to_owned(),
    };
    for mode in &advice.modes {
        let verdict = match mode.verdict {
            Verdict::Recommended => "recommended",
            Verdict::Possible => "possible",
            Verdict::No => "no",
        };
        let _ = writeln!(
            text,
            "  {:<8}{verdict:<13}{}",
            mode.mode.label(),
            mode.reason
        );
    }
    text.push_str(&notices_text(&advice.notices));
    text
}

fn capitalised(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::machine::MachineProfile;

    fn tumbler() -> RotarySetup {
        let mut setup = RotarySetup::new(
            ObjectShape::Tapered {
                top_diameter_mm: Mm::new(88.0),
                bottom_diameter_mm: Mm::new(70.0),
                height_mm: Mm::new(150.0),
            },
            RotaryMode::Chuck,
            Size::new(80.0, 100.0),
            Turn::Clockwise,
        );
        setup.offset_from_top_mm = Some(Mm::new(25.0));
        setup
    }

    /// The tumbler of `docs/geometry.md`, worked examples 2 and 4, as a
    /// person reads it.
    #[test]
    fn the_rotary_report_reads_as_the_worked_example() {
        let setup = tumbler();
        let plan = setup
            .plan(&MachineProfile::default(), LaserKind::BlueDiode)
            .unwrap();
        let text = rotary_text(&setup, plan.report());
        let expected_start = "\
Tapered tumbler 88 mm across the top, 70 mm across the bottom, 150 mm tall, in the chuck
  Shape      its side is 150.27 mm long and leans 3.43° from its axis
  Design     80 x 100 mm, its top 25 mm below the top edge
  Rows       top    85.01 mm across, drawn 74.36 mm wide (x 0.9295)
             middle 79.02 mm across, drawn 80 mm wide (x 1)
             bottom 73.03 mm across, drawn 86.56 mm wide (x 1.082)
  Wrap       34.9 percent of the way round (125.5°) on the narrowest row; the limit is 40 percent, 91.77 mm wide
  Reference  79.02 mm across, 248.24 mm round: the diameter to give the control software
  Tilt       the surface under the laser slopes 3.43°, dropping 9 mm over the taper
  Focus      drifts 5.99 mm over the design; the depth of focus is 4 mm
  File       99.82 x 86.56 mm, the top of the design pointing right
  Warning: The surface under the laser slopes by 3.43°";
        assert!(text.starts_with(expected_start), "{text}");
        // Warnings come before notes.
        let warning = text.find("  Warning: ").unwrap();
        let note = text.find("  Note: ").unwrap();
        assert!(warning < note, "{text}");
    }

    #[test]
    fn numbers_are_trimmed() {
        assert_eq!(number(79.016, 2), "79.02");
        assert_eq!(number(80.0, 2), "80");
        assert_eq!(number(-0.0001, 2), "0");
        assert_eq!(mm(Mm::new(110.5)), "110.5 mm");
        assert_eq!(size(Size::new(99.8205, 86.5611)), "99.82 x 86.56 mm");
        assert_eq!(
            capitalised("cylinder 88 mm across"),
            "Cylinder 88 mm across"
        );
    }

    #[test]
    fn problems_are_listed_first() {
        let notices = [
            Notice::note("a", "worth knowing"),
            Notice::problem("b", "does not fit"),
            Notice::warning("c", "look at this"),
        ];
        assert_eq!(
            notices_text(&notices),
            "  PROBLEM: does not fit\n  Warning: look at this\n  Note: worth knowing\n"
        );
    }
}
