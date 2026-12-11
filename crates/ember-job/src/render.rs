//! The previews of a draft (`job_preview`): the picture as it was opened,
//! the artwork after its adjustments, what goes to the laser, and the burn
//! predicted on the material (brief 4.5).
//!
//! Every stage but the first is drawn on the design page, undistorted,
//! which is how the piece will look (decision 21): the warp for a tumbler
//! belongs to the file that is exported, not to what is shown. A preview is
//! drawn to order, a part of a page at a size in pixels, so that a large
//! photo stays workable and a dither can be looked at dot for dot.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Operation, SourceKind};
use ember_core::raster::{BurnPixels, BurnRaster, Picture, Raster, RgbaImage};
use ember_core::units::{LineInterval, Mm};
use ember_core::vector::{Point as VPoint, VectorArt};
use ember_core::warp::Identity;
use ember_photo::Target;
use ember_sim::preview::{Appearance, ArtOptions, BurnOptions, Spot, View as SimView};

use crate::art::{self, Opened};
use crate::check::{self, Inputs};
use crate::draft::{Draft, Rect};
use crate::report::{JobReport, LayerReport};

/// What a preview shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// The picture as it was opened, upright; its page is measured in the
    /// picture's pixels.
    Source,
    /// A photo's subject alone: the picture as it was opened, clear where
    /// it is left out of the engraving, by the subject that was found and
    /// by the brush. Its page is measured in the picture's pixels, as the
    /// `source` stage's is, so the one lies exactly over the other.
    Subject,
    /// After the adjustments: the toned photo, or the drawing in black and
    /// white.
    Prepared,
    /// What goes to the laser: the dots, black for laser on, or the paths in
    /// their layers' colours.
    Output,
    /// The burn predicted on the material.
    Burn,
}

/// The part of a stage's page to draw, and the size to draw it at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// In the page's own units: millimetres, or for the `source` stage the
    /// picture's pixels.
    pub area: Rect,
    /// The picture's size.
    pub size_px: PixelSize,
}

/// A preview, with what the person should know about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// The picture: RGBA, clear where the page does not reach.
    pub picture: Picture,
    /// Each a sentence.
    pub notes: Vec<String>,
}

/// The most pixels a preview may have: a large screen, twice over.
pub const MAX_PREVIEW_PX: u64 = 16_000_000;

/// The longest side a picture is reduced to before it is adjusted for the
/// `prepared` stage, at most: past this no screen shows the difference.
const MAX_PREPARED_PX: u32 = 4096;

/// Asks whether the task has been called off. A long command checks between
/// steps and gives up with [`cancelled`] when it has.
pub type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

/// The error a task that was called off ends with. The interface, which
/// called it off, shows nothing.
pub fn cancelled() -> Error {
    Error::other("working", "the task was called off")
}

pub(crate) fn stop_if(cancel: Cancel<'_>) -> Result<()> {
    if cancel() { Err(cancelled()) } else { Ok(()) }
}

pub(crate) fn check_view(view: &View) -> Result<()> {
    let mut problems = ember_core::error::Problems::new();
    let area = view.area;
    problems.require(
        [area.x, area.y, area.width, area.height]
            .iter()
            .all(|v| v.is_finite())
            && area.width > 0.0
            && area.height > 0.0,
        "area",
        "must be a rectangle with sides greater than zero",
    );
    problems.require(
        view.size_px.width >= 1 && view.size_px.height >= 1,
        "size_px",
        "must be at least one pixel each way",
    );
    problems.require(
        view.size_px.pixel_count() <= MAX_PREVIEW_PX,
        "size_px",
        format!(
            "{} is more than the {} megapixels a preview may have",
            view.size_px,
            MAX_PREVIEW_PX / 1_000_000
        ),
    );
    problems.finish("view")
}

