//! What follows from a draft: the interface's `JobReport`, key for key.

use serde::Serialize;

use ember_core::error::Problem;
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Job, Operation};
use ember_core::machine::RotaryMode;
use ember_core::object::ObjectShape;
use ember_core::safety::DoNotLaser;
use ember_core::settings::LaserSettings;
use ember_core::tone::ToneCurve;

use crate::draft::Point;

/// What a warning is about, for the interface to place and style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    /// The material is on the do-not-laser list.
    DoNotLaser,
    /// The picture's colour profile is not sRGB.
    ColorProfile,
    /// The design goes far round the object.
    Wrap,
    /// The design runs into the handle.
    Handle,
    /// Focus drifts across the design.
    Focus,
    /// The design is close to the edge of the bed.
    Margin,
    /// The object may not clear the laser.
    Fit,
    /// Something about the machine is not confirmed.
    Unconfirmed,
    /// Parts are too fine for the laser to hold.
    MinFeature,
    /// A layer's settings are not proven, or not known.
    Settings,
    /// Anything else worth knowing.
    Note,
}

/// Something the owner should know that stops nothing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Warning {
    /// What it is about.
    pub code: WarningCode,
    /// The field of the draft it concerns, if any.
    pub field: Option<String>,
    /// What to know, in a sentence or two.
    pub text: String,
}

impl Warning {
    /// A warning about `field`.
    pub fn new(code: WarningCode, field: Option<&str>, text: impl Into<String>) -> Self {
        Self {
            code,
            field: field.map(str::to_owned),
            text: text.into(),
        }
    }
}

/// A layer's colour in the SVG, which is its layer in the control software.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayerColor {
    /// Its name, such as `red`.
    pub name: String,
    /// Its value, such as `#ff0000`.
    pub value: String,
}

/// A layer's line interval.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct IntervalReport {
    /// Whole lines per cm.
    pub lines_per_cm: u32,
    /// The same, as the distance between lines.
    pub mm: f64,
    /// Whether it was chosen for the owner (from the logbook or the spot)
    /// rather than by them.
    pub automatic: bool,
}

/// How far a layer's settings have got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsState {
    /// None is known.
    Empty,
    /// Some are known.
    Incomplete,
    /// All are known, and not all are proven.
    Untested,
    /// All come from the logbook.
    Proven,
}

impl SettingsState {
    /// How far `settings` have got.
    pub fn of(settings: &LaserSettings) -> Self {
        if settings.is_proven() {
            SettingsState::Proven
        } else if settings.is_complete() {
            SettingsState::Untested
        } else if *settings == LaserSettings::empty() {
            SettingsState::Empty
        } else {
            SettingsState::Incomplete
        }
    }
}

/// One layer of the job, as resolved.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayerReport {
    /// Its name.
    pub name: String,
    /// What the laser does.
    pub operation: Operation,
    /// A vector layer's colour.
    pub color: Option<LayerColor>,
    /// Its line interval, where it has one.
    pub line_interval: Option<IntervalReport>,
    /// The pixel grid of a raster layer.
    pub grid_px: Option<PixelSize>,
    /// The size a raster layer engraves at, once snapped to its grid.
    pub engraved_size_mm: Option<Size>,
    /// Power, speed and passes, each with where it came from.
    pub settings: LaserSettings,
    /// How far they have got.
    pub settings_state: SettingsState,
    /// The tone curve a raster layer is corrected by.
    pub tone_curve: Option<ToneCurve>,
    /// The logbook entry its settings start from.
    pub logbook_entry: Option<String>,
}

/// The module in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleReport {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Whether the engine chose it.
    pub automatic: bool,
}

/// A diameter with the circumference it makes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Girth {
    /// Across.
    pub diameter_mm: f64,
    /// Round.
    pub circumference_mm: f64,
}

impl Girth {
    /// The girth of a diameter.
    pub fn of(diameter_mm: f64) -> Self {
        Self {
            diameter_mm,
            circumference_mm: diameter_mm * std::f64::consts::PI,
        }
    }
}

/// Whether the object clears the laser module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FitState {
    /// It does.
    Fits,
    /// It does not.
    DoesNotFit,
    /// Not enough has been measured to say.
    NotMeasured,
}

/// The fit check.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FitReport {
    /// The answer.
    pub state: FitState,
    /// The answer in words.
    pub text: String,
    /// What has to be measured before it can answer.
    pub missing: Vec<String>,
    /// The base plate position that gives room, counted from 1.
    pub recommended_base_plate_position: Option<u32>,
}

/// One section of the object's outline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ProfilePoint {
    /// Down from the top edge.
    pub z_mm: f64,
    /// The radius there.
    pub radius_mm: f64,
}

/// The edges of the design at one height, in degrees round from the front.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DesignRow {
    /// Down from the top edge.
    pub z_mm: f64,
    /// Where it begins.
    pub start_deg: f64,
    /// Where it ends.
    pub end_deg: f64,
}

/// Where the handle is, in degrees round from the front.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HandleSpan {
    /// Where it begins.
    pub start_deg: f64,
    /// Where it ends.
    pub end_deg: f64,
}

/// What the 3D view draws.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    /// The object's outline from its top edge down.
    pub profile: Vec<ProfilePoint>,
    /// The design's edges at a few heights.
    pub design: Vec<DesignRow>,
    /// The handle.
    pub handle: Option<HandleSpan>,
    /// The colour of the untouched material.
    pub untouched_rgb: [u8; 3],
}

