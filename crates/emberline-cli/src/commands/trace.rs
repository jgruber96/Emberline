//! `emberline-cli trace`: raster to clean vector (brief section 4.1).
//!
//! Reads a logo, a piece of clip art or a drawing and writes it as an SVG
//! for xTool Studio: filled shapes (`--mode outline`) or single strokes
//! down the middle of pen lines (`--mode centreline`). The picture is read
//! and the SVG written through [`crate::io`]; the tracing is `ember-trace`.
//!
//! A photograph of a page is made ready first: `--straighten` redraws a
//! page photographed at an angle as if from straight above, `--flatten`
//! takes uneven light out of it, and `--prepared` writes the picture as it
//! was traced.
//!
//! An outline trace that is given the laser's smallest feature
//! (`--min-feature-mm` or `--module`) is checked for strokes and gaps
//! thinner than it: the report says what was found, `--highlight` writes
//! the picture with them marked, and `--thicken` widens them.
//!
//! `--mode tones` traces artwork in a few flat tones to a layer for each,
//! `--tones` of them.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::id::ModuleId;
use ember_core::raster::Picture;
use ember_trace::centreline::{CentrelineOptions, trace_field_centreline};
use ember_trace::feature::{FeatureOptions, FeatureReport, Thicken, check_features, thicken};
use ember_trace::field::Field;
use ember_trace::flatten::{FlattenOptions, FlattenReport, flatten};
use ember_trace::outline::{OutlineOptions, trace_field};
use ember_trace::page::{
    Corners, corners_from, describe, find_page, page_size, straighten, trimmed,
};
use ember_trace::source::{Ink, Source, suggest_ink};
use ember_trace::threshold::{Threshold, threshold};
use ember_trace::tones::{ToneLayer, TonesOptions, trace_tones};

use crate::context::{Context, print_json};
use crate::io::{self, Written};

/// The arguments of `trace`.
///
/// They are kept behind one pointer: there are several times as many as
/// any other subcommand has, and the command line holds one subcommand's
/// arguments or another's in the same space.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(flatten)]
    options: Box<Options>,
}

impl std::ops::Deref for Args {
    type Target = Options;

    fn deref(&self) -> &Options {
        &self.options
    }
}

/// What `trace` is asked to do.
#[derive(Debug, clap::Args)]
pub struct Options {
    /// The picture to trace: a PNG, a JPEG or a HEIC
    file: PathBuf,

    /// The SVG file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    /// What to trace: the outlines of filled shapes, or the centrelines of
    /// pen strokes
    #[arg(long, value_enum, default_value_t = Mode::Outline)]
    mode: Mode,

    /// The width the whole picture is to be engraved at, in millimetres.
    /// Give this or --height-mm; the other follows from the picture's shape
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    width_mm: Option<f64>,

    /// The height the whole picture is to be engraved at, in millimetres
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    height_mm: Option<f64>,

    /// Which side of the picture is the artwork: dark on light, light on
    /// dark, or guessed from what the picture's edge shows
    #[arg(long, value_enum, default_value_t = InkChoice::Dark)]
    ink: InkChoice,

    /// How ink is told from paper: `auto` finds one level for the whole
    /// picture; `adaptive` sets it pixel by pixel, for a line drawing in
    /// uneven light; a number from 0 (black) to 1 (white) is the level
    #[arg(long, value_name = "auto|adaptive|LEVEL", default_value = "auto", value_parser = parse_threshold)]
    threshold: ThresholdChoice,