/// Draws the part of a page that `view` shows, from an image of `size`
/// pixels that covers a page `page` units across. A pixel of the preview
/// that covers several of the image's is their average, sampled at up to
/// four by four points; outside the image it is clear.
fn sample(
    size: PixelSize,
    pixel: impl Fn(u32, u32) -> [u8; 4],
    page: (f64, f64),
    view: &View,
) -> Result<RgbaImage> {
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let scale_x = width / page.0;
    let scale_y = height / page.1;
    let step_x = view.area.width / f64::from(view.size_px.width) * scale_x;
    let step_y = view.area.height / f64::from(view.size_px.height) * scale_y;
    let samples_x = step_x.ceil().clamp(1.0, 4.0) as u32;
    let samples_y = step_y.ceil().clamp(1.0, 4.0) as u32;
    Raster::from_fn(view.size_px.width, view.size_px.height, |i, j| {
        let left = (view.area.x + f64::from(i) * view.area.width / f64::from(view.size_px.width))
            * scale_x;
        let top = (view.area.y + f64::from(j) * view.area.height / f64::from(view.size_px.height))
            * scale_y;
        let mut sum = [0u32; 4];
        let mut count = 0u32;
        for sy in 0..samples_y {
            let y = top + step_y * (f64::from(sy) + 0.5) / f64::from(samples_y);
            for sx in 0..samples_x {
                let x = left + step_x * (f64::from(sx) + 0.5) / f64::from(samples_x);
                count += 1;
                if x < 0.0 || y < 0.0 || x >= width || y >= height {
                    continue;
                }
                let value = pixel(x as u32, y as u32);
                // Weighted by alpha, so that a clear pixel lends no colour.
                let alpha = u32::from(value[3]);
                for (total, channel) in sum.iter_mut().zip(&value[..3]) {
                    *total += u32::from(*channel) * alpha;
                }
                sum[3] += alpha;
            }
        }
        if sum[3] == 0 {
            return [0, 0, 0, 0];
        }
        let colour = |total: u32| ((total + sum[3] / 2) / sum[3]) as u8;
        [
            colour(sum[0]),
            colour(sum[1]),
            colour(sum[2]),
            ((sum[3] + count / 2) / count) as u8,
        ]
    })
}

pub(crate) fn sample_picture(
    picture: &Picture,
    page: (f64, f64),
    view: &View,
) -> Result<RgbaImage> {
    let rgba = picture.to_rgba8();
    sample(
        rgba.size(),
        |x, y| rgba.get(x, y).copied().unwrap_or([0; 4]),
        page,
        view,
    )
}

/// A photo with what is left out of the engraving made clear: each pixel's
/// alpha is multiplied by how much of it is covered, the mask stretched
/// smoothly over the picture as the photo pipeline stretches it.
fn subject_alone(
    photo: &crate::draft::PhotoAdjust,
    picture: &Picture,
    view: &View,
) -> Result<RgbaImage> {
    let size = picture.size();
    let page = (f64::from(size.width), f64::from(size.height));
    let Some(mask) = crate::subject::coverage(photo, size)? else {
        return sample_picture(picture, page, view);
    };
    let rgba = picture.to_rgba8();
    let across = f64::from(mask.width()) / page.0;
    let down = f64::from(mask.height()) / page.1;
    // The mask between the centres of its pixels, by the four nearest.
    let covered = |x: u32, y: u32| -> f64 {
        let fx = ((f64::from(x) + 0.5) * across - 0.5).clamp(0.0, f64::from(mask.width() - 1));
        let fy = ((f64::from(y) + 0.5) * down - 0.5).clamp(0.0, f64::from(mask.height() - 1));
        let (x0, y0) = (fx as u32, fy as u32);
        let (x1, y1) = (
            (x0 + 1).min(mask.width() - 1),
            (y0 + 1).min(mask.height() - 1),
        );
        let (tx, ty) = (fx - f64::from(x0), fy - f64::from(y0));
        let at = |x: u32, y: u32| f64::from(mask[(x, y)]);
        let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
        let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
        top * (1.0 - ty) + bottom * ty
    };
    sample(
        rgba.size(),
        |x, y| {
            let mut pixel = rgba.get(x, y).copied().unwrap_or([0; 4]);
            pixel[3] = (f64::from(pixel[3]) * covered(x, y)).round() as u8;
            pixel
        },
        page,
        view,
    )
}

