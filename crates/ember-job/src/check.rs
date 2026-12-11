//! What follows from a draft (`job_check`): what stands in the way, what to
//! know, the layers with their settings and grids, and the geometry.
//!
//! The answers come from the engine: `Job::validate` and the do-not-laser
//! list from `ember-core`, placement, wrap, handle, taper and focus from
//! `ember-geom`, the rotary mode from its advisor, settings from the
//! logbook. Checking is not failing: a draft that cannot be exported yet is
//! reported with its problems, by field, and nothing is refused.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problem, Result};
use ember_core::geometry::Size;
use ember_core::id::{MaterialId, ModuleId};
use ember_core::job::{Job, JobLayer, Operation, SourceKind};
use ember_core::machine::{LaserModule, MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::settings::{LaserSettings, Setting};
use ember_core::units::{LineInterval, Mm};
use ember_geom::advisor::{Held, Verdict, advise};
use ember_geom::flat::{FlatPosition, FlatSetup};
use ember_geom::notice::{Notice, Severity};
use ember_geom::rotary::{RotaryPlan, RotarySetup};
use ember_geom::turn::{Side, Turn};
use ember_geom::wrap::HandleZone;
use ember_sim::logbook::{LogbookEntry, LogbookKey};
use ember_sim::preview::Appearance;

use crate::art::{self, Opened};
use crate::draft::{Draft, FitSide, Invert, Measured, ObjectChoice, Point, TextMode};
use crate::report::*;

/// The limits and measurements the owner keeps in the app's preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Warn when a design goes further round an object than this.
    pub max_wrap_percent: f64,
    /// Warn when focus drifts more than this across a design; `None` sets
    /// no limit.
    pub max_focus_error_mm: Option<f64>,
    /// What the fit check needs and the machine profile does not hold.
    pub fit: FitMeasurements,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_wrap_percent: ember_geom::wrap::DEFAULT_MAX_WRAP_PERCENT,
            max_focus_error_mm: None,
            fit: FitMeasurements::default(),
        }
    }
}

/// What the fit check needs (brief section 10, questions 1 and 2). `None`
/// is not measured.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitMeasurements {
    /// The riser's base plate position in use, counted from 1.
    pub base_plate_position: Option<u32>,
    /// The clearance measured at each position, in order: from the base
    /// plate up to the bottom of the laser module.
    pub clearance_mm: Vec<Option<f64>>,
    /// How high the top of an object resting on the rollers is, less its
    /// diameter: where it rests.
    pub roller_stack_height_mm: Option<f64>,
    /// How high the chuck's axis is above the base plate.
    pub chuck_stack_height_mm: Option<f64>,
}

/// What a draft is checked against.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// The machine.
    pub profile: &'a MachineProfile,
    /// The picture the draft names, if it has been opened.
    pub picture: Option<&'a Opened>,
    /// Every entry of the logbook.
    pub logbook: &'a [LogbookEntry],
    /// The owner's limits and measurements.
    pub limits: &'a Limits,
    /// The fonts installed on this computer, for a job set in one.
    pub fonts: &'a dyn crate::fonts::InstalledFonts,
}

/// A number as a person reads it: at most two decimals, no trailing zeros.
pub(crate) fn plain(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

struct Found {
    problems: Vec<Problem>,
    warnings: Vec<Warning>,
}

impl Found {
    fn problem(&mut self, field: &str, message: impl Into<String>) {
        self.problems.push(Problem {
            field: field.to_owned(),
            message: message.into(),
        });
    }

    fn warn(&mut self, code: WarningCode, field: Option<&str>, text: impl Into<String>) {
        self.warnings.push(Warning::new(code, field, text));
    }

    fn has_problem_under(&self, prefix: &str) -> bool {
        self.problems.iter().any(|p| p.field.starts_with(prefix))
    }
}

/// The object in diameters, from what was measured.
pub fn shape_of(object: &ObjectChoice) -> ObjectShape {
    let across = |measured: Measured, value: f64| match measured {
        Measured::Diameter => Mm::new(value),
        Measured::Circumference => Mm::new(value / std::f64::consts::PI),
    };
    match *object {
        ObjectChoice::Flat => ObjectShape::Flat,
        ObjectChoice::Cylinder { measured, value_mm } => ObjectShape::Cylinder {
            diameter_mm: across(measured, value_mm),
        },
        ObjectChoice::Tapered {
            measured,
            top_mm,
            bottom_mm,
            height_mm,
        } => ObjectShape::Tapered {
            top_diameter_mm: across(measured, top_mm),
            bottom_diameter_mm: across(measured, bottom_mm),
            height_mm: Mm::new(height_mm),
        },
    }
}

/// The width over the height of a draft's artwork, or `None` when there is
/// none to measure yet. `item` is a name of a batch.
pub fn artwork_aspect(
    draft: &Draft,
    picture: Option<&Opened>,
    fonts: &dyn crate::fonts::InstalledFonts,
    item: Option<usize>,
) -> Result<Option<f64>> {
    match draft.source {
        SourceKind::Text => match &draft.text {
            Some(text) => art::text_aspect(text, fonts, item),
            None => Ok(None),
        },
        SourceKind::Photo => Ok(match (picture, &draft.photo) {
            (Some(opened), Some(photo)) => Some(art::photo_aspect(photo, &opened.picture)),
            _ => None,
        }),
        SourceKind::ClipArt | SourceKind::Drawing => match (picture, &draft.trace) {
            (Some(opened), Some(trace)) => art::trace_aspect(trace, &opened.picture).map(Some),
            _ => Ok(None),
        },
    }
}

/// The design's size from the side given and the artwork's shape.
pub fn design_size(draft: &Draft, aspect: f64) -> Size {
    match draft.size.fit {
        FitSide::Width => Size::new(draft.size.mm, draft.size.mm / aspect),
        FitSide::Height => Size::new(draft.size.mm * aspect, draft.size.mm),
    }
}

/// The module a draft uses: the one named, else the first that marks its
/// material, else (with no material yet) the machine's first.
pub fn module_for<'p>(draft: &Draft, profile: &'p MachineProfile) -> Option<&'p LaserModule> {
    match &draft.module {
        Some(id) => profile.modules.iter().find(|m| m.id.as_str() == id),
        None => match &draft.material {
            Some(material) => profile
                .modules
                .iter()
                .find(|m| material.lasers.contains(&m.kind)),
            None => profile.modules.first(),
        },
    }
}

