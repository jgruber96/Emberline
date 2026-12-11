//! Outline tracing: a picture in, filled shapes out.
//!
//! This is the whole of brief section 4.1's "outline trace" in one call:
//! threshold, cleanup, contours, fitting, and the step from pixels to
//! millimetres. Each step is also public on its own, for a live preview
//! that shows the thresholded bitmap before anything is traced.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::vector::{Contour, Path, Point, VectorArt, VectorLayer};

use crate::contour::{Contours, follow};
use crate::crossing;
use crate::field::Field;
use crate::fit::{FitOptions, fit_closed, plain_closed};
use crate::region::{Cleaned, clean};
use crate::source::Source;
use crate::threshold::{Threshold, threshold};

/// How a picture is traced to filled shapes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutlineOptions {
    /// How ink is told from paper.
    pub threshold: Threshold,
    /// The size the whole picture is to have when engraved. The artwork
    /// comes out in millimetres at this size.
    pub size_mm: Size,
    /// The smallest thing worth keeping, in millimetres: the laser's
    /// effective spot. Specks of ink and pinholes that fit in a square of
    /// this side are removed. Zero keeps everything.
    pub min_feature_mm: f64,
    /// How far the traced edge may stray from the edge in the picture, in
    /// pixels. `None` chooses from the picture: a fifth of a pixel for an
    /// anti-aliased one ([`SOFT_TOLERANCE_PX`]), two thirds of one for a
    /// hard-edged bitmap ([`HARD_TOLERANCE_PX`]), whose edges are known no
    /// better.
    pub tolerance_px: Option<f64>,
    /// The name of the layer the shapes go in.
    pub layer_name: String,
}

impl OutlineOptions {
    /// The name the layer has unless another is given.
    pub const DEFAULT_LAYER: &'static str = "Outline";

    /// Options for a picture engraved at `size_mm`, with everything else as
    /// it usually is: an automatic threshold, nothing removed, and a
    /// tolerance chosen from the picture.
    pub fn new(size_mm: Size) -> Self {
        Self {
            threshold: Threshold::Auto,
            size_mm,
            min_feature_mm: 0.0,
            tolerance_px: None,
            layer_name: Self::DEFAULT_LAYER.to_owned(),
        }
    }

    fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.scope("size_mm", |p| {
            p.require_positive("width", self.size_mm.width.get());
            p.require_positive("height", self.size_mm.height.get());
        });
        problems.require_non_negative("min_feature_mm", self.min_feature_mm);
        if let Some(tolerance) = self.tolerance_px {
            problems.require_positive("tolerance_px", tolerance);
        }
        problems.require_text("layer_name", &self.layer_name);
        problems.finish("outline options")
    }
}

/// What an outline trace found, beside the artwork.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutlineReport {
    /// The lightness that divided ink from paper, when one level was used.
    pub level: Option<f64>,
    /// What the cleanup pass removed.
    pub cleaned: Cleaned,
    /// How many shapes there are.
    pub shapes: usize,
    /// How many holes they have between them.
    pub holes: usize,
    /// How many lines and curves the artwork is made of: its node count.
    pub segments: usize,
    /// The tolerance that was used, in pixels.
    pub tolerance_px: f64,
    /// The size of one pixel of the picture when engraved, across and down.
    pub pixel_mm: [f64; 2],
}

/// The result of an outline trace.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// The shapes, in millimetres, in one filled layer.
    pub art: VectorArt,
    /// What was found on the way.
    pub report: OutlineReport,
}

/// The tolerance for a hard-edged bitmap, in pixels. The edge of such a
/// picture is known to half a pixel either way and no better: the true edge
/// passes somewhere between the centre of an ink pixel and the centre of the
/// paper pixel beside it. So half a pixel is the least that lets the true
/// shape through at all, and a little more is needed to find it.
pub const HARD_TOLERANCE_PX: f64 = 0.65;

/// The tolerance for a fully anti-aliased picture, in pixels.
pub const SOFT_TOLERANCE_PX: f64 = 0.2;

/// The tolerance for a picture whose edges are `softness` soft (0 for a
/// bitmap, 1 for a fully anti-aliased picture).
pub(crate) fn tolerance_for(softness: f64) -> f64 {
    HARD_TOLERANCE_PX - (HARD_TOLERANCE_PX - SOFT_TOLERANCE_PX) * softness.clamp(0.0, 1.0)
}

/// How much rounding of a corner is forgiven, in pixels: what a little blur
/// or anti-aliasing does to one.
pub(crate) const CORNER_RADIUS_PX: f64 = 1.0;