/// A burn raster as what goes to the laser: black where it fires, white
/// where it does not, grey for power between.
pub(crate) fn sample_burn(raster: &BurnRaster, page: Size, view: &View) -> Result<RgbaImage> {
    let shade = |x: u32, y: u32| -> [u8; 4] {
        let level = match &raster.pixels {
            BurnPixels::Dithered(bits) => {
                if bits.get(x, y).copied().unwrap_or(false) {
                    0
                } else {
                    u8::MAX
                }
            }
            BurnPixels::Grayscale(levels) => u8::MAX - levels.get(x, y).copied().unwrap_or(0),
        };
        [level, level, level, u8::MAX]
    };
    sample(
        raster.size(),
        shade,
        (page.width.get(), page.height.get()),
        view,
    )
}

/// The view as `ember-sim` takes it: square pixels, as fine as the view's
/// width asks.
pub(crate) fn sim_view(view: &View) -> Result<SimView> {
    SimView::new(
        VPoint::new(view.area.x, view.area.y),
        view.area.width / f64::from(view.size_px.width),
        view.size_px,
    )
}

/// Makes clear what lies outside a page of `page` millimetres.
pub(crate) fn clear_outside(image: &mut RgbaImage, page: Size, view: &View) {
    let mm_per_px_x = view.area.width / f64::from(view.size_px.width);
    let mm_per_px_y = view.area.height / f64::from(view.size_px.height);
    for y in 0..image.height() {
        let py = view.area.y + (f64::from(y) + 0.5) * mm_per_px_y;
        for x in 0..image.width() {
            let px = view.area.x + (f64::from(x) + 0.5) * mm_per_px_x;
            if (px < 0.0 || py < 0.0 || px > page.width.get() || py > page.height.get())
                && let Some(pixel) = image.get_mut(x, y)
            {
                *pixel = [0; 4];
            }
        }
    }
}

fn rgba_of(image: &ember_core::raster::RgbImage) -> RgbaImage {
    image.map(|&[r, g, b]| [r, g, b, u8::MAX])
}

/// What a draft is drawn from: the report, and the picture it names.
struct Ready<'a> {
    report: JobReport,
    design: Size,
    opened: Option<&'a Opened>,
}

fn ready<'a>(draft: &Draft, inputs: &Inputs<'a>) -> Result<Ready<'a>> {
    let report = check::check(draft, inputs);
    let Some(design) = report.design_size_mm else {
        let problems = report
            .problems
            .iter()
            .filter(|p| {
                !p.field.starts_with("layers") && p.field != "material" && p.field != "name"
            })
            .cloned()
            .collect::<Vec<_>>();
        return Err(Error::Invalid {
            what: "preview".to_owned(),
            problems: if problems.is_empty() {
                vec![ember_core::error::Problem {
                    field: "size".to_owned(),
                    message: "the design has no size yet".to_owned(),
                }]
            } else {
                problems
            },
        });
    };
    if draft.source != SourceKind::Text && inputs.picture.is_none() {
        return Err(Error::invalid("preview", "picture", "choose a picture"));
    }
    Ok(Ready {
        report,
        design,
        opened: inputs.picture,
    })
}

/// The interval a raster layer is made at: its own, else the finest that
/// keeps the preview's grid to a sensible size.
fn interval_of(layer: Option<&LayerReport>) -> Result<LineInterval> {
    match layer.and_then(|l| l.line_interval) {
        Some(interval) => LineInterval::offered(interval.lines_per_cm),
        None => LineInterval::offered(100),
    }
}

/// The material's look, from the logbook entry of the first layer if it has
/// a photo of one, else from the material.
fn appearance(draft: &Draft, inputs: &Inputs<'_>, report: &JobReport) -> Appearance {
    let entry = report.layers.first().and_then(|layer| {
        layer.logbook_entry.as_ref().and_then(|stem| {
            inputs
                .logbook
                .iter()
                .find(|entry| entry.key().file_stem() == *stem)
        })
    });
    check::appearance_of(draft, entry)
}

fn spot(inputs: &Inputs<'_>, report: &JobReport) -> Result<Spot> {
    let module = report.module.as_ref().and_then(|m| {
        inputs
            .profile
            .modules
            .iter()
            .find(|module| module.id.as_str() == m.id)
    });
    match module {
        Some(module) => Spot::of(module),
        None => Spot::new(0.1, 0.1),
    }
}

