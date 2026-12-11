//! A job's files (`job_export_plan`, `job_export`): the artwork at full
//! size, redrawn for the object's shape, the job sheet, and what to do with
//! them in the control software.
//!
//! Nothing here writes a file: [`make`] returns each file's name and
//! contents, and the caller writes them, the command line through its
//! `io.rs` and the app through `ember-export`.

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Operation, SourceKind};
use ember_core::machine::RotaryMode;
use ember_core::raster::BurnRaster;
use ember_core::units::LineInterval;
use ember_core::vector::VectorArt;
use ember_core::warp::{Identity, Warp};
use ember_export::sheet::{Fact, JobSheet, SheetLayer};
use ember_geom::rotary::RotaryPlan;
use ember_geom::vector::{WarpOptions, warp_art};
use ember_photo::Target;

use crate::art::{self, Opened};
use crate::check::{self, Inputs, plain};
use crate::draft::{BatchOutput, Draft, Rect, TextMode};
use crate::render::{self, Cancel, Stage, View, cancelled};
use crate::report::{GeometryReport, JobReport, WarningCode};

/// What a file holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    /// Vector artwork, for an SVG.
    Art(VectorArt),
    /// A raster for the laser, for a PNG.
    Burn(BurnRaster),
    /// The job sheet, for a PDF.
    Sheet(Box<JobSheet>),
}

/// One file of a job, before it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Its name, in the folder it goes to.
    pub name: String,
    /// What it is, in a sentence.
    pub what: String,
}

/// A job's files, made.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    /// Each file's name and contents, in the order of the plan.
    pub files: Vec<(String, Content)>,
    /// What to do with them in the control software, a step to a line.
    pub next: Vec<String>,
}

/// A name made fit for a file: the characters no file name may hold become
/// hyphens.
pub fn file_name_of(name: &str) -> String {
    let mut safe = String::with_capacity(name.len());
    let mut last_dash = false;
    for c in name.trim().chars() {
        if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
            if !last_dash {
                safe.push('-');
            }
            last_dash = true;
        } else {
            safe.push(c);
            last_dash = false;
        }
    }
    let safe = safe.trim().trim_end_matches('.').to_owned();
    if safe.is_empty() {
        "job".to_owned()
    } else {
        safe
    }
}

/// The report of a draft that is ready, with its plan for the rotary;
/// otherwise the problems, as an error.
fn ready(draft: &Draft, inputs: &Inputs<'_>) -> Result<(JobReport, Option<RotaryPlan>)> {
    let (report, plan) = check::check_planned(draft, inputs);
    if report.ready {
        Ok((report, plan))
    } else {
        Err(Error::Invalid {
            what: "job".to_owned(),
            problems: report.problems,
        })
    }
}

/// The names of a batch that each become a file, if this draft is one.
fn batch_names(draft: &Draft) -> Option<Vec<String>> {
    let text = draft.text.as_ref()?;
    (draft.source == SourceKind::Text
        && text.mode == TextMode::Batch
        && text.batch_output == BatchOutput::Files)
        .then(|| {
            text.names
                .iter()
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .collect()
        })
}

fn size_text(size: Size) -> String {
    format!(
        "{} x {} mm",
        plain(size.width.get()),
        plain(size.height.get())
    )
}

/// The files a job comes to, with a sentence about each. Fails as
/// `invalid`, with its problems, for a draft that is not ready.
pub fn plan(draft: &Draft, inputs: &Inputs<'_>) -> Result<Vec<Planned>> {
    let (report, _) = ready(draft, inputs)?;
    Ok(planned(draft, &report))
}