    /// Remove specks and fill pinholes smaller than this, in millimetres
    #[arg(
        long,
        value_name = "MM",
        conflicts_with = "module",
        allow_negative_numbers = true
    )]
    min_feature_mm: Option<f64>,

    /// Remove specks and fill pinholes smaller than the spot of this laser
    /// module of the machine profile, such as `blue-20w`
    #[arg(long, value_name = "ID")]
    module: Option<String>,

    /// How far the traced line may stray from the picture's, in pixels.
    /// Chosen from the picture unless given
    #[arg(long, value_name = "PX", allow_negative_numbers = true)]
    tolerance_px: Option<f64>,

    /// How many tones of artwork a multi-tone trace finds, besides the
    /// paper: 2 to 4, each a layer of its own. 3 unless given
    #[arg(long, value_name = "COUNT")]
    tones: Option<u8>,

    /// The name of the layer in the SVG; a multi-tone trace adds a number
    #[arg(long, value_name = "NAME")]
    layer: Option<String>,

    /// Redraw the page of a photograph taken at an angle as if from straight
    /// above, before anything else: `auto` finds the page on its desk, or
    /// give its four corners in pixels, x,y of the top-left, top-right,
    /// bottom-right and bottom-left. With both --width-mm and --height-mm
    /// the page is redrawn in that shape; with one, in the shape its sides
    /// appear to have
    #[arg(
        long,
        value_name = "auto|X,Y,X,Y,X,Y,X,Y",
        value_parser = parse_straighten,
        allow_hyphen_values = true
    )]
    straighten: Option<StraightenChoice>,

    /// Take the uneven light out of a photograph of a page before it is
    /// divided into ink and paper, and quieten its grain: for a drawing
    /// photographed under a lamp
    #[arg(long)]
    flatten: bool,

    /// Also write the photograph as it was made ready for tracing, as a
    /// PNG: what --flatten made of it
    #[arg(long, value_name = "FILE")]
    prepared: Option<PathBuf>,

    /// Widen what is thinner than the minimum feature until it is not, in an
    /// outline trace: strokes, gaps, or both. Needs --min-feature-mm or
    /// --module
    #[arg(long, value_enum, value_name = "WHAT")]
    thicken: Option<ThickenChoice>,

    /// Also write the picture with the strokes too thin for the laser
    /// marked in red and the gaps too narrow in blue, as a PNG. Needs
    /// --min-feature-mm or --module
    #[arg(long, value_name = "FILE")]
    highlight: Option<PathBuf>,

    /// Also write the picture as it was divided into ink and paper, as a
    /// PNG: the threshold preview
    #[arg(long, value_name = "FILE")]
    preview: Option<PathBuf>,
}

/// What `--thicken` widens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
enum ThickenChoice {
    /// Strokes thinner than the minimum feature
    Strokes,
    /// Gaps narrower than it
    Gaps,
    /// Both
    Both,
}

/// What `trace` traces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    /// Filled shapes, for a filled engrave
    Outline,
    /// Single strokes down the middle of pen lines, for scoring
    #[value(alias = "centerline")]
    Centreline,
    /// One layer of filled shapes for each of a few flat tones, for a
    /// power setting each
    Tones,
}

/// Which side of the picture is the artwork, as it is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum InkChoice {
    /// Dark artwork on a light background
    Dark,
    /// Light artwork on a dark background
    Light,
    /// Whichever the picture's edge is not
    Auto,
}

/// How ink is told from paper, as it is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ThresholdChoice {
    Auto,
    Adaptive,
    Level(f64),
}

/// How the page of a photograph is straightened, as it is asked for.
#[derive(Debug, Clone, PartialEq)]
enum StraightenChoice {
    /// The page is found in the picture.
    Auto,
    /// The page's corners are given.
    Corners(Corners),
}

fn parse_straighten(text: &str) -> std::result::Result<StraightenChoice, String> {
    if text == "auto" {
        return Ok(StraightenChoice::Auto);
    }
    let numbers: std::result::Result<Vec<f64>, _> = text
        .split(',')
        .map(|number| number.trim().parse::<f64>())
        .collect();
    let numbers = numbers.map_err(|_| {
        "give `auto`, or the page's four corners as eight numbers with commas between: x,y of \
         the top-left, top-right, bottom-right and bottom-left"
            .to_owned()
    })?;
    corners_from(&numbers)
        .map(StraightenChoice::Corners)
        .map_err(|error| error.to_string())
}

fn parse_threshold(text: &str) -> std::result::Result<ThresholdChoice, String> {
    match text {
        "auto" => Ok(ThresholdChoice::Auto),
        "adaptive" => Ok(ThresholdChoice::Adaptive),
        level => match level.parse::<f64>() {
            Ok(level) if level > 0.0 && level < 1.0 => Ok(ThresholdChoice::Level(level)),
            _ => Err(
                "give `auto`, `adaptive`, or a level between 0 (black) and 1 (white)".to_owned(),
            ),
        },
    }
}

