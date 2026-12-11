//! The artwork of a draft, made by the engine crates: a photo's dots by
//! `ember-photo`, a trace by `ember-trace`, lettering by `ember-text`.
//!
//! Everything here works on the design page: millimetres on the piece, as
//! the design is seen flat. A job on a round object is redrawn for it by
//! [`crate::export`], through the warp `ember-geom` makes.

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::raster::{BurnRaster, LinearImage, Picture, Raster};
use ember_core::units::{LineInterval, Mm};
use ember_core::vector::{Point as VPoint, VectorArt};
use ember_core::warp::Warp;

use ember_photo::{Crop, Dither, Fit, Frame, Inversion, Settings, Source, Target, Tone};
use ember_text::arc::{Arc, Circle, Side};
use ember_text::batch::Batch;
use ember_text::monogram::Monogram;
use ember_text::shape::Spacing;
use ember_text::straight::{Align, Straight};
use ember_text::{Font, Lettering, Page, Sizing, TextSize};
use ember_trace::centreline::{CentrelineOptions, trace_field_centreline};
use ember_trace::feature::{FeatureOptions, Thicken, check_features, thicken};
use ember_trace::field::Field;
use ember_trace::flatten::{FlattenOptions, flatten};
use ember_trace::outline::{OutlineOptions, trace_field};
use ember_trace::page::{Corners, page_size, straighten, trimmed};
use ember_trace::source::{Ink, Source as TraceSource, suggest_ink};
use ember_trace::threshold::{Threshold, threshold};
use ember_trace::tones::{TonesOptions, trace_tones};

use crate::fonts::InstalledFonts;

use crate::draft::{
    Draft, Invert, MaskStroke, PhotoAdjust, PhotoOutput, TextAdjust, TextAlign, TextLayout,
    TextMode, ThresholdChoice, TraceAdjust, TraceMode,
};

/// A picture the draft names, as the caller opened it.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    /// The picture, upright.
    pub picture: Picture,
    /// What the person should know about the file, each a sentence: that
    /// its colour profile is not sRGB, for one.
    pub notes: Vec<String>,
}

/// The layer names of a draft, with what the laser does in each.
pub fn layers_of(draft: &Draft) -> Vec<(String, Operation)> {
    match (&draft.photo, &draft.trace) {
        (Some(photo), _) if draft.source == ember_core::job::SourceKind::Photo => {
            let operation = match photo.output {
                PhotoOutput::Dither => Operation::DitherEngrave,
                PhotoOutput::Grayscale => Operation::GrayscaleEngrave,
            };
            vec![("Photo".to_owned(), operation)]
        }
        (_, Some(trace)) if draft.source != ember_core::job::SourceKind::Text => match trace.mode {
            TraceMode::Outline => vec![(
                OutlineOptions::DEFAULT_LAYER.to_owned(),
                Operation::FillEngrave,
            )],
            TraceMode::Centreline => {
                vec![(
                    CentrelineOptions::DEFAULT_LAYER.to_owned(),
                    Operation::Score,
                )]
            }
            TraceMode::Tones => (1..=tone_count(trace))
                .map(|n| {
                    (
                        format!("{} {n}", TonesOptions::DEFAULT_LAYER),
                        Operation::FillEngrave,
                    )
                })
                .collect(),
        },
        _ => vec![(
            ember_text::lettering::DEFAULT_LAYER.to_owned(),
            Operation::FillEngrave,
        )],
    }
}

fn tone_count(trace: &TraceAdjust) -> u8 {
    trace
        .tones
        .clamp(ember_trace::tones::MIN_TONES, ember_trace::tones::MAX_TONES)
}

// ---------------------------------------------------------------------------
// Photos.

/// The turn of a photo, clockwise, in degrees.
fn rotation(adjust: &PhotoAdjust) -> f64 {
    f64::from(adjust.quarter_turns % 4) * 90.0 + adjust.straighten_deg
}