fn planned(draft: &Draft, report: &JobReport) -> Vec<Planned> {
    let base = file_name_of(&draft.name);
    let design = report.design_size_mm.unwrap_or(Size::new(0.0, 0.0));
    let mut files = Vec::new();
    let layers = report.layers.len();
    let layer_count = format!("{layers} {}", if layers == 1 { "layer" } else { "layers" });
    let round = matches!(report.geometry, Some(GeometryReport::Round(_)));
    let redrawn = if round {
        ", redrawn for the object"
    } else {
        ""
    };
    if draft.source == SourceKind::Photo {
        let layer = report.layers.first();
        let lines = layer
            .and_then(|l| l.line_interval)
            .map_or(0, |i| i.lines_per_cm);
        let what = match (
            layer.and_then(|l| l.grid_px),
            layer.and_then(|l| l.engraved_size_mm),
        ) {
            (Some(grid), Some(engraved)) if !round => format!(
                "PNG for the laser: {} x {} px at {lines} lines/cm, which engraves at {}",
                grid.width,
                grid.height,
                size_text(engraved)
            ),
            _ => format!("PNG for the laser at {lines} lines/cm{redrawn}"),
        };
        files.push(Planned {
            name: format!("{base}.png"),
            what,
        });
    } else if let Some(names) = batch_names(draft) {
        let fit = match draft.size.fit {
            crate::draft::FitSide::Width => "wide",
            crate::draft::FitSide::Height => "tall",
        };
        for name in names {
            files.push(Planned {
                name: format!("{base} - {}.svg", file_name_of(&name)),
                what: format!(
                    "SVG: {name}, fitted to {} mm {fit}, {layer_count}, paths only{redrawn}",
                    plain(draft.size.mm)
                ),
            });
        }
    } else {
        let sheet = draft.text.as_ref().is_some_and(|t| {
            draft.source == SourceKind::Text
                && t.mode == TextMode::Batch
                && t.batch_output == BatchOutput::Sheet
        });
        files.push(Planned {
            name: format!("{base}.svg"),
            what: if sheet {
                format!(
                    "SVG: every name on one sheet, each {}, {layer_count}, paths only",
                    size_text(design)
                )
            } else {
                format!(
                    "SVG: {}, {layer_count}, paths only{redrawn}",
                    size_text(design)
                )
            },
        });
    }
    files.push(Planned {
        name: format!("{base} - job sheet.pdf"),
        what: "Job sheet: the size, the placement and the settings to enter".to_owned(),
    });
    files
}

/// What to do with a job's files in the control software, a step to a
/// line. Only what is recorded in `docs/xtool-facts.md` is stated as fact.
/// `measures` is the size of the artwork's file as written, where it is
/// known: a raster's is its grid, a little off the design.
pub fn next_steps(
    draft: &Draft,
    report: &JobReport,
    plan: Option<&RotaryPlan>,
    measures: Option<Size>,
    software: &str,
) -> Vec<String> {
    let mut steps = Vec::new();
    if let Some(plan) = plan {
        let rotary = plan.report();
        steps.push(
            "Fit the riser base and the rotary: on the S1 the rotary is used only with the riser \
             base, its motor towards the machine's top right corner."
                .to_owned(),
        );
        steps.push(format!(
            "Put the object on the rotary with its top towards the motor, at the right-hand end, \
             {}.",
            match rotary.mode {
                RotaryMode::Chuck => "held in the chuck",
                _ => "resting on the rollers",
            }
        ));
        steps.push(match rotary.mode {
            RotaryMode::Chuck => format!(
                "In {software}, set the rotary up in chuck mode and give the object's diameter as \
                 {} mm (its perimeter is {} mm).",
                plain(rotary.reference.diameter_mm.get()),
                plain(rotary.reference.circumference_mm.get())
            ),
            _ => {
                format!("In {software}, set the rotary up in roller mode; it asks for no diameter.")
            }
        });
    }
    let design = report.design_size_mm.unwrap_or(Size::new(0.0, 0.0));
    let layer = report.layers.first();
    if draft.source == SourceKind::Photo {
        let measures = match (measures, plan, layer.and_then(|l| l.engraved_size_mm)) {
            (Some(measured), _, _) => measured,
            (None, Some(plan), _) => plan.warp().output_size(),
            (None, None, Some(engraved)) => engraved,
            (None, None, None) => design,
        };
        steps.push(format!(
            "Import the PNG into {software} and check that it measures {} on the canvas.",
            size_text(measures)
        ));
        if layer.is_some_and(|l| l.operation == Operation::DitherEngrave) {
            steps.push(
                "Set its bitmap mode to \"Passthrough\", so that the dots are engraved as they \
                 are and not made again."
                    .to_owned(),
            );
        } else {
            steps.push(format!(
                "How {software} is told to engrave a greyscale picture without dithering it again \
                 is still to be found out on your copy."
            ));
        }
        if let Some(interval) = layer.and_then(|l| l.line_interval) {
            steps.push(format!(
                "Set \"Lines per cm\" to {}: one line for each row of the picture.",
                interval.lines_per_cm
            ));
        }
        steps.push("Enter the power, speed and passes from the job sheet.".to_owned());
        return steps;
    }
    let measures =
        measures.unwrap_or_else(|| plan.map_or(design, |plan| plan.warp().output_size()));
    let what = if batch_names(draft).is_some() {
        "each SVG"
    } else {
        "the SVG"
    };
    steps.push(format!(
        "Import {what} into {software} and check that it measures {}. If it does not, change \
         \"DPI value for SVG import\" under Import Setting and import it again.",
        size_text(measures)
    ));
    steps.push(if report.layers.len() > 1 {
        "Each colour is a layer of its own. Give each layer the settings the job sheet lists for \
         it."
        .to_owned()
    } else {
        "Give its layer the settings on the job sheet.".to_owned()
    });
    if let Some(interval) = report.layers.iter().find_map(|l| l.line_interval) {
        steps.push(format!(
            "For a filled layer, set \"Lines per cm\" to {}.",
            interval.lines_per_cm
        ));
    }
    steps
}