/// The photo's raster on the design page, made from a copy of the photo no
/// finer than twice the grid needs: a dither is no different for it, and it
/// is far quicker than the full photo.
fn photo_raster(draft: &Draft, ready: &Ready<'_>, cancel: Cancel<'_>) -> Result<BurnRaster> {
    let photo = draft.photo.as_ref().ok_or_else(|| missing("photo"))?;
    let opened = ready.opened.ok_or_else(|| missing("picture"))?;
    let layer = ready.report.layers.first();
    let interval = interval_of(layer)?;
    let grid = interval.grid_size(ready.design)?;
    let source = art::photo_source(photo, &opened.picture)?;
    stop_if(cancel)?;
    let source =
        ember_photo::resample::reduced(&source, grid.width.max(grid.height).saturating_mul(2))?;
    stop_if(cancel)?;
    let target = Target {
        interval,
        operation: layer.map_or(Operation::DitherEngrave, |l| l.operation),
        burn_result: draft
            .material
            .as_ref()
            .map_or(ember_core::material::BurnResult::Dark, |m| m.burn_result),
        tone_curve: layer.and_then(|l| l.tone_curve.clone()),
    };
    // The source was reduced; the crop is in the turned picture's pixels,
    // so the settings are made for the size it now has.
    let mut settings = art::photo_settings(photo, opened.picture.size());
    let shrink = f64::from(source.size().width) / f64::from(opened.picture.size().width.max(1));
    if let Some(crop) = settings.frame.crop_px.as_mut() {
        crop.x *= shrink;
        crop.y *= shrink;
        crop.width *= shrink;
        crop.height *= shrink;
    }
    ember_photo::process(&source, &settings, &Identity::new(ready.design), &target)
}

fn missing(what: &str) -> Error {
    Error::invalid("preview", what, format!("the draft has no {what}"))
}

/// The vector artwork of a draft on the design page: a trace, or lettering.
pub(crate) fn vector_art(
    draft: &Draft,
    report: &JobReport,
    opened: Option<&Opened>,
    design: Size,
    item: Option<usize>,
    min_feature_mm: f64,
    fonts: &dyn crate::fonts::InstalledFonts,
) -> Result<(VectorArt, Option<art::Traced>)> {
    match draft.source {
        SourceKind::Text => {
            let text = draft.text.as_ref().ok_or_else(|| missing("text"))?;
            Ok((art::text_art(text, fonts, item, design)?, None))
        }
        _ => {
            let trace = draft.trace.as_ref().ok_or_else(|| missing("trace"))?;
            let opened = opened.ok_or_else(|| missing("picture"))?;
            let _ = report;
            let traced = art::trace(trace, &opened.picture, design, min_feature_mm)?;
            Ok((traced.art.clone(), Some(traced)))
        }
    }
}

/// The smallest feature the laser holds on this job: its spot, the larger
/// way.
pub(crate) fn min_feature_mm(inputs: &Inputs<'_>, report: &JobReport) -> f64 {
    report
        .module
        .as_ref()
        .and_then(|m| {
            inputs
                .profile
                .modules
                .iter()
                .find(|module| module.id.as_str() == m.id)
        })
        .map_or(0.1, |module| {
            module.spot_mm.long.get().max(module.spot_mm.short.get())
        })
}

/// How strongly each layer of a multi-tone trace marks: `Tone 1` fully, and
/// each after it a step less.
fn strengths(art: &VectorArt) -> Vec<(String, f64)> {
    let tones: Vec<&str> = art
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .filter(|name| name.starts_with(ember_trace::tones::TonesOptions::DEFAULT_LAYER))
        .collect();
    let count = tones.len().max(1) as f64;
    tones
        .iter()
        .enumerate()
        .map(|(index, name)| ((*name).to_owned(), 1.0 - index as f64 / count))
        .collect()
}