/// The logbook's entry for a material, a module and an operation.
pub fn entry_for<'l>(
    logbook: &'l [LogbookEntry],
    material: &MaterialId,
    module: &ModuleId,
    operation: Operation,
) -> Option<&'l LogbookEntry> {
    logbook.iter().find(|entry| {
        entry.key()
            == LogbookKey {
                material: material.clone(),
                module: module.clone(),
                operation,
            }
    })
}

/// How a material looks untouched and fully marked.
pub fn appearance_of(draft: &Draft, logbook: Option<&LogbookEntry>) -> Appearance {
    if let Some(appearance) = logbook.and_then(|entry| entry.appearance) {
        return appearance;
    }
    match &draft.material {
        Some(material) => Appearance::of(material),
        None => Appearance::of_burn_result(ember_core::material::BurnResult::Dark),
    }
}

/// Everything that follows from `draft`.
pub fn check(draft: &Draft, inputs: &Inputs<'_>) -> JobReport {
    check_planned(draft, inputs).0
}

/// Everything that follows from `draft`, with the plan `ember-geom` made
/// for a job on the rotary: the warp the export draws through.
pub fn check_planned(draft: &Draft, inputs: &Inputs<'_>) -> (JobReport, Option<RotaryPlan>) {
    let profile = inputs.profile;
    let mut found = Found {
        problems: Vec::new(),
        warnings: Vec::new(),
    };
    let name = draft.name.trim();
    if name.is_empty() {
        found.problem("name", "give the job a name: the files are named for it");
    } else if name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        found.problem("name", "a file name cannot hold any of / \\ : * ? \" < > |");
    }

    // The artwork.
    let opened = inputs.picture;
    if draft.source != SourceKind::Text && opened.is_none() {
        found.problem("picture", "choose a picture");
    }
    let workspace_present = match draft.source {
        SourceKind::Photo => draft.photo.is_some(),
        SourceKind::ClipArt | SourceKind::Drawing => draft.trace.is_some(),
        SourceKind::Text => draft.text.is_some(),
    };
    if !workspace_present {
        found.problem(
            "source",
            format!("a {} job needs its adjustments", draft.source),
        );
    }
    if let (SourceKind::Text, Some(text)) = (draft.source, &draft.text) {
        match text.mode {
            TextMode::Batch => {
                if text.names.iter().all(|n| n.trim().is_empty()) {
                    found.problem("text.names", "add at least one name");
                }
                if text.sheet_columns < 1 {
                    found.problem("text.sheet_columns", "must be 1 or more");
                }
            }
            TextMode::Monogram => {
                let letters = text
                    .text
                    .trim()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .count();
                if !(2..=3).contains(&letters) {
                    found.problem("text.text", "a monogram has two or three letters");
                }
            }
            TextMode::Single => {
                if text.text.trim().is_empty() {
                    found.problem("text.text", "type the text to engrave");
                }
            }
        }
        if let Err(error) = art::font_of(text, inputs.fonts) {
            found.problem("text.font", crate::fonts::problem_of(error));
        }
    }
    if let (SourceKind::Text, Some(text), false) = (
        draft.source,
        &draft.text,
        matches!(draft.object, ObjectChoice::Flat),
    ) && text.mode == TextMode::Batch
        && text.batch_output == crate::draft::BatchOutput::Sheet
    {
        found.problem(
            "text.batch_output",
            "a sheet of names is for flat work: on a round object each name is a file of its own",
        );
    }
    if let (SourceKind::Photo, Some(photo)) = (draft.source, &draft.photo)
        && let Some(subject) = &photo.subject
    {
        match subject.mask() {
            Err(error) => {
                for problem in error.problems() {
                    found.problem(&problem.field, problem.message.clone());
                }
            }
            Ok(_) if crate::subject::is_empty(photo) => found.problem(
                "photo.subject",
                "no subject was found in the picture, so nothing of it would be engraved:                  draw a box round the subject, brush over it to keep it, or use the whole                  picture",
            ),
            Ok(_) => {}
        }
    }
    if let Some(opened) = opened {
        for note in &opened.notes {
            found.warn(WarningCode::ColorProfile, Some("picture"), note.clone());
        }
    }

    // The material and the module.
    let material = draft.material.as_ref();
    let do_not_laser = material.map_or_else(Vec::new, |m| ember_core::safety::check(&m.name));
    match material {
        None => found.problem("material", "choose a material"),
        Some(material) => {
            if let Err(error) = material.validate() {
                for problem in error.problems() {
                    found.problem(
                        &format!("material.{}", problem.field),
                        problem.message.clone(),
                    );
                }
            }
            for entry in &do_not_laser {
                found.warn(
                    WarningCode::DoNotLaser,
                    Some("material"),
                    format!(
                        "{} is on the do-not-laser list ({}): {}",
                        material.name, entry.name, entry.danger
                    ),
                );
            }
        }
    }
    let module = module_for(draft, profile);
    match (&draft.module, module, material) {
        (Some(id), None, _) => {
            found.problem(
                "module",
                format!("{id} is not a module of {}", profile.name),
            );
        }
        (None, None, Some(material)) => found.problem(
            "module",
            format!(
                "{} has no module that marks {}",
                profile.name, material.name
            ),
        ),
        (_, Some(module), Some(material)) if !material.lasers.contains(&module.kind) => {
            let kinds: Vec<String> = material.lasers.iter().map(ToString::to_string).collect();
            found.problem(
                "module",
                format!(
                    "the laser of {} is {}, and {} is marked by: {}",
                    module.id,
                    module.kind,
                    material.name,
                    kinds.join(", ")
                ),
            );
        }
        _ => {}
    }
    if let Some(module) = module
        && module.spot_orientation == ember_core::machine::SpotOrientation::Unconfirmed
        && module.spot_mm.long != module.spot_mm.short
    {
        found.warn(
            WarningCode::Unconfirmed,
            Some("module"),
            format!(
                "Which way the spot of {} lies is not confirmed, so it is taken as {} mm both \
                 ways.",
                module.name,
                plain(module.spot_mm.long.get())
            ),
        );
    }

    // The size of the design.
    let aspect = match artwork_aspect(draft, opened, inputs.fonts, None) {
        Ok(aspect) => aspect.filter(|a| positive(*a)),
        Err(error) => {
            let field = match draft.source {
                SourceKind::Text => "text",
                SourceKind::Photo => "photo",
                _ => "trace",
            };
            for problem in error.problems() {
                let at = if problem.field.is_empty() {
                    field.to_owned()
                } else {
                    format!("{field}.{}", problem.field)
                };
                found.problem(&at, problem.message.clone());
            }
            if error.problems().is_empty() {
                found.problem(field, error.to_string());
            }
            None
        }
    };
    if !positive(draft.size.mm) {
        found.problem("size.mm", "must be greater than zero");
    }
    let design = aspect
        .filter(|_| positive(draft.size.mm))
        .map(|aspect| design_size(draft, aspect));

    // The object.
    match draft.object {
        ObjectChoice::Flat => {}
        ObjectChoice::Cylinder { value_mm, .. } => {
            if !positive(value_mm) {
                found.problem("object.value_mm", "must be greater than zero");
            }
        }
        ObjectChoice::Tapered {
            top_mm,
            bottom_mm,
            height_mm,
            ..
        } => {
            for (field, value) in [
                ("object.top_mm", top_mm),
                ("object.bottom_mm", bottom_mm),
                ("object.height_mm", height_mm),
            ] {
                if !positive(value) {
                    found.problem(field, "must be greater than zero");
                }
            }
        }
    }
    let shape = shape_of(&draft.object);
    let appearance = appearance_of(draft, None);
    let mut plan: Option<RotaryPlan> = None;
    let geometry = if shape == ObjectShape::Flat {
        if draft.rotary_mode.is_some() {
            found.problem("rotary_mode", "must be absent for a flat object");
        }
        Some(GeometryReport::Flat(flat_geometry(
            draft, profile, design, &mut found,
        )))
    } else if found.has_problem_under("object.") {
        None
    } else {
        round_geometry(
            draft, inputs, shape, design, appearance, &mut found, &mut plan,
        )
        .map(|round| GeometryReport::Round(Box::new(round)))
    };

    // The layers.
    let inverts_photo = match draft.photo.as_ref().map(|p| p.invert) {
        Some(Invert::Yes) => true,
        Some(Invert::No) => false,
        _ => material.is_some_and(|m| m.burn_result.inverts_photo()),
    };
    let layers = layers(draft, inputs, module, design, &mut found);
    for layer in &layers {
        let how = match layer.settings_state {
            SettingsState::Proven => continue,
            SettingsState::Untested => {
                "has settings that are not proven in the logbook: test them on scrap first"
            }
            _ => {
                "has no settings yet, and none are suggested: burn a calibration card on scrap to \
                 find them"
            }
        };
        found.warn(
            WarningCode::Settings,
            Some(&format!("layers.{}", layer.name)),
            format!("{} {how}.", layer.name),
        );
    }

    // The job itself, once the draft is complete: held to ember-core's own
    // rules as a last word.
    let rotary_mode = match &geometry {
        Some(GeometryReport::Round(round)) => round.mode,
        _ => None,
    };
    let mut job = None;
    if found.problems.is_empty()
        && let (Some(material), Some(module), Some(design)) = (material, module, design)
    {
        let candidate = Job {
            name: name.to_owned(),
            source: draft.source,
            material: material.clone(),
            module: module.id.clone(),
            object: shape,
            rotary_mode,
            design_size_mm: design,
            layers: layers
                .iter()
                .map(|layer| {
                    let mut job_layer = JobLayer::new(
                        layer.name.clone(),
                        layer.operation,
                        layer
                            .line_interval
                            .and_then(|i| LineInterval::offered(i.lines_per_cm).ok()),
                    );
                    job_layer.settings = layer.settings.clone();
                    job_layer.tone_curve = layer.tone_curve.clone();
                    job_layer
                })
                .collect(),
        };
        match candidate.validate(profile) {
            Ok(()) => job = Some(candidate),
            Err(error) => {
                for problem in error.problems() {
                    found.problem(&problem.field, problem.message.clone());
                }
                if error.problems().is_empty() {
                    found.problem("", error.to_string());
                }
            }
        }
    }

    let report = JobReport {
        ready: found.problems.is_empty() && job.is_some(),
        problems: found.problems,
        warnings: found.warnings,
        do_not_laser,
        inverts_photo,
        module: module.map(|m| ModuleReport {
            id: m.id.to_string(),
            name: m.name.clone(),
            automatic: draft.module.is_none(),
        }),
        design_size_mm: design,
        layers,
        geometry,
        job,
    };
    (report, plan)
}