/// Makes every file of a job at full size: the artwork redrawn for the
/// object's shape, and the job sheet. Fails as `invalid`, with its
/// problems, for a draft that is not ready.
pub fn make(
    draft: &Draft,
    inputs: &Inputs<'_>,
    software: &str,
    cancel: Cancel<'_>,
) -> Result<Made> {
    let (report, plan) = ready(draft, inputs)?;
    let design = report
        .design_size_mm
        .ok_or_else(|| Error::invalid("job", "size", "the design has no size"))?;
    let identity = Identity::new(design);
    let warp: &dyn Warp = match &plan {
        Some(plan) => plan.warp(),
        None => &identity,
    };
    let planned = planned(draft, &report);
    let stop = || if cancel() { Err(cancelled()) } else { Ok(()) };
    let mut files: Vec<(String, Content)> = Vec::new();
    let mut names = planned.iter().map(|p| p.name.clone());
    let mut next_name = || names.next().unwrap_or_default();

    match draft.source {
        SourceKind::Photo => {
            let photo = draft
                .photo
                .as_ref()
                .ok_or_else(|| Error::invalid("job", "photo", "the draft has no photo"))?;
            let opened: &Opened = inputs
                .picture
                .ok_or_else(|| Error::invalid("job", "picture", "choose a picture"))?;
            let layer = report
                .layers
                .first()
                .ok_or_else(|| Error::invalid("job", "layers", "the job has no layer"))?;
            let interval = layer
                .line_interval
                .map(|i| LineInterval::offered(i.lines_per_cm))
                .transpose()?
                .ok_or_else(|| {
                    Error::invalid(
                        "job",
                        format!("layers.{}.lines_per_cm", layer.name),
                        "choose the lines per cm",
                    )
                })?;
            let target = Target {
                interval,
                operation: layer.operation,
                burn_result: report
                    .job
                    .as_ref()
                    .map_or(ember_core::material::BurnResult::Dark, |job| {
                        job.material.burn_result
                    }),
                tone_curve: layer.tone_curve.clone(),
            };
            stop()?;
            let raster = art::photo_raster(photo, &opened.picture, warp, &target)?;
            files.push((next_name(), Content::Burn(raster)));
        }
        _ => {
            let min_feature = render::min_feature_mm(inputs, &report);
            let warp_options = WarpOptions::default();
            let redraw = |art: VectorArt| -> Result<VectorArt> {
                if plan.is_some() {
                    warp_art(&art, warp, &warp_options)
                } else {
                    Ok(art)
                }
            };
            if let Some(batch) = batch_names(draft) {
                let text = draft
                    .text
                    .as_ref()
                    .ok_or_else(|| Error::invalid("job", "text", "the draft has no text"))?;
                let all = art::batch_art(text, inputs.fonts, design)?;
                debug_assert_eq!(all.len(), batch.len());
                for (_, art) in all {
                    stop()?;
                    files.push((next_name(), Content::Art(redraw(art)?)));
                }
            } else if let Some(text) = draft
                .text
                .as_ref()
                .filter(|t| draft.source == SourceKind::Text && t.mode == TextMode::Batch)
            {
                files.push((
                    next_name(),
                    Content::Art(art::batch_sheet(text, inputs.fonts, design)?),
                ));
            } else {
                let (art, _) = render::vector_art(
                    draft,
                    &report,
                    inputs.picture,
                    design,
                    None,
                    min_feature,
                    inputs.fonts,
                )?;
                stop()?;
                files.push((next_name(), Content::Art(redraw(art)?)));
            }
        }
    }
    stop()?;

    let measures = files.first().map(|(_, content)| match content {
        Content::Art(art) => art.size_mm,
        Content::Burn(raster) => raster.physical_size(),
        Content::Sheet(_) => design,
    });
    let next = next_steps(draft, &report, plan.as_ref(), measures, software);
    let thumbnail = thumbnail(draft, inputs, design, cancel).ok();
    let sheet = job_sheet(
        draft,
        inputs,
        &report,
        plan.as_ref(),
        &planned,
        &next,
        thumbnail,
    );
    files.push((next_name(), Content::Sheet(Box::new(sheet))));
    Ok(Made { files, next })
}

/// The longest side of the job sheet's thumbnail, in pixels.
const THUMBNAIL_PX: u32 = 300;