/// Traces `source` to filled shapes.
pub fn trace_outline(source: &Source, options: &OutlineOptions) -> Result<Outline> {
    options.validate()?;
    let thresholded = threshold(source, options.threshold)?;
    let mut outline = trace_field(thresholded.field, options)?;
    outline.report.level = thresholded.level;
    Ok(outline)
}

/// Traces a picture that has already been divided into ink and paper. The
/// threshold in `options` is not used.
pub fn trace_field(mut field: Field, options: &OutlineOptions) -> Result<Outline> {
    options.validate()?;
    let (width, height) = (f64::from(field.width()), f64::from(field.height()));
    let pixel_mm = [
        options.size_mm.width.get() / width,
        options.size_mm.height.get() / height,
    ];
    // A speck is judged by the smaller of a pixel's two sides, so that
    // nothing larger than the feature size is ever removed.
    let speck_px = options.min_feature_mm / pixel_mm[0].min(pixel_mm[1]);
    let (regions, cleaned) = clean(&mut field, speck_px);
    let contours = follow(&field, &regions);
    let tolerance_px = options
        .tolerance_px
        .unwrap_or_else(|| tolerance_for(contours.softness));
    let paths = fit_shapes(&contours, tolerance_px, |contour| {
        onto_page(contour, pixel_mm, options.size_mm)
    });
    let report = OutlineReport {
        level: None,
        cleaned,
        shapes: paths.len(),
        holes: paths.iter().map(|path| path.contours.len() - 1).sum(),
        segments: paths.iter().map(Path::segment_count).sum(),
        tolerance_px,
        pixel_mm,
    };
    let art = VectorArt {
        size_mm: options.size_mm,
        layers: vec![VectorLayer {
            name: options.layer_name.clone(),
            operation: Operation::FillEngrave,
            paths,
        }],
    };
    art.validate()?;
    Ok(Outline { art, report })
}

/// A fitted contour, in pixels, as it goes into the artwork: in millimetres,
/// and on the page.
///
/// A shape that runs off the picture is closed along its edge, and a curve
/// fitted there may bulge a hair past it. Only then are the contour's
/// points held to the page: a curve's handles may lie outside the page
/// while the curve itself does not, and are left alone.
pub(crate) fn onto_page(contour: Contour, pixel_mm: [f64; 2], page: Size) -> Contour {
    let (width, height) = (page.width.get(), page.height.get());
    let placed =
        contour.map_points(|point| Point::new(point.x * pixel_mm[0], point.y * pixel_mm[1]));
    let bounds = placed.bounds();
    let on_page = bounds.min.x >= 0.0
        && bounds.min.y >= 0.0
        && bounds.max.x <= width
        && bounds.max.y <= height;
    if on_page {
        placed
    } else {
        placed.map_points(|point| Point::new(point.x.clamp(0.0, width), point.y.clamp(0.0, height)))
    }
}

/// Fits a path to each shape of `contours`, and puts every contour through
/// `place`, which takes it from pixels to where it belongs.
///
/// Each contour is fitted on its own, and does not cross itself (see
/// [`fit_closed`]). Two contours closer together than the tolerance can
/// still be fitted across each other: two shapes a hair apart, or a hole
/// near its outline. So the layer is then checked as a whole, and kept
/// apart as [`apart`] says.
pub(crate) fn fit_shapes(
    contours: &Contours,
    tolerance_px: f64,
    place: impl Fn(Contour) -> Contour,
) -> Vec<Path> {
    let fit = FitOptions {
        tolerance: tolerance_px,
        corner_radius: CORNER_RADIUS_PX,
        on_edge: true,
    };
    // Every contour that can be fitted, in order: each shape's outline,
    // then its holes.
    let mut fitted = Vec::new();
    for (index, shape) in contours.shapes.iter().enumerate() {
        for (order, points) in std::iter::once(&shape.outline)
            .chain(&shape.holes)
            .enumerate()
        {
            if let Some(contour) = fit_closed(points, &fit) {
                fitted.push(Fitted {
                    shape: index,
                    hole: order > 0,
                    points,
                    contour,
                    plain: Plain::Fitted,
                });
            }
        }
    }
    apart(&mut fitted, &fit);

    let mut paths: Vec<Path> = Vec::with_capacity(contours.shapes.len());
    let mut current = None;
    for each in fitted {
        let placed = place(each.contour);
        if !each.hole {
            // The outline runs clockwise and encloses something, or the
            // shape is nothing a laser could show.
            current = (placed.signed_area() > 0.0).then_some(each.shape);
            if current.is_some() {
                paths.push(Path::new(vec![placed]));
            }
        } else if current == Some(each.shape) && placed.signed_area() < 0.0 {
            // A hole runs the other way.
            paths.last_mut().expect("its outline").contours.push(placed);
        }
    }
    paths
}