/// Adds `notices` from ember-geom: a problem stops the job, a warning and a
/// note are told.
fn take_notices(notices: &[Notice], found: &mut Found, field_of: impl Fn(&str) -> &'static str) {
    for notice in notices {
        let field = field_of(notice.code);
        let code = match notice.code {
            "wrap_over_limit" | "wraps_onto_itself" => WarningCode::Wrap,
            "handle_overlap" => WarningCode::Handle,
            "focus_exceeds" | "not_level" | "tilt_is_least" => WarningCode::Focus,
            "inside_the_margin" | "off_the_bed" | "longer_than_the_bed" => WarningCode::Margin,
            "working_area_unconfirmed" | "canvas_axis_inferred" => WarningCode::Unconfirmed,
            "falls_between_rollers" | "diameter_out_of_range" | "mode_not_offered" => {
                WarningCode::Fit
            }
            _ => WarningCode::Note,
        };
        match notice.severity {
            Severity::Problem => found.problem(field, lower_first(&notice.message)),
            Severity::Warning | Severity::Note => {
                found.warn(code, Some(field), notice.message.clone())
            }
        }
    }
}

/// A sentence made a problem's message: no capital to begin, no full stop
/// to end.
fn lower_first(text: &str) -> String {
    let text = text.trim().trim_end_matches('.');
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if chars.clone().next().is_some_and(char::is_lowercase) => {
            first.to_lowercase().chain(chars).collect()
        }
        _ => text.to_owned(),
    }
}