/// The photo pipeline's settings for a draft's adjustments, for a picture
/// of `source` pixels.
///
/// The crop is given in fractions of the picture as it was opened; the
/// pipeline takes it in the turned picture. Its centre is carried through
/// the turn, and a quarter turn exchanges its sides.
pub fn photo_settings(adjust: &PhotoAdjust, source: PixelSize) -> Settings {
    let rotate_deg = rotation(adjust);
    let crop_px = adjust.crop.and_then(|crop| {
        let (w, h) = (f64::from(source.width), f64::from(source.height));
        let (cx, cy) = (
            (crop.x + crop.width / 2.0) * w,
            (crop.y + crop.height / 2.0) * h,
        );
        let (cw, ch) = (crop.width * w, crop.height * h);
        let (cw, ch) = if adjust.quarter_turns % 2 == 1 {
            (ch, cw)
        } else {
            (cw, ch)
        };
        // The centre, moved from the picture's own frame into the frame of
        // the box that holds it once turned.
        let radians = rotate_deg.to_radians();
        let (sin, cos) = (libm::sin(radians), libm::cos(radians));
        let (ox, oy) = (cx - w / 2.0, cy - h / 2.0);
        let (view_w, view_h) = (w * cos.abs() + h * sin.abs(), w * sin.abs() + h * cos.abs());
        let (tx, ty) = (
            ox * cos - oy * sin + view_w / 2.0,
            ox * sin + oy * cos + view_h / 2.0,
        );
        (cw > 0.0 && ch > 0.0).then_some(Crop {
            x: (tx - cw / 2.0).max(0.0),
            y: (ty - ch / 2.0).max(0.0),
            width: cw.min(view_w),
            height: ch.min(view_h),
        })
    });
    let mut dither = Dither::new(adjust.dither_method);
    dither.halftone_angle_deg = adjust.halftone_angle_deg;
    dither.halftone_per_cm = adjust.halftone_lines_per_cm;
    Settings {
        frame: Frame {
            rotate_deg,
            crop_px,
            fit: Fit::Stretch,
        },
        tone: Tone {
            exposure_stops: adjust.exposure,
            contrast: adjust.contrast,
            local_contrast: adjust.local_contrast,
            sharpen: adjust.sharpen,
            ..Tone::default()
        },
        inversion: match adjust.invert {
            Invert::Auto => Inversion::Auto,
            Invert::Yes => Inversion::On,
            Invert::No => Inversion::Off,
        },
        dither,
    }
}

/// The side of the mask a photo is marked on: the brush need not be
/// finer, and the pipeline stretches it over the picture.
const MASK_PX: u32 = 512;

/// The subject marked by the brush, as a mask: 1 kept, 0 dropped. With a
/// stroke that keeps, everything else is dropped; with only strokes that
/// drop, everything else is kept.
fn mask(strokes: &[MaskStroke], size: PixelSize) -> Result<Option<LinearImage>> {
    if strokes.is_empty() {
        return Ok(None);
    }
    let longest = size.width.max(size.height).max(1);
    let scale = f64::from(MASK_PX.min(longest)) / f64::from(longest);
    let (w, h) = (
        (f64::from(size.width) * scale).round().max(1.0),
        (f64::from(size.height) * scale).round().max(1.0),
    );
    let start = if strokes.iter().any(|s| s.keep) {
        0.0
    } else {
        1.0
    };
    let mut image: LinearImage = Raster::new(w as u32, h as u32, start)?;
    for stroke in strokes {
        let radius = (stroke.radius * w).max(0.5);
        let value = if stroke.keep { 1.0 } else { 0.0 };
        let points: Vec<(f64, f64)> = stroke.points.iter().map(|p| (p.x * w, p.y * h)).collect();
        let segments: Vec<((f64, f64), (f64, f64))> = match points.as_slice() {
            [] => Vec::new(),
            [one] => vec![(*one, *one)],
            many => many.windows(2).map(|pair| (pair[0], pair[1])).collect(),
        };
        for (a, b) in segments {
            let (left, right) = (a.0.min(b.0) - radius, a.0.max(b.0) + radius);
            let (top, bottom) = (a.1.min(b.1) - radius, a.1.max(b.1) + radius);
            for y in (top.floor().max(0.0) as u32)..(bottom.ceil().min(h) as u32) {
                for x in (left.floor().max(0.0) as u32)..(right.ceil().min(w) as u32) {
                    let p = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                    if distance_to_segment(p, a, b) <= radius
                        && let Some(pixel) = image.get_mut(x, y)
                    {
                        *pixel = value;
                    }
                }
            }
        }
    }
    Ok(Some(image))
}

fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx - p.0, a.1 + t * dy - p.1);
    (x * x + y * y).sqrt()
}

/// The photo as the pipeline takes it, with its mask.
pub fn photo_source(adjust: &PhotoAdjust, picture: &Picture) -> Result<Source> {
    let source = Source::new(picture);
    Ok(match mask(&adjust.mask, picture.size())? {
        Some(mask) => source.with_mask(&mask),
        None => source,
    })
}

/// The width over the height of a photo once framed.
pub fn photo_aspect(adjust: &PhotoAdjust, picture: &Picture) -> f64 {
    let settings = photo_settings(adjust, picture.size());
    let (width, height) = settings.frame.kept_size(picture.size());
    width / height.max(f64::MIN_POSITIVE)
}

/// A photo's raster for the laser.
pub fn photo_raster<W: Warp + ?Sized>(
    adjust: &PhotoAdjust,
    picture: &Picture,
    warp: &W,
    target: &Target,
) -> Result<BurnRaster> {
    let source = photo_source(adjust, picture)?;
    ember_photo::process(
        &source,
        &photo_settings(adjust, picture.size()),
        warp,
        target,
    )
}

// ---------------------------------------------------------------------------
// Traces.

/// A picture made ready for tracing: the page straightened, the light
/// evened out.
pub struct Prepared {
    /// The picture as it will be traced.
    pub source: TraceSource,
}

/// The corners of the page in the picture's pixels.
fn corners_px(corners: &[crate::draft::Point; 4], size: PixelSize) -> Corners {
    let (w, h) = (f64::from(size.width), f64::from(size.height));
    corners.map(|c| VPoint::new(c.x * w, c.y * h))
}

/// The width over the height of the artwork a trace makes.
pub fn trace_aspect(adjust: &TraceAdjust, picture: &Picture) -> Result<f64> {
    let size = match &adjust.corners {
        Some(corners) => page_size(&corners_px(corners, picture.size()), None)?,
        None => picture.size(),
    };
    Ok(f64::from(size.width) / f64::from(size.height.max(1)))
}

/// The corners of the page in a photographed drawing, clockwise from top
/// left, in fractions of the picture's width and height; `None` if no page
/// is found, as when the page fills the picture.
pub fn find_page(picture: &Picture) -> Option<[crate::draft::Point; 4]> {
    let source = TraceSource::new(picture, Ink::Dark);
    let guess = ember_trace::page::find_page(&source)?;
    let size = picture.size();
    let (w, h) = (f64::from(size.width.max(1)), f64::from(size.height.max(1)));
    Some(guess.corners.map(|corner| crate::draft::Point {
        x: corner.x / w,
        y: corner.y / h,
    }))
}

/// How many pixels round a straightened page are made background: part
/// page and part desk (the same as `emberline-cli trace`).
const TRIM_PX: u32 = 2;