/// Draws one stage of a draft.
pub fn preview(
    draft: &Draft,
    inputs: &Inputs<'_>,
    stage: Stage,
    view: &View,
    item: Option<usize>,
    cancel: Cancel<'_>,
) -> Result<Drawn> {
    check_view(view)?;
    let mut notes = Vec::new();
    if stage == Stage::Source {
        let opened = inputs
            .picture
            .ok_or_else(|| Error::invalid("preview", "picture", "a text job has no picture"))?;
        return Ok(Drawn {
            picture: picture(&opened.picture, view)?.picture,
            notes,
        });
    }
    if stage == Stage::Subject {
        let photo = match (draft.source, &draft.photo) {
            (SourceKind::Photo, Some(photo)) => photo,
            _ => {
                return Err(Error::invalid(
                    "preview",
                    "stage",
                    "only a photo has a subject",
                ));
            }
        };
        let opened = inputs.picture.ok_or_else(|| missing("picture"))?;
        return Ok(Drawn {
            picture: Picture::Rgba8(subject_alone(photo, &opened.picture, view)?),
            notes,
        });
    }
    let ready = ready(draft, inputs)?;
    let design = ready.design;
    let page = (design.width.get(), design.height.get());
    if !matches!(draft.object, crate::draft::ObjectChoice::Flat) {
        notes.push(
            "This is the design as it will look on the piece. The file that is exported is \
             redrawn for the object's shape."
                .to_owned(),
        );
    }
    stop_if(cancel)?;

    let image = match (draft.source, stage) {
        (SourceKind::Text, Stage::Prepared) => {
            return Err(Error::unsupported(
                "the prepared stage of a text job: lettering has nothing to prepare",
            ));
        }
        (SourceKind::Photo, Stage::Prepared) => {
            let photo = draft.photo.as_ref().ok_or_else(|| missing("photo"))?;
            let opened = ready.opened.ok_or_else(|| missing("picture"))?;
            let mm_per_px = view.area.width / f64::from(view.size_px.width);
            let longest = (design.width.get().max(design.height.get()) / mm_per_px)
                .ceil()
                .clamp(16.0, f64::from(MAX_PREPARED_PX)) as u32;
            let source = art::photo_source(photo, &opened.picture)?;
            let reduced = ember_photo::resample::reduced(&source, longest.saturating_mul(2))?;
            stop_if(cancel)?;
            let mut settings = art::photo_settings(photo, opened.picture.size());
            let shrink =
                f64::from(reduced.size().width) / f64::from(opened.picture.size().width.max(1));
            if let Some(crop) = settings.frame.crop_px.as_mut() {
                crop.x *= shrink;
                crop.y *= shrink;
                crop.width *= shrink;
                crop.height *= shrink;
            }
            let toned = ember_photo::preview(&reduced, &settings, &Identity::new(design), longest)?;
            sample_picture(&toned, page, view)?
        }
        (SourceKind::Photo, Stage::Output) => {
            let raster = photo_raster(draft, &ready, cancel)?;
            stop_if(cancel)?;
            let engraved = raster.physical_size();
            sample_burn(&raster, engraved, view)?
        }
        (SourceKind::Photo, _) => {
            let raster = photo_raster(draft, &ready, cancel)?;
            stop_if(cancel)?;
            let options = BurnOptions {
                spot: spot(inputs, &ready.report)?,
                appearance: appearance(draft, inputs, &ready.report),
                tone: ready
                    .report
                    .layers
                    .first()
                    .and_then(|l| l.tone_curve.as_ref()),
            };
            let drawn = ember_sim::preview::render_burn(&raster, &options, &sim_view(view)?)?;
            let mut image = rgba_of(&drawn.image);
            clear_outside(&mut image, raster.physical_size(), view);
            image
        }
        (_, stage) => {
            let min_feature = min_feature_mm(inputs, &ready.report);
            let (art, traced) = vector_art(
                draft,
                &ready.report,
                ready.opened,
                design,
                item,
                min_feature,
                inputs.fonts,
            )?;
            stop_if(cancel)?;
            match stage {
                Stage::Prepared => {
                    let traced = traced.ok_or_else(|| missing("trace"))?;
                    match traced.divided {
                        Some(divided) => sample_picture(&divided, page, view)?,
                        None => {
                            // A multi-tone trace is prepared as the picture
                            // it divides into tones.
                            let trace = draft.trace.as_ref().ok_or_else(|| missing("trace"))?;
                            let opened = ready.opened.ok_or_else(|| missing("picture"))?;
                            let prepared = art::prepare(trace, &opened.picture)?;
                            sample_picture(&prepared.source.to_picture(), page, view)?
                        }
                    }
                }
                Stage::Output => paths_in_colours(&art, &ready.report, view)?,
                _ => {
                    let interval = interval_of(
                        ready
                            .report
                            .layers
                            .iter()
                            .find(|layer| layer.line_interval.is_some()),
                    )?;
                    let strengths = strengths(&art);
                    let named: Vec<(&str, f64)> = strengths
                        .iter()
                        .map(|(name, s)| (name.as_str(), *s))
                        .collect();
                    let options = ArtOptions {
                        spot: spot(inputs, &ready.report)?,
                        appearance: appearance(draft, inputs, &ready.report),
                        fill_interval: interval,
                        strengths: &named,
                    };
                    let drawn = ember_sim::preview::render_art(&art, &options, &sim_view(view)?)?;
                    let mut image = rgba_of(&drawn.image);
                    clear_outside(&mut image, design, view);
                    image
                }
            }
        }
    };
    Ok(Drawn {
        picture: Picture::Rgba8(image),
        notes,
    })
}