/// What `trace` reports.
#[derive(Debug, Serialize)]
struct Report {
    file: String,
    mode: Mode,
    size_px: PixelSize,
    size_mm: Size,
    /// Which side was taken as the artwork.
    ink: Ink,
    /// The page that was straightened, when one was. `size_px` is then the
    /// size of the straightened page, which is what was traced.
    page: Option<PageReport>,
    /// What flattening found, when the picture was flattened.
    flattened: Option<FlattenReport>,
    /// The lightness that divided ink from paper; `null` for an adaptive
    /// threshold.
    level: Option<f64>,
    /// The smallest feature the laser holds, in millimetres: what specks
    /// are judged by, and strokes and gaps. Zero when none was given.
    min_feature_mm: f64,
    specks_removed: usize,
    holes_filled: usize,
    /// The lightnesses that divided the tones of a multi-tone trace.
    levels: Option<Vec<f64>>,
    /// The tones of a multi-tone trace, the strongest first: one layer
    /// each.
    tones: Option<Vec<ToneLayer>>,
    /// What the minimum-feature check found: for an outline trace with a
    /// minimum feature.
    features: Option<FeatureReport>,
    /// What thickening did, when it was asked for.
    thickened: Option<ThickenedReport>,
    /// How far the traced line was allowed to stray, in pixels.
    tolerance_px: f64,
    /// Shapes for an outline trace, strokes for a centreline trace.
    paths: usize,
    /// Holes in the shapes of an outline trace.
    holes: Option<usize>,
    /// Closed strokes of a centreline trace.
    loops: Option<usize>,
    /// The lines and curves of the artwork: its node count.
    segments: usize,
    /// The width of the pen, as measured, for a centreline trace.
    stroke_width_mm: Option<f64>,
    wrote: Vec<Written>,
}

/// What `--thicken` did.
#[derive(Debug, Serialize)]
struct ThickenedReport {
    what: ThickenChoice,
    /// How many times the step was repeated.
    passes: u32,
    /// What the check finds afterwards.
    left: FeatureReport,
}

/// What a check found, in words: `2 strokes thinner than 0.30 mm (the
/// thinnest 0.10 mm) and 1 gap narrower (0.20 mm)`, or `None` for nothing.
fn found_in_words(report: &FeatureReport, min_feature_mm: f64) -> Option<String> {
    let strokes = (report.thin_strokes > 0).then(|| {
        format!(
            "{} thinner than {min_feature_mm:.2} mm (the thinnest {:.2} mm)",
            plural(report.thin_strokes, "stroke", "strokes"),
            report.thinnest_stroke_mm.unwrap_or(0.0)
        )
    });
    let gaps = (report.narrow_gaps > 0).then(|| {
        format!(
            "{} narrower{} (the narrowest {:.2} mm)",
            plural(report.narrow_gaps, "gap", "gaps"),
            if strokes.is_some() {
                String::new()
            } else {
                format!(" than {min_feature_mm:.2} mm")
            },
            report.narrowest_gap_mm.unwrap_or(0.0)
        )
    });
    match (strokes, gaps) {
        (Some(strokes), Some(gaps)) => Some(format!("{strokes} and {gaps}")),
        (Some(one), None) | (None, Some(one)) => Some(one),
        (None, None) => None,
    }
}