fn flat_geometry(
    draft: &Draft,
    profile: &MachineProfile,
    design: Option<Size>,
    found: &mut Found,
) -> FlatGeometry {
    let area = profile.working_area_mm;
    let size = design.unwrap_or(Size::new(0.0, 0.0));
    let position = match draft.flat.position_mm {
        Some(point) => FlatPosition::At {
            x_mm: Mm::new(point.x),
            y_mm: Mm::new(point.y),
        },
        None => FlatPosition::Centred,
    };
    let (x, y) = match position {
        FlatPosition::At { x_mm, y_mm } => (x_mm.get(), y_mm.get()),
        FlatPosition::Centred => (
            (area.width.get() - size.width.get()) / 2.0,
            (area.height.get() - size.height.get()) / 2.0,
        ),
    };
    let margins = BedMargins {
        left: x,
        top: y,
        right: area.width.get() - x - size.width.get(),
        bottom: area.height.get() - y - size.height.get(),
    };
    if let Some(design) = design {
        let setup = FlatSetup {
            design_size_mm: design,
            position,
            margin_mm: Mm::new(ember_geom::fit::DEFAULT_MARGIN_MM),
        };
        match setup.check(profile) {
            Ok(report) => take_notices(&report.notices, found, |code| match code {
                "off_the_bed" if design.width > area.width || design.height > area.height => {
                    "size.mm"
                }
                "off_the_bed" | "inside_the_margin" => "flat.position_mm",
                _ => "",
            }),
            Err(error) => {
                for problem in error.problems() {
                    found.problem(&format!("flat.{}", problem.field), problem.message.clone());
                }
            }
        }
    }
    FlatGeometry {
        shape: ShapeTag::Flat,
        working_area_mm: area,
        position_mm: Point { x, y },
        margins_mm: margins,
        inside: [margins.left, margins.top, margins.right, margins.bottom]
            .iter()
            .all(|m| *m >= -1e-9),
    }
}