/// How plainly a contour is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Plain {
    /// Fitted with lines and curves.
    Fitted,
    /// Straight lines that keep closer to the points than the tolerance.
    Thinned,
    /// A straight line from each point to the next.
    Every,
}

/// One contour of a layer as it is being fitted.
struct Fitted<'a> {
    /// The shape it belongs to, and whether it is one of the shape's holes.
    shape: usize,
    hole: bool,
    /// The points it was traced from, and the contour so far.
    points: &'a [Point],
    contour: Contour,
    plain: Plain,
}

/// Mends the contours of a layer that cross each other.
///
/// Of two contours that cross, the one with more left to give gives way:
/// it is drawn more plainly, as straight lines that keep closer to its
/// points (see [`plain_closed`]); between two that have as much, the
/// smaller, since a speck beside a letter matters less than the letter.
/// That goes on until nothing crosses. It must end: the points of two
/// contours never cross, being traced from different edges, and once every
/// contour that crosses another is drawn through every one of its points,
/// none does.
fn apart(fitted: &mut [Fitted], fit: &FitOptions) {
    loop {
        let contours: Vec<&Contour> = fitted.iter().map(|each| &each.contour).collect();
        let mut gives_way = vec![false; fitted.len()];
        for (a, b) in crossing::crossing_each_other(&contours) {
            let give = |index: usize| {
                (
                    fitted[index].plain,
                    fitted[index].contour.signed_area().abs(),
                )
            };
            let (first, second) = (give(a), give(b));
            let index = if first.0 != second.0 {
                if first.0 < second.0 { a } else { b }
            } else if first.1 <= second.1 {
                a
            } else {
                b
            };
            if fitted[index].plain != Plain::Every {
                gives_way[index] = true;
            }
        }
        if !gives_way.contains(&true) {
            return;
        }
        for (each, _) in fitted.iter_mut().zip(gives_way).filter(|(_, give)| *give) {
            each.plain = if each.plain == Plain::Fitted {
                Plain::Thinned
            } else {
                Plain::Every
            };
            if let Some(contour) = plain_closed(each.points, fit, each.plain == Plain::Every) {
                each.contour = contour;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Ink;
    use ember_core::raster::{Picture, Raster};

    /// A black square of `side` pixels in the middle of a white picture.
    fn square_picture(size: u32, side: u32) -> Picture {
        let from = (size - side) / 2;
        Picture::Gray8(
            Raster::from_fn(size, size, |x, y| {
                let inside = (from..from + side).contains(&x) && (from..from + side).contains(&y);
                if inside { 0 } else { 255 }
            })
            .unwrap(),
        )
    }

    #[test]
    fn a_square_comes_out_in_millimetres() {
        let source = Source::new(&square_picture(100, 60), Ink::Dark);
        // A hundred pixels across fifty millimetres: half a millimetre each.
        let options = OutlineOptions::new(Size::new(50.0, 50.0));
        let outline = trace_outline(&source, &options).unwrap();
        assert_eq!(outline.report.pixel_mm, [0.5, 0.5]);
        assert_eq!(outline.report.level, Some(0.5));
        assert_eq!(
            (outline.report.shapes, outline.report.holes),
            (1, 0),
            "{:?}",
            outline.report
        );
        assert_eq!(outline.report.segments, 4);
        assert_eq!(outline.report.tolerance_px, HARD_TOLERANCE_PX);
        let art = &outline.art;
        assert_eq!(art.size_mm, Size::new(50.0, 50.0));
        assert_eq!(art.layers.len(), 1);
        assert_eq!(art.layers[0].name, "Outline");
        assert_eq!(art.layers[0].operation, Operation::FillEngrave);
        let bounds = art.bounds().unwrap();
        for (found, expected) in [
            (bounds.min.x, 10.0),
            (bounds.min.y, 10.0),
            (bounds.max.x, 40.0),
            (bounds.max.y, 40.0),
        ] {
            assert!((found - expected).abs() < 1e-6, "{bounds:?}");
        }
        let contour = &art.layers[0].paths[0].contours[0];
        assert!((contour.signed_area() - 900.0).abs() < 1e-6);
    }

    #[test]
    fn specks_smaller_than_the_feature_size_are_left_out() {
        let mut image = match square_picture(100, 60) {
            Picture::Gray8(image) => image,
            _ => unreachable!(),
        };
        // A speck two pixels across, which is one millimetre here.
        for (x, y) in [(5, 5), (6, 5), (5, 6), (6, 6)] {
            image[(x, y)] = 0;
        }
        let source = Source::new(&Picture::Gray8(image), Ink::Dark);
        let mut options = OutlineOptions::new(Size::new(50.0, 50.0));
        let kept = trace_outline(&source, &options).unwrap();
        assert_eq!(kept.report.shapes, 2);
        options.min_feature_mm = 1.0;
        let cleaned = trace_outline(&source, &options).unwrap();
        assert_eq!(cleaned.report.shapes, 1);
        assert_eq!(cleaned.report.cleaned.specks_removed, 1);
        // Just under its size, it stays.
        options.min_feature_mm = 0.99;
        assert_eq!(trace_outline(&source, &options).unwrap().report.shapes, 2);
    }

    #[test]
    fn a_blank_picture_traces_to_an_empty_layer() {
        let blank = Picture::Gray8(Raster::new(20, 20, 255u8).unwrap());
        let outline = trace_outline(
            &Source::new(&blank, Ink::Dark),
            &OutlineOptions::new(Size::new(10.0, 10.0)),
        )
        .unwrap();
        assert_eq!(outline.report.shapes, 0);
        assert_eq!(outline.art.layers.len(), 1);
        assert!(outline.art.layers[0].paths.is_empty());
    }

    #[test]
    fn a_shape_that_fills_the_picture_stays_on_the_page() {
        let black = Picture::Gray8(Raster::new(40, 30, 0u8).unwrap());
        let outline = trace_outline(
            &Source::new(&black, Ink::Dark),
            &OutlineOptions {
                threshold: Threshold::Level { level: 0.5 },
                ..OutlineOptions::new(Size::new(20.0, 15.0))
            },
        )
        .unwrap();
        assert_eq!(outline.report.shapes, 1);
        let bounds = outline.art.bounds().unwrap();
        assert!(bounds.min.x >= 0.0 && bounds.min.y >= 0.0);
        assert!(bounds.max.x <= 20.0 && bounds.max.y <= 15.0);
        assert!(bounds.width() > 19.9 && bounds.height() > 14.9);
    }

    #[test]
    fn a_curve_keeps_handles_that_lie_off_the_page() {
        let page = Size::new(10.0, 10.0);
        // An arch whose handles reach above the page while it stays on it:
        // its top is at three quarters of their height.
        let arch = Contour::new(Point::new(2.0, 4.0)).cubic_to(
            Point::new(2.0, -1.0),
            Point::new(8.0, -1.0),
            Point::new(8.0, 4.0),
        );
        assert!(arch.bounds().min.y > 0.0);
        assert_eq!(onto_page(arch.clone(), [1.0, 1.0], page), arch);
        // Pixels become millimetres on the way.
        let half = onto_page(arch.clone(), [0.5, 0.25], page);
        assert_eq!(half.start, Point::new(1.0, 1.0));

        // One that does leave the page is held to it, handles and all.
        let high = arch.map_points(|point| Point::new(point.x, point.y - 2.0));
        assert!(high.bounds().min.y < 0.0);
        let held = onto_page(high, [1.0, 1.0], page);
        assert!(held.bounds().min.y >= 0.0);
        assert!(held.points().all(|point| point.y >= 0.0));
    }

    #[test]
    fn light_ink_is_traced_as_readily() {
        let negative = match square_picture(100, 60) {
            Picture::Gray8(image) => Picture::Gray8(image.map(|&value| 255 - value)),
            _ => unreachable!(),
        };
        let outline = trace_outline(
            &Source::new(&negative, Ink::Light),
            &OutlineOptions::new(Size::new(50.0, 50.0)),
        )
        .unwrap();
        assert_eq!(outline.report.shapes, 1);
        assert_eq!(outline.report.segments, 4);
    }

    #[test]
    fn options_are_checked_and_read_as_json() {
        let source = Source::new(&square_picture(20, 10), Ink::Dark);
        let bad = OutlineOptions {
            size_mm: Size::new(0.0, 10.0),
            min_feature_mm: -1.0,
            tolerance_px: Some(0.0),
            layer_name: " ".to_owned(),
            threshold: Threshold::Auto,
        };
        let error = trace_outline(&source, &bad).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "size_mm.width",
                "min_feature_mm",
                "tolerance_px",
                "layer_name"
            ]
        );

        let options = OutlineOptions::new(Size::new(40.0, 30.0));
        let json = serde_json::to_value(&options).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "threshold": { "method": "auto" },
                "size_mm": { "width": 40.0, "height": 30.0 },
                "min_feature_mm": 0.0,
                "tolerance_px": null,
                "layer_name": "Outline"
            })
        );
        assert_eq!(
            serde_json::from_value::<OutlineOptions>(json).unwrap(),
            options
        );
        assert_eq!(tolerance_for(0.0), HARD_TOLERANCE_PX);
        assert!((tolerance_for(1.0) - SOFT_TOLERANCE_PX).abs() < 1e-12);
    }
}