/// The page of a photograph, as it was straightened.
#[derive(Debug, Serialize)]
struct PageReport {
    /// Its corners in the photograph, in pixels: top-left, top-right,
    /// bottom-right, bottom-left, each `[x, y]`.
    corners: [[f64; 2]; 4],
    /// Whether the corners were found in the picture; `false` if they were
    /// given.
    found: bool,
    /// The size it was redrawn at.
    size_px: PixelSize,
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

impl Report {
    /// The report as text for a person to read.
    fn text(&self) -> String {
        const LABEL: usize = 11;
        let mut text = format!(
            "{}: {}, {} to be engraved at {:.2}\n",
            self.file,
            match self.mode {
                Mode::Outline => "outline trace",
                Mode::Centreline => "centreline trace",
                Mode::Tones => "multi-tone trace",
            },
            self.size_px,
            self.size_mm
        );
        let mut line = |label: &str, value: &str| {
            let _ = writeln!(text, "  {label:<LABEL$}{value}");
        };
        if let Some(page) = &self.page {
            let corners = page
                .corners
                .map(|[x, y]| ember_core::vector::Point::new(x, y));
            line(
                "Page",
                &format!(
                    "{} at {}; redrawn square",
                    if page.found { "found" } else { "given" },
                    describe(&corners)
                ),
            );
        }
        if let Some(flattened) = &self.flattened {
            let mut found = format!(
                "evened out; the darkest of the background had {:.0}% of the light of the \
                 brightest",
                100.0 * flattened.evenness()
            );
            if flattened.smooth_px > 0.0 {
                let _ = write!(
                    found,
                    ", and its grain was blurred by {:.1} px",
                    flattened.smooth_px
                );
            }
            line("Light", &found);
        }
        line(
            "Ink",
            &match (&self.levels, self.level) {
                (Some(levels), _) => {
                    let each: Vec<String> =
                        levels.iter().map(|level| format!("{level:.3}")).collect();
                    format!("{}, in tones divided at {}", self.ink, each.join(", "))
                }
                (None, Some(level)) => format!("{}, divided from the rest at {level:.3}", self.ink),
                (None, None) => format!("{}, divided from the rest pixel by pixel", self.ink),
            },
        );
        if self.specks_removed + self.holes_filled > 0 {
            line(
                "Cleanup",
                &format!(
                    "{} removed, {} filled",
                    plural(self.specks_removed, "speck", "specks"),
                    plural(self.holes_filled, "pinhole", "pinholes")
                ),
            );
        }
        if let Some(features) = &self.features {
            let found = if features.checked {
                found_in_words(features, self.min_feature_mm).unwrap_or_else(|| {
                    format!("nothing thinner than {:.2} mm", self.min_feature_mm)
                })
            } else {
                format!(
                    "not checked: {:.2} mm is under a pixel and a half of this picture",
                    self.min_feature_mm
                )
            };
            line("Features", &found);
        }
        if let Some(thickened) = &self.thickened {
            let what = match thickened.what {
                ThickenChoice::Strokes => "strokes",
                ThickenChoice::Gaps => "gaps",
                ThickenChoice::Both => "strokes and gaps",
            };
            let left = match found_in_words(&thickened.left, self.min_feature_mm) {
                Some(left) => format!("left: {left}"),
                None => "nothing thinner is left".to_owned(),
            };
            line("Thickened", &format!("{what}; {left}"));
        }
        for tone in self.tones.iter().flatten() {
            line(
                &tone.name,
                &format!(
                    "lightness {:.2}, {:.0}% of the picture: {} with {}, in {}",
                    tone.lightness,
                    tone.share * 100.0,
                    plural(tone.shapes, "shape", "shapes"),
                    plural(tone.holes, "hole", "holes"),
                    plural(tone.segments, "line or curve", "lines and curves")
                ),
            );
        }
        let pieces = plural(self.segments, "line or curve", "lines and curves");
        let found = match self.mode {
            Mode::Outline => format!(
                "{} with {}, in {pieces}",
                plural(self.paths, "shape", "shapes"),
                plural(self.holes.unwrap_or(0), "hole", "holes")
            ),
            Mode::Tones => format!(
                "{} with {}, in {pieces}",
                plural(self.paths, "shape", "shapes"),
                plural(self.holes.unwrap_or(0), "hole", "holes")
            ),
            Mode::Centreline => format!(
                "{}, {} of them closed, in {pieces}",
                plural(self.paths, "stroke", "strokes"),
                self.loops.unwrap_or(0)
            ),
        };
        line("Traced", &found);
        if let Some(width) = self.stroke_width_mm {
            line("Pen", &format!("{width:.2} mm wide, as measured"));
        }
        line("Tolerance", &format!("{:.2} of a pixel", self.tolerance_px));
        for file in &self.wrote {
            let _ = writeln!(text, "{}", file.line());
        }
        text
    }
}

/// The size the picture is engraved at: the one side given, and the other
/// from the picture's shape.
fn engraved_size(args: &Args, pixels: PixelSize) -> Result<Size> {
    let aspect = f64::from(pixels.width) / f64::from(pixels.height);
    let positive = |name: &str, value: f64| {
        if value.is_finite() && value > 0.0 {
            Ok(value)
        } else {
            Err(Error::invalid(
                "arguments",
                name,
                "must be greater than zero",
            ))
        }
    };
    match (args.width_mm, args.height_mm) {
        (Some(width), None) => {
            let width = positive("width-mm", width)?;
            Ok(Size::new(width, width / aspect))
        }
        (None, Some(height)) => {
            let height = positive("height-mm", height)?;
            Ok(Size::new(height * aspect, height))
        }
        // A straightened page was drawn in the shape these two give.
        (Some(width), Some(height)) if args.straighten.is_some() => Ok(Size::new(
            positive("width-mm", width)?,
            positive("height-mm", height)?,
        )),
        (Some(_), Some(_)) => Err(Error::invalid(
            "arguments",
            "height-mm",
            "give --width-mm or --height-mm, not both: the other follows from the picture's shape",
        )),
        (None, None) => Err(Error::invalid(
            "arguments",
            "width-mm",
            "the size to engrave at is needed: give --width-mm or --height-mm",
        )),
    }
}

/// The size below which specks are removed: the one given, or the spot of
/// the module named, or none.
fn min_feature_mm(args: &Args, context: &Context) -> Result<f64> {
    if let Some(size) = args.min_feature_mm {
        return if size.is_finite() && size >= 0.0 {
            Ok(size)
        } else {
            Err(Error::invalid(
                "arguments",
                "min-feature-mm",
                "must be zero or greater",
            ))
        };
    }
    let Some(name) = &args.module else {
        return Ok(0.0);
    };
    let id = ModuleId::new(name.as_str())?;
    let module = context.profile.module(&id).ok_or_else(|| {
        Error::invalid(
            "arguments",
            "module",
            format!("{id} is not a module of {}", context.profile.name),
        )
    })?;
    // The larger side of the spot: nothing smaller than it in either
    // direction can be engraved as itself.
    let spot = module.effective_spot();
    Ok(spot.width.get().max(spot.height.get()))
}

/// How many pixels round the edge of a straightened page are made bare
/// background: they are part page and part desk.
const TRIM_PX: u32 = 2;

/// A picture made ready for tracing.
struct Prepared {
    source: Source,
    ink: Ink,
    page: Option<PageReport>,
    flattened: Option<FlattenReport>,
}

/// Which side of a straightened page is the artwork: the page itself is
/// most of what is there, so the artwork is light if most of the page,
/// inside the `margin` that is part desk, is darker than mid-grey.
///
/// [`suggest_ink`] goes by the picture's edge and by a division of its
/// tones, and a page under a lamp divides into its lit side and its dim
/// one; this does not.
fn ink_of_page(page: &Source, margin: u32) -> Ink {
    let (width, height) = (page.width(), page.height());
    let lightness = page.lightness();
    let inside = |x: u32, y: u32| {
        let whole = width <= 2 * margin || height <= 2 * margin;
        whole || (x >= margin && y >= margin && x + margin < width && y + margin < height)
    };
    let (mut dark, mut all) = (0u64, 0u64);
    for y in 0..height {
        for (x, &value) in (0u32..).zip(lightness.row(y)) {
            if inside(x, y) {
                all += 1;
                dark += u64::from(value < 0.5);
            }
        }
    }
    if dark * 2 > all {
        Ink::Light
    } else {
        Ink::Dark
    }
}

/// Makes `picture` ready: the page straightened, then the light flattened,
/// each if asked for.
fn prepare(args: &Args, picture: &Picture) -> Result<Prepared> {
    // The side of the artwork is guessed from the picture's edge, and
    // the edge of a photograph of a page on a desk is desk. So when the
    // page is straightened the guess is made afterwards, from the page.
    let guess_later = args.ink == InkChoice::Auto && args.straighten.is_some();
    let mut ink = match args.ink {
        InkChoice::Dark => Ink::Dark,
        InkChoice::Light => Ink::Light,
        InkChoice::Auto if guess_later => Ink::Dark,
        InkChoice::Auto => suggest_ink(picture),
    };
    let mut source = Source::new(picture, ink);

    let mut page = None;
    if let Some(choice) = &args.straighten {
        let (corners, found) = match choice {
            StraightenChoice::Corners(corners) => (*corners, false),
            StraightenChoice::Auto => {
                let guess = find_page(&source).ok_or_else(|| {
                    Error::invalid(
                        "arguments",
                        "straighten",
                        "no page was found in the picture: it may fill it, or have no straight \
                         sides against the desk. Give its four corners instead",
                    )
                })?;
                (guess.corners, true)
            }
        };
        // Both sides given is the page's true shape; one, and its shape is
        // taken from how long its sides appear.
        let shape = match (args.width_mm, args.height_mm) {
            (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some(width / height),
            _ => None,
        };
        let size_px = page_size(&corners, shape)?;
        let mut straight = straighten(&source, &corners, size_px)?;
        if guess_later {
            // Guessed from the page inside the margin that will be cleared:
            // the margin itself is part desk, and once cleared it is
            // background whatever the page is. If the guess is
            // light, the page is drawn again so that what was out of frame
            // is filled with that background.
            ink = ink_of_page(&straight, TRIM_PX);
            if ink != source.ink() {
                source = Source::new(picture, ink);
                straight = straighten(&source, &corners, size_px)?;
            }
        }
        source = trimmed(&straight, TRIM_PX);
        page = Some(PageReport {
            corners: corners.map(|corner| [corner.x, corner.y]),
            found,
            size_px,
        });
    }

    let mut flattened = None;
    if args.flatten {
        let options = FlattenOptions::for_picture(source.width(), source.height());
        let flat = flatten(&source, &options)?;
        source = flat.source;
        flattened = Some(flat.report);
    }
    Ok(Prepared {
        source,
        ink,
        page,
        flattened,
    })
}

/// What there is to trace.
enum Work {
    /// A picture divided into ink and paper, to be traced to shapes.
    Outline(Field),
    /// One to be traced to strokes.
    Centreline(Field),
    /// The picture itself, to be divided into tones.
    Tones,
}

/// The picture as it was divided: ink black, paper white.
fn preview_of(field: &Field) -> Picture {
    Picture::Gray8(field.mask().map(|&ink| if ink { 0 } else { u8::MAX }))
}

/// Runs `trace`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    io::keep_apart(&args.file, &args.output)?;
    // Each picture written beside the SVG is a file of its own.
    let beside = [
        ("preview", "the preview", &args.preview),
        ("prepared", "the prepared picture", &args.prepared),
        ("highlight", "the marked picture", &args.highlight),
    ];
    for (index, (name, what, path)) in beside.iter().enumerate() {
        let Some(path) = path else { continue };
        io::keep_apart(&args.file, path)?;
        if path == &args.output {
            return Err(Error::invalid(
                "arguments",
                *name,
                format!("{what} and the SVG cannot be one file"),
            ));
        }
        for (_, other, earlier) in &beside[..index] {
            if earlier.as_ref() == Some(path) {
                return Err(Error::invalid(
                    "arguments",
                    *name,
                    format!("{what} and {other} cannot be one file"),
                ));
            }
        }
    }
    if args.prepared.is_some() && !args.flatten && args.straighten.is_none() {
        return Err(Error::invalid(
            "arguments",
            "prepared",
            "nothing is done to the picture before it is traced: give --flatten or --straighten \
             as well",
        ));
    }
    let image = io::read_picture(&args.file, context)?;
    let Prepared {
        source,
        ink,
        page,
        flattened,
    } = prepare(args, &image.picture)?;
    let size_px = source.size();
    let size_mm = engraved_size(args, size_px)?;
    let min_feature = min_feature_mm(args, context)?;

    let method = match args.threshold {
        ThresholdChoice::Auto => Threshold::Auto,
        ThresholdChoice::Adaptive => Threshold::adaptive_for(size_px.width, size_px.height),
        ThresholdChoice::Level(level) => Threshold::Level { level },
    };
    let wants_features = args.thicken.is_some() || args.highlight.is_some();
    if wants_features && args.mode != Mode::Outline {
        return Err(Error::invalid(
            "arguments",
            if args.thicken.is_some() {
                "thicken"
            } else {
                "highlight"
            },
            "the minimum-feature check is for an outline trace: a centreline is a single \
             stroke of the laser, as wide as the laser makes it",
        ));
    }
    if wants_features && min_feature <= 0.0 {
        return Err(Error::invalid(
            "arguments",
            if args.thicken.is_some() {
                "thicken"
            } else {
                "highlight"
            },
            "the smallest feature the laser holds is needed: give --min-feature-mm or --module",
        ));
    }
    if args.tones.is_some() && args.mode != Mode::Tones {
        return Err(Error::invalid(
            "arguments",
            "tones",
            "the number of tones is for a multi-tone trace: give --mode tones as well",
        ));
    }
    if args.mode == Mode::Tones {
        // A multi-tone trace finds its own levels, and has no one division
        // into ink and paper to show.
        let unused = if args.threshold != ThresholdChoice::Auto {
            Some((
                "threshold",
                "the levels of a multi-tone trace are found from the picture",
            ))
        } else if args.preview.is_some() {
            Some((
                "preview",
                "the preview is of one division into ink and paper; a multi-tone trace has \
                 several",
            ))
        } else {
            None
        };
        if let Some((name, why)) = unused {
            return Err(Error::invalid("arguments", name, why));
        }
    }
    let prepared = args.prepared.as_ref().map(|_| source.to_picture());
    // What there is to trace: a picture divided into ink and paper, or for
    // a multi-tone trace the picture itself.
    let (level, preview, mut work) = match args.mode {
        Mode::Tones => (None, None, Work::Tones),
        Mode::Outline | Mode::Centreline => {
            let divided = threshold(&source, method)?;
            let preview = args.preview.as_ref().map(|_| preview_of(&divided.field));
            let work = if args.mode == Mode::Outline {
                Work::Outline(divided.field)
            } else {
                Work::Centreline(divided.field)
            };
            (divided.level, preview, work)
        }
    };

    // The minimum-feature check, wherever there is a minimum to go by.
    let (mut features, mut thickened, mut highlight) = (None, None, None);
    if let (Work::Outline(field), true) = (&mut work, min_feature > 0.0) {
        let options = FeatureOptions {
            size_mm,
            min_feature_mm: min_feature,
        };
        let found = check_features(field, &options)?;
        highlight = args.highlight.as_ref().map(|_| found.highlighted());
        features = Some(found.report);
        if let Some(what) = args.thicken {
            let wider = thicken(
                field,
                &options,
                match what {
                    ThickenChoice::Strokes => Thicken::Strokes,
                    ThickenChoice::Gaps => Thicken::Gaps,
                    ThickenChoice::Both => Thicken::Both,
                },
            )?;
            *field = wider.field;
            thickened = Some(ThickenedReport {
                what,
                passes: wider.passes,
                left: wider.after,
            });
        }
    }

    let mut report = Report {
        file: args.file.display().to_string(),
        mode: args.mode,
        size_px,
        size_mm,
        ink,
        page,
        flattened,
        level,
        levels: None,
        tones: None,
        features,
        thickened,
        min_feature_mm: min_feature,
        specks_removed: 0,
        holes_filled: 0,
        tolerance_px: 0.0,
        paths: 0,
        holes: None,
        loops: None,
        segments: 0,
        stroke_width_mm: None,
        wrote: Vec::new(),
    };
    // Everything is traced before anything is written, so that a bad
    // argument leaves no files behind.
    let art = match work {
        Work::Outline(field) => {
            let mut options = OutlineOptions::new(size_mm);
            options.threshold = method;
            options.min_feature_mm = min_feature;
            options.tolerance_px = args.tolerance_px;
            if let Some(layer) = &args.layer {
                options.layer_name.clone_from(layer);
            }
            let traced = trace_field(field, &options)?;
            report.specks_removed = traced.report.cleaned.specks_removed;
            report.holes_filled = traced.report.cleaned.holes_filled;
            report.tolerance_px = traced.report.tolerance_px;
            report.paths = traced.report.shapes;
            report.holes = Some(traced.report.holes);
            report.segments = traced.report.segments;
            traced.art
        }
        Work::Tones => {
            let mut options = TonesOptions::new(size_mm, args.tones.unwrap_or(3));
            options.min_feature_mm = min_feature;
            options.tolerance_px = args.tolerance_px;
            if let Some(layer) = &args.layer {
                options.layer_name.clone_from(layer);
            }
            let traced = trace_tones(&source, &options)?;
            let layers = &traced.report.layers;
            report.specks_removed = layers.iter().map(|l| l.cleaned.specks_removed).sum();
            report.holes_filled = layers.iter().map(|l| l.cleaned.holes_filled).sum();
            report.tolerance_px = layers.iter().map(|l| l.tolerance_px).fold(0.0, f64::max);
            report.paths = layers.iter().map(|l| l.shapes).sum();
            report.holes = Some(layers.iter().map(|l| l.holes).sum());
            report.segments = layers.iter().map(|l| l.segments).sum();
            report.levels = Some(traced.report.levels);
            report.tones = Some(traced.report.layers);
            traced.art
        }
        Work::Centreline(field) => {
            let mut options = CentrelineOptions::new(size_mm);
            options.threshold = method;
            options.min_feature_mm = min_feature;
            options.tolerance_px = args.tolerance_px;
            if let Some(layer) = &args.layer {
                options.layer_name.clone_from(layer);
            }
            let traced = trace_field_centreline(field, &options)?;
            report.specks_removed = traced.report.cleaned.specks_removed;
            report.holes_filled = traced.report.cleaned.holes_filled;
            report.tolerance_px = traced.report.tolerance_px;
            report.paths = traced.report.strokes;
            report.loops = Some(traced.report.loops);
            report.segments = traced.report.segments;
            report.stroke_width_mm = traced.report.stroke_width_mm;
            traced.art
        }
    };
    if report.paths == 0 {
        context.note(&format!(
            "{}: nothing was traced; the picture has no {} artwork at this threshold",
            report.file, report.ink
        ));
    }

    let found_thin = report.features.is_some_and(|found| !found.is_clear());
    if found_thin && report.thickened.is_none() {
        context.note(&format!(
            "{}: parts of this are too fine for the laser to hold; --highlight FILE shows \
             where, and --thicken widens them",
            report.file
        ));
    }
    report.wrote.push(io::write_art(&args.output, &art)?);
    if let (Some(path), Some(preview)) = (&args.preview, &preview) {
        report.wrote.push(io::write_picture(path, preview)?);
    }
    if let (Some(path), Some(highlight)) = (&args.highlight, &highlight) {
        report.wrote.push(io::write_picture(path, highlight)?);
    }
    if let (Some(path), Some(prepared)) = (&args.prepared, &prepared) {
        report.wrote.push(io::write_picture(path, prepared)?);
    }
    if context.json {
        print_json(&report)
    } else {
        crate::context::print_text(&report.text());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::What;

    fn report() -> Report {
        Report {
            file: "logo.png".to_owned(),
            mode: Mode::Outline,
            size_px: PixelSize::new(512, 512),
            size_mm: Size::new(40.0, 40.0),
            ink: Ink::Dark,
            page: None,
            flattened: None,
            level: Some(0.5),
            min_feature_mm: 0.0,
            levels: None,
            tones: None,
            features: None,
            thickened: None,
            specks_removed: 3,
            holes_filled: 1,
            tolerance_px: 0.22,
            paths: 2,
            holes: Some(2),
            loops: None,
            segments: 22,
            stroke_width_mm: None,
            wrote: vec![Written {
                path: "logo.svg".to_owned(),
                what: What::Svg {
                    size_mm: Size::new(40.0, 40.0),
                    layers: 1,
                    paths: 2,
                },
            }],
        }
    }

    #[test]
    fn an_outline_trace_reads_as_a_plain_summary() {
        let expected = "\
logo.png: outline trace, 512 x 512 px to be engraved at 40.00 x 40.00 mm
  Ink        dark, divided from the rest at 0.500
  Cleanup    3 specks removed, 1 pinhole filled
  Traced     2 shapes with 2 holes, in 22 lines and curves
  Tolerance  0.22 of a pixel
wrote logo.svg: 40 x 40 mm, 1 layer, 2 paths
";
        assert_eq!(report().text(), expected);
    }

    #[test]
    fn a_centreline_trace_reads_as_a_plain_summary() {
        let report = Report {
            mode: Mode::Centreline,
            level: None,
            specks_removed: 0,
            holes_filled: 0,
            paths: 1,
            holes: None,
            loops: Some(0),
            segments: 1,
            stroke_width_mm: Some(0.547),
            flattened: Some(FlattenReport {
                tile_px: 64,
                brightest: 0.8,
                darkest: 0.2,
                noise: 0.03,
                smooth_px: 1.08,
            }),
            wrote: Vec::new(),
            ..report()
        };
        let expected = "\
logo.png: centreline trace, 512 x 512 px to be engraved at 40.00 x 40.00 mm
  Light      evened out; the darkest of the background had 25% of the light of the brightest, \
and its grain was blurred by 1.1 px
  Ink        dark, divided from the rest pixel by pixel
  Traced     1 stroke, 0 of them closed, in 1 line or curve
  Pen        0.55 mm wide, as measured
  Tolerance  0.22 of a pixel
";
        assert_eq!(report.text(), expected);
    }

    #[test]
    fn the_threshold_is_a_word_or_a_level() {
        assert_eq!(parse_threshold("auto"), Ok(ThresholdChoice::Auto));
        assert_eq!(parse_threshold("adaptive"), Ok(ThresholdChoice::Adaptive));
        assert_eq!(parse_threshold("0.4"), Ok(ThresholdChoice::Level(0.4)));
        for bad in ["0", "1", "-0.5", "nan", "dark", ""] {
            assert!(parse_threshold(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_report_serializes_for_scripts() {
        let json = serde_json::to_value(report()).unwrap();
        assert_eq!(json["mode"], "outline");
        assert_eq!(json["ink"], "dark");
        assert_eq!(json["level"], 0.5);
        assert_eq!(json["size_mm"]["width"], 40.0);
        assert_eq!(json["paths"], 2);
        assert_eq!(json["holes"], 2);
        assert_eq!(json["loops"], serde_json::Value::Null);
        assert_eq!(json["segments"], 22);
        assert_eq!(json["wrote"][0]["kind"], "svg");
    }
}