/// Margins of a design on the bed; negative is over the edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BedMargins {
    /// To the left edge.
    pub left: f64,
    /// To the top edge.
    pub top: f64,
    /// To the right edge.
    pub right: f64,
    /// To the bottom edge.
    pub bottom: f64,
}

/// How far round the design goes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WrapShare {
    /// Of the way round, in per cent.
    pub percent: f64,
    /// In degrees.
    pub deg: f64,
    /// The most that is wanted.
    pub max_percent: f64,
    /// Whether it goes further.
    pub over: bool,
}

/// The handle, and the room between it and the design.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HandleClearance {
    /// How far round it takes up.
    pub width_deg: f64,
    /// The least room between it and the design; negative overlaps.
    pub clear_deg: f64,
    /// Whether there is room.
    pub clear: bool,
}

/// One rotary mode, as the advisor sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModeChoice {
    /// The mode.
    pub mode: RotaryMode,
    /// Whether it takes the object.
    pub fits: bool,
    /// Whether version 1 builds its geometry.
    pub built: bool,
    /// Why.
    pub text: String,
}

/// The advisor's answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AdvisorReport {
    /// The mode it recommends.
    pub recommended: Option<RotaryMode>,
    /// Every mode of the rotary.
    pub modes: Vec<ModeChoice>,
}

/// How a taper's rows are scaled in the chuck.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ChuckScale {
    /// The diameter at which the canvas is true.
    pub reference_diameter_mm: f64,
    /// The least scale of a row.
    pub scale_min: f64,
    /// The greatest.
    pub scale_max: f64,
}

/// How a taper sits on the rollers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RollerTilt {
    /// How far its surface stands from level.
    pub tilt_deg: f64,
    /// How much higher one end stands.
    pub height_difference_mm: f64,
}

/// What a taper does to the job.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TaperReport {
    /// The half angle of the cone.
    pub half_angle_deg: f64,
    /// In the chuck.
    pub chuck: Option<ChuckScale>,
    /// On the rollers.
    pub roller: Option<RollerTilt>,
    /// How far focus drifts across the design.
    pub focus_error_mm: f64,
    /// The most that is wanted, if a limit is set.
    pub focus_limit_mm: Option<f64>,
    /// Whether it drifts further.
    pub focus_over: bool,
}

/// The geometry of a job.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GeometryReport {
    /// On the bed.
    Flat(FlatGeometry),
    /// On the rotary.
    Round(Box<RoundGeometry>),
}

/// The tag every geometry carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeTag {
    /// On the bed.
    Flat,
    /// A cylinder.
    Cylinder,
    /// A tapered tumbler.
    Tapered,
}

/// A design on the bed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatGeometry {
    /// Always `flat`.
    pub shape: ShapeTag,
    /// The bed.
    pub working_area_mm: Size,
    /// The design's top-left corner.
    pub position_mm: Point,
    /// Its margins.
    pub margins_mm: BedMargins,
    /// Whether it lies within the working area.
    pub inside: bool,
}

/// A design on a round object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RoundGeometry {
    /// A cylinder or a tapered tumbler.
    pub shape: ShapeTag,
    /// The object in diameters.
    pub object: ObjectShape,
    /// At the top.
    pub top: Girth,
    /// At the bottom.
    pub bottom: Girth,
    /// How far round the design goes.
    pub wrap: WrapShare,
    /// The handle.
    pub handle: Option<HandleClearance>,
    /// The advisor's answer.
    pub advisor: AdvisorReport,
    /// The mode in use.
    pub mode: Option<RotaryMode>,
    /// What a taper does.
    pub taper: Option<TaperReport>,
    /// The fit check.
    pub fit: FitReport,
    /// What the 3D view draws.
    pub scene: Scene,
}

/// Everything that follows from a draft.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobReport {
    /// Whether the job can be exported as it stands.
    pub ready: bool,
    /// What stands in the way, by field of the draft.
    pub problems: Vec<Problem>,
    /// What to know.
    pub warnings: Vec<Warning>,
    /// The entries of the do-not-laser list the material's name matches.
    pub do_not_laser: Vec<&'static DoNotLaser>,
    /// Whether a photo is inverted for this material.
    pub inverts_photo: bool,
    /// The module in use.
    pub module: Option<ModuleReport>,
    /// The design's size on the object's surface.
    pub design_size_mm: Option<Size>,
    /// The layers.
    pub layers: Vec<LayerReport>,
    /// The geometry.
    pub geometry: Option<GeometryReport>,
    /// The job, once the draft is complete enough to be one.
    pub job: Option<Job>,
}

/// One layer of a trace, counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayerCount {
    /// Its name.
    pub name: String,
    /// How many paths it has.
    pub paths: usize,
    /// How many nodes: the ends of its segments.
    pub nodes: usize,
}

/// What a trace finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// Ink thinner than the laser holds.
    ThinStroke,
    /// A gap narrower than the laser keeps open.
    NarrowGap,
}

/// Something in a trace thinner than the laser holds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FindingReport {
    /// What it is.
    pub kind: FindingKind,
    /// Where, on the design page.
    pub at_mm: crate::draft::Rect,
    /// How wide the thinnest part of it is.
    pub width_mm: f64,
}

/// What a trace came to (`trace_inspect`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraceReport {
    /// Each layer.
    pub layers: Vec<LayerCount>,
    /// Paths in all.
    pub paths: usize,
    /// Nodes in all.
    pub nodes: usize,
    /// The thinnest stroke or gap the laser holds on this job.
    pub min_feature_mm: f64,
    /// What is thinner than that.
    pub findings: Vec<FindingReport>,
}