/// What a trace comes to (`trace_inspect`): its paths and nodes, and what
/// in it is thinner than the laser holds. With `trace.thicken` set, what
/// is found has already been widened, and what is left is reported.
pub fn inspect(
    draft: &Draft,
    inputs: &Inputs<'_>,
    cancel: Cancel<'_>,
) -> Result<crate::report::TraceReport> {
    use crate::report::{FindingKind, FindingReport, LayerCount, TraceReport};
    if draft.source == SourceKind::Photo || draft.source == SourceKind::Text {
        return Err(Error::unsupported(format!(
            "inspecting the trace of a {} job: only a trace has one",
            draft.source
        )));
    }
    let ready = ready(draft, inputs)?;
    let min_feature = min_feature_mm(inputs, &ready.report);
    stop_if(cancel)?;
    let (art, traced) = vector_art(
        draft,
        &ready.report,
        ready.opened,
        ready.design,
        None,
        min_feature,
        inputs.fonts,
    )?;
    let layers: Vec<LayerCount> = art
        .layers
        .iter()
        .map(|layer| LayerCount {
            name: layer.name.clone(),
            paths: layer.paths.len(),
            nodes: layer.paths.iter().map(|path| path.segment_count()).sum(),
        })
        .collect();
    Ok(TraceReport {
        paths: layers.iter().map(|l| l.paths).sum(),
        nodes: layers.iter().map(|l| l.nodes).sum(),
        layers,
        min_feature_mm: min_feature,
        findings: traced
            .map(|t| t.findings)
            .unwrap_or_default()
            .into_iter()
            .map(|f| FindingReport {
                kind: if f.thin_stroke {
                    FindingKind::ThinStroke
                } else {
                    FindingKind::NarrowGap
                },
                at_mm: f.at_mm,
                width_mm: f.width_mm,
            })
            .collect(),
    })
}

/// Vector artwork as it goes to the laser: each layer's paths in its
/// colour, on white. A filled layer is drawn filled and a scored one as a
/// line a pixel and a half wide.
fn paths_in_colours(art: &VectorArt, report: &JobReport, view: &View) -> Result<RgbaImage> {
    paths_drawn(
        art,
        |name| {
            report
                .layers
                .iter()
                .find(|l| l.name == name)
                .and_then(|l| l.color.as_ref())
                .and_then(|c| parse_hex(&c.value))
                .unwrap_or([0, 0, 0])
        },
        view,
    )
}