/// The diameters of a round object at its top and bottom, and its height
/// (a cylinder's is what the design needs, and a little more).
fn ends(shape: &ObjectShape, from_top: f64, design_height: f64) -> (f64, f64, f64) {
    match *shape {
        ObjectShape::Cylinder { diameter_mm } => {
            let length = from_top + design_height + from_top.max(0.35 * design_height).max(10.0);
            (diameter_mm.get(), diameter_mm.get(), length)
        }
        ObjectShape::Tapered {
            top_diameter_mm,
            bottom_diameter_mm,
            height_mm,
        } => (
            top_diameter_mm.get(),
            bottom_diameter_mm.get(),
            height_mm.get(),
        ),
        ObjectShape::Flat => (0.0, 0.0, 0.0),
    }
}

#[allow(clippy::too_many_lines)]
fn round_geometry(
    draft: &Draft,
    inputs: &Inputs<'_>,
    shape: ObjectShape,
    design: Option<Size>,
    appearance: Appearance,
    found: &mut Found,
    plan_out: &mut Option<RotaryPlan>,
) -> Option<RoundGeometry> {
    let profile = inputs.profile;
    let limits = inputs.limits;
    let tapered = matches!(shape, ObjectShape::Tapered { .. });
    let from_top = draft.round.from_top_mm;
    if !(from_top.is_finite() && from_top >= 0.0) {
        found.problem("round.from_top_mm", "must be zero or greater");
    }
    let from_top = from_top.max(0.0);
    let (width, height) = design.map_or((0.0, 0.0), |d| (d.width.get(), d.height.get()));
    let (top, bottom, length) = ends(&shape, from_top, height);
    let diameter_at = |z: f64| top + (bottom - top) * z / length.max(f64::MIN_POSITIVE);

    // The advisor: which modes take the object.
    let has_handle = draft.round.handle_width_mm.is_some();
    let advice = advise(profile, &Held::Shape(shape), has_handle).ok();
    let built = |mode: RotaryMode| matches!(mode, RotaryMode::Roller | RotaryMode::Chuck);
    let modes: Vec<ModeChoice> = advice
        .as_ref()
        .map(|advice| {
            advice
                .modes
                .iter()
                .map(|m| ModeChoice {
                    mode: m.mode,
                    fits: m.verdict != Verdict::No,
                    built: built(m.mode),
                    text: m.reason.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let recommended = advice.as_ref().and_then(|a| a.recommended);
    let mode = draft.rotary_mode.or(recommended);
    match (&profile.rotary, draft.rotary_mode) {
        (None, _) => found.problem("rotary_mode", format!("{} has no rotary", profile.name)),
        (Some(rotary), Some(chosen)) => match modes.iter().find(|m| m.mode == chosen) {
            None => found.problem(
                "rotary_mode",
                format!("{} has no {chosen} mode", rotary.name),
            ),
            Some(m) if !m.built => {
                found.problem(
                    "rotary_mode",
                    format!("{chosen} mode is not built in version 1"),
                );
            }
            Some(m) if !m.fits => found.problem("rotary_mode", lower_first(&m.text)),
            Some(_) => {}
        },
        (Some(rotary), None) if mode.is_none() => found.problem(
            "rotary_mode",
            format!(
                "no mode of {} takes an object of {} to {} mm",
                rotary.name,
                plain(top.min(bottom)),
                plain(top.max(bottom))
            ),
        ),
        _ => {}
    }

    // The plan, from ember-geom: wrap, handle, taper, focus.
    let mut plan = None;
    if let (Some(design), Some(mode)) = (design, mode.filter(|m| built(*m))) {
        let mut setup = RotarySetup::new(shape, mode, design, Turn::for_top_toward(Side::Right));
        if tapered {
            setup.offset_from_top_mm = Some(Mm::new(from_top));
        }
        setup.max_wrap_percent = limits.max_wrap_percent;
        if let Some(handle) = draft.round.handle_width_mm {
            match HandleZone::new(draft.round.center_deg, Mm::new(handle)) {
                Ok(zone) => setup.handle = Some(zone),
                Err(error) => {
                    for problem in error.problems() {
                        found.problem("round.handle_width_mm", problem.message.clone());
                    }
                }
            }
        }
        let kind = inputs
            .profile
            .modules
            .iter()
            .find(|m| Some(m.id.as_str()) == draft.module.as_deref())
            .or_else(|| module_for(draft, profile))
            .map_or(ember_core::machine::LaserKind::BlueDiode, |m| m.kind);
        match setup.plan(profile, kind) {
            Ok(made) => {
                take_notices(&made.report().notices, found, |code| match code {
                    "wraps_onto_itself" | "wrap_over_limit" | "focus_exceeds" => "size.mm",
                    "handle_overlap" => "round.center_deg",
                    "off_the_taper" => "round.from_top_mm",
                    "diameter_out_of_range" | "mode_not_offered" | "no_rotary" => "rotary_mode",
                    _ => "",
                });
                plan = Some(made);
            }
            Err(error) => {
                for problem in error.problems() {
                    let field = match problem.field.as_str() {
                        "offset_from_top_mm" => "round.from_top_mm".to_owned(),
                        "design_size_mm.height" | "design_size_mm.width" => "size.mm".to_owned(),
                        other if other.starts_with("handle") => "round.handle_width_mm".to_owned(),
                        other => format!("object.{other}"),
                    };
                    found.problem(&field, problem.message.clone());
                }
                if error.problems().is_empty() {
                    found.problem("rotary_mode", error.to_string());
                }
            }
        }
    }

    let report = plan.as_ref().map(RotaryPlan::report);
    let narrowest = diameter_at(from_top)
        .min(diameter_at(from_top + height))
        .max(1e-6);
    let wrap = match report {
        Some(report) => WrapShare {
            percent: report.wrap.most.percent,
            deg: report.wrap.most.degrees,
            max_percent: limits.max_wrap_percent,
            over: report.wrap.over_limit,
        },
        None => {
            let share = width / (std::f64::consts::PI * narrowest);
            WrapShare {
                percent: share * 100.0,
                deg: share * 360.0,
                max_percent: limits.max_wrap_percent,
                over: share * 100.0 > limits.max_wrap_percent,
            }
        }
    };
    let handle = draft
        .round
        .handle_width_mm
        .filter(|w| positive(*w))
        .map(|w| {
            let width_deg = w / (std::f64::consts::PI * narrowest) * 360.0;
            let centre = draft.round.center_deg.rem_euclid(360.0);
            let clear = centre.min(360.0 - centre) - width_deg / 2.0 - wrap.deg / 2.0;
            HandleClearance {
                width_deg,
                clear_deg: clear,
                clear: report
                    .and_then(|r| r.handle.as_ref())
                    .map_or(clear >= 0.0, |h| h.clear),
            }
        });

    let taper = report.filter(|_| tapered).map(|report| {
        let limit = limits.max_focus_error_mm;
        let error = report.focus.error_mm.get();
        let rows = [
            report.rows.top.scale,
            report.rows.middle.scale,
            report.rows.bottom.scale,
        ];
        let over = limit.is_some_and(|limit| error > limit);
        if over {
            found.warn(
                WarningCode::Focus,
                Some("size.mm"),
                format!(
                    "Focus drifts {} mm across the height of the design, more than the {} mm set \
                     as the most.",
                    plain(error),
                    plain(limit.unwrap_or(0.0))
                ),
            );
        }
        TaperReport {
            half_angle_deg: report.shape.half_angle_deg,
            chuck: (report.mode == RotaryMode::Chuck).then(|| ChuckScale {
                reference_diameter_mm: report.reference.diameter_mm.get(),
                scale_min: rows.iter().copied().fold(f64::INFINITY, f64::min),
                scale_max: rows.iter().copied().fold(0.0, f64::max),
            }),
            roller: (report.mode == RotaryMode::Roller).then(|| RollerTilt {
                tilt_deg: report.tilt.surface_tilt_deg,
                height_difference_mm: (top - bottom).abs(),
            }),
            focus_error_mm: error,
            focus_limit_mm: limit,
            focus_over: over,
        }
    });

    let fit = fit_report(mode, top.max(bottom), &limits.fit);
    if fit.state == FitState::DoesNotFit {
        found.warn(WarningCode::Fit, Some("object"), fit.text.clone());
    }

    // What the 3D view draws.
    let rows = 6;
    let scene = Scene {
        profile: vec![
            ProfilePoint {
                z_mm: 0.0,
                radius_mm: top / 2.0,
            },
            ProfilePoint {
                z_mm: length,
                radius_mm: bottom / 2.0,
            },
        ],
        design: (0..=rows)
            .map(|row| {
                let z = from_top + height * f64::from(row) / f64::from(rows);
                let half = width / (std::f64::consts::PI * diameter_at(z).max(1e-6)) * 180.0;
                DesignRow {
                    z_mm: z,
                    start_deg: -half,
                    end_deg: half,
                }
            })
            .collect(),
        handle: handle.map(|h| HandleSpan {
            start_deg: -draft.round.center_deg - h.width_deg / 2.0,
            end_deg: -draft.round.center_deg + h.width_deg / 2.0,
        }),
        untouched_rgb: appearance.untouched,
    };

    *plan_out = plan;
    Some(RoundGeometry {
        shape: if tapered {
            ShapeTag::Tapered
        } else {
            ShapeTag::Cylinder
        },
        object: shape,
        top: Girth::of(top),
        bottom: Girth::of(bottom),
        wrap,
        handle,
        advisor: AdvisorReport { recommended, modes },
        mode,
        taper,
        fit,
        scene,
    })
}

/// Whether an object `widest` across clears the laser module, from what
/// has been measured: in the chuck its top is the axis height and half its
/// diameter; on the rollers, where it rests and its whole diameter.
fn fit_report(mode: Option<RotaryMode>, widest: f64, fit: &FitMeasurements) -> FitReport {
    let stack = match mode {
        Some(RotaryMode::Chuck) => fit.chuck_stack_height_mm,
        Some(RotaryMode::Roller) => fit.roller_stack_height_mm,
        _ => None,
    };
    let mut missing = Vec::new();
    if fit.base_plate_position.is_none() {
        missing.push("which base plate position is in use".to_owned());
    }
    if fit.clearance_mm.iter().all(Option::is_none) {
        missing.push("the clearance at each base plate position".to_owned());
    }
    if let (Some(mode), None) = (mode, stack) {
        missing.push(format!("the height of the rotary stack in {mode} mode"));
    }
    let (Some(mode), Some(stack), true) = (mode, stack, missing.is_empty()) else {
        let what = if missing.is_empty() {
            "the rotary mode".to_owned()
        } else {
            missing.join("; ")
        };
        return FitReport {
            state: FitState::NotMeasured,
            text: format!("Not checked yet. Still to be measured: {what}."),
            missing,
            recommended_base_plate_position: None,
        };
    };
    let top = stack
        + if mode == RotaryMode::Chuck {
            widest / 2.0
        } else {
            widest
        };
    let position = fit.base_plate_position.unwrap_or(1);
    let index = usize::try_from(position.saturating_sub(1)).unwrap_or(0);
    let clearance = fit.clearance_mm.get(index).copied().flatten();
    let recommended = fit
        .clearance_mm
        .iter()
        .position(|c| c.is_some_and(|c| c >= top))
        .and_then(|i| u32::try_from(i + 1).ok());
    match clearance {
        None => FitReport {
            state: FitState::NotMeasured,
            text: format!(
                "Not checked yet. Still to be measured: the clearance at base plate position \
                 {position}."
            ),
            missing: vec![format!("the clearance at base plate position {position}")],
            recommended_base_plate_position: recommended,
        },
        Some(clearance) if clearance >= top => FitReport {
            state: FitState::Fits,
            text: format!(
                "Fits at base plate position {position}, with {} mm to spare.",
                plain(clearance - top)
            ),
            missing: Vec::new(),
            recommended_base_plate_position: recommended,
        },
        Some(clearance) => FitReport {
            state: FitState::DoesNotFit,
            text: format!(
                "Does not fit at base plate position {position}: the top of the object is {} mm \
                 up, and there is {} mm. {}",
                plain(top),
                plain(clearance),
                match recommended {
                    Some(p) => format!("Position {p} gives enough room."),
                    None => "No measured position gives enough room.".to_owned(),
                }
            ),
            missing: Vec::new(),
            recommended_base_plate_position: recommended,
        },
    }
}

/// The layers of the job, each with its interval, grid and settings.
fn layers(
    draft: &Draft,
    inputs: &Inputs<'_>,
    module: Option<&LaserModule>,
    design: Option<Size>,
    found: &mut Found,
) -> Vec<LayerReport> {
    let profile = inputs.profile;
    let spot_matched = module.and_then(|m| m.spot_matched_interval().ok());
    let mut vector_index = 0;
    art::layers_of(draft)
        .into_iter()
        .map(|(name, operation)| {
            let chosen = draft.layers.get(&name).copied().unwrap_or_default();
            let entry = match (&draft.material, module) {
                (Some(material), Some(module)) => {
                    entry_for(inputs.logbook, &material.id, &module.id, operation)
                }
                _ => None,
            };
            let field = format!("layers.{name}");

            let line_interval = if operation.needs_line_interval() {
                let from_entry = entry.and_then(|e| e.line_interval_mm);
                let interval = match chosen.lines_per_cm {
                    Some(lines) => {
                        let whole = lines.round();
                        let offered = (whole == lines && whole >= 1.0)
                            .then(|| LineInterval::offered(whole as u32).ok())
                            .flatten();
                        if offered.is_none() {
                            let nearest = LineInterval::from_lines_per_cm(lines.max(1e-6))
                                .ok()
                                .map(|i| i.nearest_offered());
                            found.problem(
                                &format!("{field}.lines_per_cm"),
                                format!(
                                    "{} lines per cm is not offered: {} offers whole numbers from \
                                     10 to 300 only{}",
                                    plain(lines),
                                    ember_core::APP_NAME,
                                    nearest
                                        .and_then(|n| n.offered_lines_per_cm())
                                        .map(|n| format!("; the nearest is {n}"))
                                        .unwrap_or_default()
                                ),
                            );
                        }
                        offered.or(from_entry).or(spot_matched)
                    }
                    None => from_entry.or(spot_matched),
                };
                interval.and_then(|interval| {
                    interval.offered_lines_per_cm().map(|lines| IntervalReport {
                        lines_per_cm: lines,
                        mm: interval.mm(),
                        automatic: chosen.lines_per_cm.is_none(),
                    })
                })
            } else {
                None
            };

            let setting = |own: Option<f64>, proven: Option<f64>| match (own, proven) {
                (Some(value), _) => Some(Setting::manual(value)),
                (None, Some(value)) => Some(Setting::proven(value)),
                _ => None,
            };
            let proven = entry.map(LogbookEntry::settings);
            let settings = LaserSettings {
                power_percent: setting(
                    chosen.power_percent,
                    proven
                        .as_ref()
                        .and_then(|s| s.power_percent.as_ref().map(|v| v.value)),
                ),
                speed_mm_per_s: setting(
                    chosen.speed_mm_per_s,
                    proven
                        .as_ref()
                        .and_then(|s| s.speed_mm_per_s.as_ref().map(|v| v.value)),
                ),
                passes: match (
                    chosen.passes,
                    proven.as_ref().and_then(|s| s.passes.as_ref()),
                ) {
                    (Some(value), _) => {
                        let whole = value.round();
                        if !(whole == value && whole >= 1.0 && whole <= f64::from(u32::MAX)) {
                            found.problem(
                                &format!("{field}.passes"),
                                "must be a whole number, 1 or more",
                            );
                        }
                        Some(Setting::manual(whole.max(1.0) as u32))
                    }
                    (None, Some(proven)) => Some(proven.clone()),
                    _ => None,
                },
            };
            if let Some(power) = &settings.power_percent
                && !(power.value > 0.0 && power.value <= 100.0)
            {
                found.problem(
                    &format!("{field}.power_percent"),
                    "must be greater than 0 and at most 100",
                );
            }
            if let Some(speed) = &settings.speed_mm_per_s
                && !(speed.value > 0.0 && speed.value <= profile.top_speed_mm_per_s)
            {
                found.problem(
                    &format!("{field}.speed_mm_per_s"),
                    format!(
                        "must be greater than 0 and at most the machine's top speed of {} mm/s",
                        plain(profile.top_speed_mm_per_s)
                    ),
                );
            }

            let raster = operation.is_raster();
            let interval = line_interval.and_then(|i| LineInterval::offered(i.lines_per_cm).ok());
            let grid = match (raster, interval, design) {
                (true, Some(interval), Some(design)) => match interval.grid_size(design) {
                    Ok(grid) => Some(grid),
                    Err(error) => {
                        found.problem("size.mm", error.to_string());
                        None
                    }
                },
                _ => None,
            };
            let color = (!raster).then(|| {
                let color = &ember_export::svg::LAYER_COLORS
                    [vector_index % ember_export::svg::LAYER_COLORS.len()];
                vector_index += 1;
                LayerColor {
                    name: color.name.to_owned(),
                    value: format!(
                        "#{:02x}{:02x}{:02x}",
                        color.rgb[0], color.rgb[1], color.rgb[2]
                    ),
                }
            });
            let uses_curve = draft.photo.as_ref().is_none_or(|p| p.use_tone_curve);
            let tone_curve = entry
                .filter(|e| raster && uses_curve && e.line_interval_mm == interval)
                .and_then(|e| e.tone_curve.clone());
            LayerReport {
                name,
                operation,
                color,
                line_interval,
                grid_px: grid,
                engraved_size_mm: match (grid, interval) {
                    (Some(grid), Some(interval)) => Some(interval.physical_size(grid)),
                    _ => None,
                },
                settings_state: SettingsState::of(&settings),
                settings,
                tone_curve,
                logbook_entry: entry.map(|e| e.key().file_stem()),
            }
        })
        .collect()
}