/// Prepares `picture` for tracing as `adjust` asks.
pub fn prepare(adjust: &TraceAdjust, picture: &Picture) -> Result<Prepared> {
    // A background that is taken away is found from the picture's edge,
    // light or dark; otherwise the ink is dark on a light page.
    let ink = if adjust.remove_background {
        suggest_ink(picture)
    } else {
        Ink::Dark
    };
    let mut source = TraceSource::new(picture, ink);
    if let Some(corners) = &adjust.corners {
        let corners = corners_px(corners, picture.size());
        let size = page_size(&corners, None)?;
        source = trimmed(&straighten(&source, &corners, size)?, TRIM_PX);
    }
    if adjust.flatten > 0.0 {
        let mut options = FlattenOptions::for_picture(source.width(), source.height());
        // The strength sets how finely the light is followed: a strong
        // flattening follows it in smaller tiles.
        let shrink = 1.0 - 0.5 * adjust.flatten.clamp(0.0, 1.0);
        options.tile_px = ((f64::from(options.tile_px) * shrink).round() as u32).max(16);
        source = flatten(&source, &options)?.source;
    }
    Ok(Prepared { source })
}

/// The threshold a draft asks for.
fn threshold_of(adjust: &TraceAdjust, size: PixelSize) -> Threshold {
    match adjust.threshold {
        ThresholdChoice::Global => Threshold::Level {
            level: adjust.level.clamp(0.0, 1.0),
        },
        ThresholdChoice::Adaptive => match Threshold::adaptive_for(size.width, size.height) {
            Threshold::Adaptive { radius_px, .. } => Threshold::Adaptive {
                radius_px,
                // The level slider sets how faint a line is still found.
                sensitivity: (1.0 - adjust.level.clamp(0.0, 1.0)).clamp(0.05, 0.95),
            },
            other => other,
        },
    }
}

/// How far a traced edge may stray, in pixels: smoothing from 0 to 1 runs
/// from a tenth of a pixel to a pixel and a half, and sharper corners keep
/// it tighter.
fn tolerance_px(adjust: &TraceAdjust) -> f64 {
    let smooth = 0.1 + 1.4 * adjust.smoothing.clamp(0.0, 1.0);
    smooth * (1.0 - 0.5 * adjust.corner_sharpness.clamp(0.0, 1.0))
}

/// What a trace came to.
#[derive(Debug, Clone, PartialEq)]
pub struct Traced {
    /// The artwork, on the design page.
    pub art: VectorArt,
    /// The picture divided into ink and paper, for the preview; none for a
    /// multi-tone trace.
    pub divided: Option<Picture>,
    /// Where it is too fine for the laser: the picture marked, and the
    /// regions in millimetres with their widths.
    pub findings: Vec<Finding>,
}

/// Something too fine for the laser to hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finding {
    /// A stroke too thin, or a gap too narrow.
    pub thin_stroke: bool,
    /// Where, on the design page.
    pub at_mm: crate::draft::Rect,
    /// How wide it is.
    pub width_mm: f64,
}

/// Traces the picture as `adjust` asks, at `size_mm` on the page.
/// `min_feature_mm` is the smallest the laser holds: specks smaller are
/// dropped, and with `thicken` what is thinner is widened.
pub fn trace(
    adjust: &TraceAdjust,
    picture: &Picture,
    size_mm: Size,
    min_feature_mm: f64,
) -> Result<Traced> {
    let prepared = prepare(adjust, picture)?;
    let source = prepared.source;
    let speck = adjust.speck_mm.max(0.0).max(min_feature_mm * 0.5);
    let tolerance = Some(tolerance_px(adjust));
    if adjust.mode == TraceMode::Tones {
        let mut options = TonesOptions::new(size_mm, tone_count(adjust));
        options.min_feature_mm = speck;
        options.tolerance_px = tolerance;
        let traced = trace_tones(&source, &options)?;
        return Ok(Traced {
            art: traced.art,
            divided: None,
            findings: Vec::new(),
        });
    }
    let method = threshold_of(adjust, source.size());
    let divided = threshold(&source, method)?;
    let mut field: Field = divided.field;
    let mut findings = Vec::new();
    if adjust.mode == TraceMode::Outline && min_feature_mm > 0.0 {
        let options = FeatureOptions {
            size_mm,
            min_feature_mm,
        };
        if adjust.thicken {
            field = thicken(&field, &options, Thicken::Both)?.field;
        }
        let checked = check_features(&field, &options)?;
        findings = findings_of(&checked, size_mm);
    }
    let preview = Picture::Gray8(field.mask().map(|&ink| if ink { 0 } else { u8::MAX }));
    let art = match adjust.mode {
        TraceMode::Centreline => {
            let mut options = CentrelineOptions::new(size_mm);
            options.threshold = method;
            options.min_feature_mm = speck;
            options.tolerance_px = tolerance;
            trace_field_centreline(field, &options)?.art
        }
        _ => {
            let mut options = OutlineOptions::new(size_mm);
            options.threshold = method;
            options.min_feature_mm = speck;
            options.tolerance_px = tolerance;
            trace_field(field, &options)?.art
        }
    };
    Ok(Traced {
        art,
        divided: Some(preview),
        findings,
    })
}