/// Vector artwork as lines on white, each layer in the colour `colour`
/// gives its name, at a width that stays visible at any zoom.
pub(crate) fn paths_drawn(
    art: &VectorArt,
    colour: impl Fn(&str) -> [u8; 3],
    view: &View,
) -> Result<RgbaImage> {
    let sim = sim_view(view)?;
    let mm_per_px = sim.mm_per_px();
    let width = (1.5 * mm_per_px).max(0.02);
    let fill = LineInterval::new(Mm::new((width / 2.0).min(0.1)))?;
    let mut image: RgbaImage = Raster::new(view.size_px.width, view.size_px.height, [255; 4])?;
    for layer in &art.layers {
        let colour = colour(&layer.name);
        let one = VectorArt {
            size_mm: art.size_mm,
            layers: vec![layer.clone()],
        };
        let options = ArtOptions {
            spot: Spot::new(width, width)?,
            appearance: Appearance {
                untouched: [255; 3],
                marked: colour,
            },
            fill_interval: fill,
            strengths: &[],
        };
        let drawn = ember_sim::preview::render_art(&one, &options, &sim)?;
        for (pixel, &mark) in image.as_mut_slice().iter_mut().zip(drawn.mark.as_slice()) {
            let mark = f64::from(mark).clamp(0.0, 1.0);
            for (channel, target) in pixel.iter_mut().zip(colour) {
                let value = f64::from(*channel) * (1.0 - mark) + f64::from(target) * mark;
                *channel = value.round() as u8;
            }
        }
    }
    clear_outside(&mut image, art.size_mm, view);
    Ok(image)
}

/// A picture as it is: the part of it `view` asks for, its area in the
/// picture's own pixels. A photo of a calibration card is looked at so.
pub fn picture(picture: &Picture, view: &View) -> Result<Drawn> {
    check_view(view)?;
    let size = picture.size();
    let image = sample_picture(
        picture,
        (f64::from(size.width), f64::from(size.height)),
        view,
    )?;
    Ok(Drawn {
        picture: Picture::Rgba8(image),
        notes: Vec::new(),
    })
}

/// A small copy of a picture, its longer side `longest` pixels at most,
/// for a list or a card: never larger than the picture.
pub fn thumbnail(picture: &Picture, longest: u32) -> Result<Picture> {
    let size = picture.size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let scale = (f64::from(longest.max(1)) / width.max(height)).min(1.0);
    let size_px = PixelSize::new(
        ((width * scale).round() as u32).max(1),
        ((height * scale).round() as u32).max(1),
    );
    let view = View {
        area: Rect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        },
        size_px,
    };
    Ok(Picture::Rgba8(sample_picture(
        picture,
        (width, height),
        &view,
    )?))
}

fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_sampled_with_clear_beyond_its_edge() {
        let size = PixelSize::new(4, 2);
        let view = View {
            area: Rect {
                x: -2.0,
                y: 0.0,
                width: 8.0,
                height: 2.0,
            },
            size_px: PixelSize::new(8, 2),
        };
        let image = sample(size, |x, _| [x as u8 * 60, 0, 0, 255], (4.0, 2.0), &view).unwrap();
        assert_eq!(*image.get(0, 0).unwrap(), [0, 0, 0, 0]);
        assert_eq!(*image.get(2, 0).unwrap(), [0, 0, 0, 255]);
        assert_eq!(*image.get(5, 1).unwrap(), [180, 0, 0, 255]);
        assert_eq!(*image.get(7, 1).unwrap(), [0, 0, 0, 0]);
    }

    #[test]
    fn a_reduced_view_averages_what_each_pixel_covers() {
        let size = PixelSize::new(4, 4);
        let view = View {
            area: Rect {
                x: 0.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
            size_px: PixelSize::new(1, 1),
        };
        let image = sample(
            size,
            |x, _| {
                if x < 2 {
                    [0, 0, 0, 255]
                } else {
                    [200, 200, 200, 255]
                }
            },
            (4.0, 4.0),
            &view,
        )
        .unwrap();
        assert_eq!(*image.get(0, 0).unwrap(), [100, 100, 100, 255]);
    }

    #[test]
    fn a_view_too_large_or_empty_is_refused() {
        let area = Rect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        };
        assert!(
            check_view(&View {
                area,
                size_px: PixelSize::new(10_000, 10_000)
            })
            .is_err()
        );
        assert!(
            check_view(&View {
                area: Rect { width: 0.0, ..area },
                size_px: PixelSize::new(10, 10)
            })
            .is_err()
        );
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_hex("ff8000"), None);
    }
}