/// The predicted burn of the whole design, small, for the job sheet.
fn thumbnail(
    draft: &Draft,
    inputs: &Inputs<'_>,
    design: Size,
    cancel: Cancel<'_>,
) -> Result<ember_core::raster::Picture> {
    let longest = design.width.get().max(design.height.get());
    let scale = f64::from(THUMBNAIL_PX) / longest;
    let size_px = PixelSize::new(
        ((design.width.get() * scale).round() as u32).max(1),
        ((design.height.get() * scale).round() as u32).max(1),
    );
    let view = View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width: design.width.get(),
            height: design.height.get(),
        },
        size_px,
    };
    Ok(render::preview(draft, inputs, Stage::Burn, &view, None, cancel)?.picture)
}

fn hex_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn job_sheet(
    draft: &Draft,
    inputs: &Inputs<'_>,
    report: &JobReport,
    plan: Option<&RotaryPlan>,
    planned: &[Planned],
    next: &[String],
    thumbnail: Option<ember_core::raster::Picture>,
) -> JobSheet {
    let design = report.design_size_mm.unwrap_or(Size::new(0.0, 0.0));
    let size_mm = match (
        draft.source,
        report.layers.first().and_then(|l| l.engraved_size_mm),
    ) {
        (SourceKind::Photo, Some(engraved)) => engraved,
        _ => design,
    };
    let mut object = Vec::new();
    let placement = match (&report.geometry, plan) {
        (Some(GeometryReport::Round(round)), Some(plan)) => {
            let rotary = plan.report();
            object.push(Fact::new(
                "Object",
                match round.object {
                    ember_core::object::ObjectShape::Tapered {
                        top_diameter_mm,
                        bottom_diameter_mm,
                        height_mm,
                    } => format!(
                        "tapered, {} mm across the top and {} mm across the bottom, {} mm high",
                        plain(top_diameter_mm.get()),
                        plain(bottom_diameter_mm.get()),
                        plain(height_mm.get())
                    ),
                    _ => format!("a cylinder {} mm across", plain(round.top.diameter_mm)),
                },
            ));
            object.push(Fact::new("Rotary mode", rotary.mode.to_string()));
            if rotary.reference.enter_in_software {
                object.push(Fact::new(
                    "Diameter to type in",
                    format!(
                        "{} mm (perimeter {} mm)",
                        plain(rotary.reference.diameter_mm.get()),
                        plain(rotary.reference.circumference_mm.get())
                    ),
                ));
            }
            object.push(Fact::new(
                "Top of the object",
                "towards the motor, at the right",
            ));
            object.push(Fact::new(
                "Design starts",
                format!(
                    "{} mm down from the top edge",
                    plain(draft.round.from_top_mm)
                ),
            ));
            object.push(Fact::new(
                "Goes round",
                format!("{}% of the way", plain(round.wrap.percent)),
            ));
            object.push(Fact::new(
                "File",
                format!(
                    "{}, the top of the design pointing {}",
                    size_text(rotary.output.size_mm),
                    rotary.output.top_points.label()
                ),
            ));
            format!("On the rotary, in {} mode", rotary.mode)
        }
        (Some(GeometryReport::Flat(flat)), _) => format!(
            "On the bed, its top-left corner {} mm from the left and {} mm from the top",
            plain(flat.position_mm.x),
            plain(flat.position_mm.y)
        ),
        _ => "On the bed".to_owned(),
    };
    let module = report
        .module
        .as_ref()
        .map_or_else(String::new, |m| m.name.clone());
    JobSheet {
        name: draft.name.trim().to_owned(),
        material: draft
            .material
            .as_ref()
            .map_or_else(String::new, |m| m.name.clone()),
        module,
        size_mm,
        placement,
        object,
        layers: report
            .layers
            .iter()
            .map(|layer| SheetLayer {
                name: layer.name.clone(),
                color: layer.color.as_ref().and_then(|c| hex_rgb(&c.value)),
                operation: layer.operation,
                line_interval: layer
                    .line_interval
                    .and_then(|i| LineInterval::offered(i.lines_per_cm).ok()),
                settings: layer.settings.clone(),
            })
            .collect(),
        files: planned
            .iter()
            .filter(|p| !p.name.ends_with(".pdf"))
            .map(|p| p.name.clone())
            .collect(),
        warnings: report
            .warnings
            .iter()
            .filter(|w| w.code != WarningCode::Settings)
            .map(|w| w.text.clone())
            .collect(),
        steps: next.to_vec(),
        thumbnail: thumbnail
            .filter(|_| inputs.picture.is_some() || draft.source == SourceKind::Text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_made_fit_for_a_file() {
        assert_eq!(file_name_of("  Grace's mug  "), "Grace's mug");
        assert_eq!(file_name_of("a/b\\c: d?"), "a-b-c- d-");
        assert_eq!(file_name_of("<>"), "-");
        assert_eq!(file_name_of("   "), "job");
        assert_eq!(file_name_of("trailing."), "trailing");
    }
}