/// The most places of each kind that are reported: past this, a picture is
/// too fine all over for a mark round each to help.
const MAX_FINDINGS: usize = 200;

/// The places the feature check marked, on the design page: each run of
/// touching pixels of a kind is one place, with the box round it. Its width
/// is the place's area over its length, the longer side of its box: for a
/// strip, which a thin place usually is, that is its width, near enough.
fn findings_of(checked: &ember_trace::feature::Checked, size_mm: Size) -> Vec<Finding> {
    let size_px = checked.field.size();
    let mm_per_px = size_mm.width.get() / f64::from(size_px.width.max(1));
    let mut found = Vec::new();
    for (thin_stroke, marked) in [(true, &checked.thin_strokes), (false, &checked.narrow_gaps)] {
        let (width, height) = (marked.width(), marked.height());
        let mut seen = vec![false; marked.as_slice().len()];
        let at = |x: u32, y: u32| (y as usize) * (width as usize) + x as usize;
        let mut places = 0;
        for y in 0..height {
            for x in 0..width {
                if seen[at(x, y)] || !marked.get(x, y).copied().unwrap_or(false) {
                    continue;
                }
                // One place: every marked pixel that touches it, corners
                // included.
                let (mut left, mut top, mut right, mut bottom) = (x, y, x, y);
                let mut area = 0u64;
                let mut stack = vec![(x, y)];
                seen[at(x, y)] = true;
                while let Some((px, py)) = stack.pop() {
                    area += 1;
                    left = left.min(px);
                    right = right.max(px);
                    top = top.min(py);
                    bottom = bottom.max(py);
                    for (dx, dy) in [
                        (-1i64, -1i64),
                        (0, -1),
                        (1, -1),
                        (-1, 0),
                        (1, 0),
                        (-1, 1),
                        (0, 1),
                        (1, 1),
                    ] {
                        let (nx, ny) = (i64::from(px) + dx, i64::from(py) + dy);
                        if nx < 0 || ny < 0 || nx >= i64::from(width) || ny >= i64::from(height) {
                            continue;
                        }
                        let (nx, ny) = (nx as u32, ny as u32);
                        if !seen[at(nx, ny)] && marked.get(nx, ny).copied().unwrap_or(false) {
                            seen[at(nx, ny)] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
                places += 1;
                if places > MAX_FINDINGS {
                    continue;
                }
                let (box_w, box_h) = (right - left + 1, bottom - top + 1);
                let length = f64::from(box_w.max(box_h));
                found.push(Finding {
                    thin_stroke,
                    at_mm: crate::draft::Rect {
                        x: f64::from(left) * mm_per_px,
                        y: f64::from(top) * mm_per_px,
                        width: f64::from(box_w) * mm_per_px,
                        height: f64::from(box_h) * mm_per_px,
                    },
                    width_mm: area as f64 / length * mm_per_px,
                });
            }
        }
    }
    found
}

// ---------------------------------------------------------------------------
// Text.

/// The size lettering is first set at, to find its shape. It is then
/// scaled to the design, which keeps every layout to one rule: the width or
/// height given is the width or height of the ink.
const NOMINAL_CAP_MM: f64 = 10.0;

/// The font a draft names: a bundled one, or one of `installed`.
pub fn font_of(adjust: &TextAdjust, installed: &dyn InstalledFonts) -> Result<Font> {
    crate::fonts::font_of(&adjust.font, installed)
}

fn spacing(adjust: &TextAdjust) -> Spacing {
    Spacing {
        // Thousandths of the letter height, and Spacing is in ems: a
        // capital is about seven tenths of an em.
        letter: adjust.letter_spacing / 1000.0 * 0.7,
        ..Spacing::default()
    }
}

/// The text of `item`: the text itself, or the `item`th name of a batch
/// (the first when none is given).
pub fn text_of(adjust: &TextAdjust, item: Option<usize>) -> Option<String> {
    match adjust.mode {
        TextMode::Batch => {
            let names: Vec<&String> = adjust
                .names
                .iter()
                .filter(|n| !n.trim().is_empty())
                .collect();
            names.get(item.unwrap_or(0)).map(|n| n.trim().to_owned())
        }
        _ => {
            let text = adjust.text.trim();
            (!text.is_empty()).then(|| text.to_owned())
        }
    }
}

/// The lettering of one text at the nominal size.
fn nominal(adjust: &TextAdjust, text: &str, font: &Font) -> Result<Lettering> {
    let size = TextSize::CapHeight(Mm::new(NOMINAL_CAP_MM));
    if adjust.mode == TextMode::Monogram {
        return Monogram::traditional(text, Sizing::of(size)).set(font);
    }
    let mut straight = Straight::new(text, Sizing::of(size));
    straight.align = match adjust.align {
        TextAlign::Left => Align::Left,
        TextAlign::Center => Align::Center,
        TextAlign::Right => Align::Right,
    };
    if adjust.line_spacing.is_finite() && adjust.line_spacing > 0.0 {
        straight.line_spacing = adjust.line_spacing;
    }
    straight.spacing = spacing(adjust);
    let flat = straight.set(font)?;
    let one_line = !text.contains('\n');
    match adjust.layout {
        TextLayout::Straight => Ok(flat),
        _ if !one_line || adjust.mode == TextMode::Batch => Ok(flat),
        TextLayout::Arc => {
            let width = flat.ink().map_or(1.0, |ink| ink.width());
            let bend = adjust.arc_deg.abs().clamp(10.0, 350.0);
            let radius = width / bend.to_radians();
            let mut arc = Arc::new(text, Mm::new(radius), size);
            arc.side = if adjust.arc_deg >= 0.0 {
                Side::Top
            } else {
                Side::Bottom
            };
            arc.spacing = spacing(adjust);
            arc.set(font)
        }
        TextLayout::Circle => {
            let width = flat.ink().map_or(1.0, |ink| ink.width());
            // Over the top half of the circle.
            let diameter = 2.0 * width / std::f64::consts::PI;
            let mut circle = Circle::new(text, Mm::new(diameter.max(NOMINAL_CAP_MM * 3.0)), size);
            circle.spacing = spacing(adjust);
            circle.set(font)
        }
    }
}

/// The width over the height of a text's ink.
pub fn text_aspect(
    adjust: &TextAdjust,
    installed: &dyn InstalledFonts,
    item: Option<usize>,
) -> Result<Option<f64>> {
    let Some(text) = text_of(adjust, item) else {
        return Ok(None);
    };
    let font = font_of(adjust, installed)?;
    if adjust.mode == TextMode::Batch {
        // Every name of a batch is set in a slot of one size.
        let batch = batch_fitted(adjust, &font, Mm::new(100.0))?;
        let slot = batch.slot;
        return Ok(Some(
            slot.width.get() / slot.height.get().max(f64::MIN_POSITIVE),
        ));
    }
    let _ = &text;
    let lettering = nominal(adjust, &text, &font)?;
    Ok(lettering
        .ink()
        .map(|ink| ink.width() / ink.height().max(f64::MIN_POSITIVE)))
}

fn batch_fitted(adjust: &TextAdjust, font: &Font, width: Mm) -> Result<ember_text::batch::Fitted> {
    let names: Vec<String> = adjust
        .names
        .iter()
        .map(|n| n.trim().to_owned())
        .filter(|n| !n.is_empty())
        .collect();
    let mut batch = Batch::new(names, width);
    batch.spacing = spacing(adjust);
    batch.set(font)
}

/// One text's artwork at `size_mm`, in a layer called `Text`: the text
/// itself, or the `item`th name of a batch.
pub fn text_art(
    adjust: &TextAdjust,
    installed: &dyn InstalledFonts,
    item: Option<usize>,
    size_mm: Size,
) -> Result<VectorArt> {
    let font = font_of(adjust, installed)?;
    let page = Page::default();
    if adjust.mode == TextMode::Batch {
        let fitted = batch_fitted(adjust, &font, size_mm.width)?;
        let index = item.unwrap_or(0);
        let named = fitted.names.get(index).ok_or_else(|| {
            Error::invalid(
                "text",
                "names",
                "there is no name at that place in the list",
            )
        })?;
        // The slot is the design; every name sits in it at its own origin.
        return named.lettering.place(fitted.slot, named.origin, &page);
    }
    let text = text_of(adjust, item)
        .ok_or_else(|| Error::invalid("text", "text", "type the text to engrave"))?;
    let lettering = nominal(adjust, &text, &font)?;
    let ink = lettering.ink().ok_or_else(|| {
        Error::invalid(
            "text",
            "text",
            "there is nothing to engrave: the text has no visible characters",
        )
    })?;
    let scale = size_mm.width.get() / ink.width();
    let origin = VPoint::new(-ink.min.x * scale, -ink.min.y * scale);
    let scaled = Lettering {
        paths: lettering
            .paths
            .iter()
            .map(|path| {
                path.map_points(|point| VPoint::new(point.x * scale, point.y * scale) + origin)
            })
            .collect(),
        ..lettering
    };
    let size = Size::new(size_mm.width.get(), ink.height() * scale);
    scaled.place(size, VPoint::new(0.0, 0.0), &page)
}

/// Every name of a batch, each with its artwork at `size_mm`.
pub fn batch_art(
    adjust: &TextAdjust,
    installed: &dyn InstalledFonts,
    size_mm: Size,
) -> Result<Vec<(String, VectorArt)>> {
    let font = font_of(adjust, installed)?;
    let fitted = batch_fitted(adjust, &font, size_mm.width)?;
    let page = Page::default();
    fitted
        .names
        .iter()
        .map(|named| {
            Ok((
                named.name.clone(),
                named.lettering.place(fitted.slot, named.origin, &page)?,
            ))
        })
        .collect()
}

/// A batch as one sheet, `columns` names side by side.
pub fn batch_sheet(
    adjust: &TextAdjust,
    installed: &dyn InstalledFonts,
    size_mm: Size,
) -> Result<VectorArt> {
    let font = font_of(adjust, installed)?;
    let fitted = batch_fitted(adjust, &font, size_mm.width)?;
    let grid = ember_text::batch::Grid {
        columns: usize::try_from(adjust.sheet_columns.max(1)).unwrap_or(1),
        ..ember_text::batch::Grid::default()
    };
    fitted.sheet(&grid, &Page::default())
}

/// The pitch a raster for a design `size_mm` is drawn on, for a preview
/// whose longer side is `longest_px`.
pub fn preview_interval(size_mm: Size, longest_px: u32) -> Result<LineInterval> {
    let longest = size_mm.width.get().max(size_mm.height.get());
    LineInterval::new(Mm::new(longest / f64::from(longest_px.max(1))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::{Point, Rect};
    use crate::fonts::NoInstalledFonts;

    #[test]
    fn a_quarter_turn_exchanges_the_crop_and_keeps_its_centre() {
        let adjust = PhotoAdjust {
            crop: Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 0.5,
                height: 0.5,
            }),
            quarter_turns: 1,
            ..PhotoAdjust::default()
        };
        let settings = photo_settings(&adjust, PixelSize::new(400, 200));
        assert_eq!(settings.frame.rotate_deg, 90.0);
        let crop = settings.frame.crop_px.unwrap();
        // The top-left quarter of a 400 by 200 picture, turned clockwise,
        // is the top-right of a 200 by 400 one.
        assert!((crop.x - 100.0).abs() < 1e-6, "{crop:?}");
        assert!((crop.y - 0.0).abs() < 1e-6, "{crop:?}");
        assert!((crop.width - 100.0).abs() < 1e-6 && (crop.height - 200.0).abs() < 1e-6);
    }

    #[test]
    fn a_mask_keeps_what_is_brushed_in_and_drops_what_is_brushed_out() {
        let keep = MaskStroke {
            keep: true,
            radius: 0.1,
            points: vec![Point { x: 0.5, y: 0.5 }],
        };
        let image = mask(std::slice::from_ref(&keep), PixelSize::new(100, 100))
            .unwrap()
            .unwrap();
        assert_eq!(*image.get(50, 50).unwrap(), 1.0);
        assert_eq!(*image.get(2, 2).unwrap(), 0.0);
        let drop = MaskStroke {
            keep: false,
            ..keep
        };
        let image = mask(&[drop], PixelSize::new(100, 100)).unwrap().unwrap();
        assert_eq!(*image.get(50, 50).unwrap(), 0.0);
        assert_eq!(*image.get(2, 2).unwrap(), 1.0);
        assert!(mask(&[], PixelSize::new(10, 10)).unwrap().is_none());
    }

    #[test]
    fn each_thin_place_is_found_on_its_own() {
        // Two hairlines a pixel wide, far apart, on a 10 mm picture of 100
        // pixels: two places, each 0.1 mm wide.
        let picture = Picture::Gray8(
            ember_core::raster::Raster::from_fn(100, 100, |x, y| {
                if (x == 20 || x == 70) && (10..90).contains(&y) {
                    0
                } else {
                    255
                }
            })
            .unwrap(),
        );
        let adjust = TraceAdjust::default();
        let traced = trace(&adjust, &picture, Size::new(10.0, 10.0), 0.3).unwrap();
        let thin: Vec<&Finding> = traced.findings.iter().filter(|f| f.thin_stroke).collect();
        assert_eq!(thin.len(), 2, "{:?}", traced.findings);
        for finding in thin {
            assert!(finding.width_mm <= 0.3, "{finding:?}");
            assert!(finding.at_mm.height > 5.0, "{finding:?}");
        }
    }

    #[test]
    fn text_is_set_to_the_width_asked_for_in_every_layout() {
        for layout in [TextLayout::Straight, TextLayout::Arc, TextLayout::Circle] {
            let adjust = TextAdjust {
                text: "Grace".to_owned(),
                layout,
                ..TextAdjust::default()
            };
            let aspect = text_aspect(&adjust, &NoInstalledFonts, None)
                .unwrap()
                .unwrap();
            let art = text_art(
                &adjust,
                &NoInstalledFonts,
                None,
                Size::new(60.0, 60.0 / aspect),
            )
            .unwrap();
            assert!((art.size_mm.width.get() - 60.0).abs() < 1e-6, "{layout:?}");
            assert!(
                (art.size_mm.height.get() - 60.0 / aspect).abs() < 1e-3,
                "{layout:?}"
            );
        }
    }

    #[test]
    fn a_batch_sets_every_name_in_a_slot_of_one_size() {
        let adjust = TextAdjust {
            mode: TextMode::Batch,
            names: vec!["Ada".to_owned(), " ".to_owned(), "Grace Hopper".to_owned()],
            ..TextAdjust::default()
        };
        let all = batch_art(&adjust, &NoInstalledFonts, Size::new(50.0, 20.0)).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].1.size_mm, all[1].1.size_mm);
        assert_eq!(text_of(&adjust, Some(1)).as_deref(), Some("Grace Hopper"));
    }
}
