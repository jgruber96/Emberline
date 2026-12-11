//! `emberline-cli text`: names and text as outlines (brief section 4.3).
//!
//! | Action | What it sets |
//! |---|---|
//! | `text line` | text on a straight line, or several lines |
//! | `text arc` | text on an arc of a circle |
//! | `text circle` | text round a circle: over the top, under the bottom, or both |
//! | `text monogram` | initials as a monogram |
//! | `text batch` | every name of a list, each fitted to one width: a file per name, a sheet of them all, or both |
//! | `text fonts` | nothing: lists the bundled fonts or the installed ones, describes a font, or prints a licence |
//!
//! Every action that sets text writes SVG through [`crate::io::write_art`],
//! so what comes out is paths and nothing else, in millimetres, as xTool
//! Studio needs it. Everything is made before anything is written: text the
//! font cannot set leaves no file behind, and a batch is all or nothing.
//!
//! # Fonts
//!
//! `--font <NAME>` picks a bundled font, or else a font installed on this
//! computer, by the name `text fonts --installed` lists it under; the
//! installed fonts are searched only when the name is not a bundled font's
//! (`emberline-fonts`, decision 32). `--font-file <FILE>` takes any
//! TrueType or OpenType font file. The shared file layer has no reader for a
//! font file, so the one file used is read here: it is announced with
//! [`crate::io::input`], which is there for "a file that is read by other
//! means" and keeps any output from being written over it, and its bytes are
//! then read and handed to `ember-text`. The owner approved this on
//! 2026-12-09, and the search of the font folders on 2026-12-11.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::units::Mm;
use ember_core::vector::VectorArt;
use ember_text::arc::{Arc, Circle, Curve, DEFAULT_GAP_DEG, On, Side};
use ember_text::batch::{self, Batch, Fit, Grid, NameLayout};
use ember_text::bundled::{self, Bundled};
use ember_text::font::{FaceInfo, Font, weight_name};
use ember_text::installed::{Installed, Refused};
use ember_text::lettering::{DEFAULT_LAYER, Lettering, Page, Sizing, TextSize};
use ember_text::monogram::{self, Arrangement, Frame, Level, Monogram, TRADITIONAL_EMPHASIS};
use ember_text::shape::{Replaced, Spacing};
use ember_text::straight::{Align, Straight};

use emberline_fonts::ThisComputer;

use crate::context::{Context, print_json, print_text};
use crate::io::{self, Written};

/// The arguments of `text`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Set text on a straight line, or several lines
    ///
    /// Give the size as the height of a capital (--cap-height-mm), as a
    /// font size (--em-mm or --points), or as the width or height the
    /// lettering is to have (--width-mm, --height-mm). A width alone makes
    /// the lettering exactly that wide; a size and a width keeps the size
    /// unless the text would be too wide.
    Line(Box<LineArgs>),
    /// Set text on an arc of a circle
    ///
    /// The text lies over the top of the circle, or under its bottom with
    /// --side bottom, where it still reads upright. Letters that join, as
    /// in a script, are bent round the curve so that they stay joined;
    /// separate letters are kept upright on it. --curve overrules that.
    Arc(Box<ArcArgs>),
    /// Set text round a circle: over the top, under the bottom, or both
    ///
    /// Both texts are centred on the circle and have letters of one size,
    /// as a round badge is lettered.
    Circle(Box<CircleArgs>),
    /// Set initials as a monogram
    ///
    /// Three initials are given in the order of the name (first, middle,
    /// last) and shown first, LAST, middle, with the last name's initial
    /// larger in the middle. --arrangement block shows them as typed, all
    /// one size.
    Monogram(Box<MonogramArgs>),
    /// Set every name of a list, each fitted to one width
    ///
    /// The names come from a file (--names, one name to a line), from the
    /// command line, or both. --output-dir writes a file per name, all the
    /// same size with the baseline in the same place; --sheet writes one
    /// file with every name on it in a grid. Give either or both.
    Batch(Box<BatchArgs>),
    /// List the bundled fonts, describe a font, or print a font's licence
    Fonts(FontsArgs),
}

/// Which font to set in.
#[derive(Debug, clap::Args)]
struct FontArgs {
    /// A bundled font, or one installed on this computer, by name; `text
    /// fonts` lists the bundled ones and `text fonts --installed` the others
    #[arg(long, value_name = "NAME", conflicts_with = "font_file")]
    font: Option<String>,

    /// Any font file on this computer: TrueType or OpenType (.ttf, .otf,
    /// .ttc)
    #[arg(long, value_name = "FILE")]
    font_file: Option<PathBuf>,

    /// Which face of a font file that holds several, counted from 0
    #[arg(long, value_name = "N", requires = "font_file")]
    face: Option<u32>,

    /// The weight, for a font with a range of weights: 400 is regular,
    /// 700 bold
    #[arg(long, value_name = "N")]
    weight: Option<f64>,
}

/// The bytes of the font file at `path`. See the module's introduction for
/// why this file is read here.
fn read_font_file(path: &Path) -> Result<Vec<u8>> {
    io::input(path)?;
    emberline_fonts::read(path)
}

/// `error`, which is about a font's bytes, said of the file they came from.
fn of_file(error: Error, path: &Path) -> Error {
    match error {
        Error::Format { detail, .. } => Error::format(path.display().to_string(), detail),
        other => other,
    }
}

fn no_such_font(name: &str) -> Error {
    let known: Vec<&str> = bundled::ALL.iter().map(|font| font.id).collect();
    Error::invalid(
        "arguments",
        "font",
        format!(
            "there is no bundled font called {name:?}; the bundled fonts are {}; any other font \
             is given as a file, with --font-file",
            known.join(", ")
        ),
    )
}

fn bundled_font(name: &str) -> Result<&'static Bundled> {
    bundled::find(name).ok_or_else(|| no_such_font(name))
}

/// A font named with `--font`.
enum Named {
    Bundled(&'static Bundled),
    Installed(Installed),
}

/// The font `name` names: a bundled one, or else one installed on this
/// computer, which is searched only then.
fn named_font(name: &str) -> Result<Named> {
    if let Some(font) = bundled::find(name) {
        return Ok(Named::Bundled(font));
    }
    let computer = ThisComputer::new();
    match computer.catalogue().named(name) {
        Some(installed) => Ok(Named::Installed(installed.clone())),
        None => {
            let known: Vec<&str> = bundled::ALL.iter().map(|font| font.id).collect();
            Err(Error::invalid(
                "arguments",
                "font",
                format!(
                    "there is no bundled font called {name:?}, and no font installed on this \
                     computer is; the bundled fonts are {}; `text fonts --installed` lists the \
                     installed ones; any other font is given as a file, with --font-file",
                    known.join(", ")
                ),
            ))
        }
    }
}

/// An installed font, read from its file and set as it is offered.
fn installed_font(installed: &Installed) -> Result<Font> {
    let path = Path::new(&installed.file);
    let bytes = read_font_file(path)?;
    installed.font(bytes).map_err(|error| of_file(error, path))
}

impl FontArgs {
    fn load(&self) -> Result<Font> {
        let font = match (&self.font_file, &self.font) {
            (Some(path), _) => {
                let bytes = read_font_file(path)?;
                Font::from_bytes(bytes, self.face.unwrap_or(0))
                    .map_err(|error| of_file(error, path))?
            }
            (None, Some(name)) => match named_font(name)? {
                Named::Bundled(font) => font.font()?,
                Named::Installed(installed) => installed_font(&installed)?,
            },
            (None, None) => bundled::default().font()?,
        };
        match self.weight {
            Some(weight) => font.with_weight(weight),
            None => Ok(font),
        }
    }
}

/// The size of the letters.
#[derive(Debug, clap::Args)]
struct SizeArgs {
    /// The height of a capital letter, in millimetres
    #[arg(long, value_name = "MM", group = "letter_size")]
    cap_height_mm: Option<f64>,

    /// The font size (the em), in millimetres
    #[arg(long, value_name = "MM", group = "letter_size")]
    em_mm: Option<f64>,

    /// The font size in points, as design software states it
    #[arg(long, value_name = "PT", group = "letter_size")]
    points: Option<f64>,
}

impl SizeArgs {
    fn size(&self) -> Option<TextSize> {
        self.cap_height_mm
            .map(|height| TextSize::CapHeight(Mm::new(height)))
            .or(self.em_mm.map(|em| TextSize::Em(Mm::new(em))))
            .or(self.points.map(TextSize::points))
    }
}

/// Limits on the lettering's ink.
#[derive(Debug, clap::Args)]
struct LimitArgs {
    /// The lettering may be no wider than this; with no size given, it is
    /// made exactly this wide
    #[arg(long, value_name = "MM")]
    width_mm: Option<f64>,

    /// The lettering may be no taller than this
    #[arg(long, value_name = "MM")]
    height_mm: Option<f64>,
}

fn sizing(size: &SizeArgs, limits: &LimitArgs) -> Sizing {
    Sizing {
        size: size.size(),
        max_width: limits.width_mm.map(Mm::new),
        max_height: limits.height_mm.map(Mm::new),
    }
}

/// The spacing of letters and words.
#[derive(Debug, clap::Args)]
struct SpacingArgs {
    /// Extra space between letters, in ems (fractions of the font size);
    /// negative tightens
    #[arg(
        long,
        value_name = "EM",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    letter_spacing: f64,

    /// Extra space added to each space, in ems
    #[arg(
        long,
        value_name = "EM",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    word_spacing: f64,

    /// Leave out the font's kerning
    #[arg(long)]
    no_kerning: bool,
}

impl SpacingArgs {
    fn spacing(&self) -> Spacing {
        Spacing {
            letter: self.letter_spacing,
            word: self.word_spacing,
            kerning: !self.no_kerning,
        }
    }
}

/// The page the lettering goes on.
#[derive(Debug, clap::Args)]
struct PageArgs {
    /// Blank space round the lettering, in millimetres
    #[arg(long, value_name = "MM", default_value_t = 0.0)]
    margin_mm: f64,

    /// The name of the layer the lettering goes in
    #[arg(long, value_name = "NAME", default_value = DEFAULT_LAYER)]
    layer: String,

    /// Score the outlines instead of filling them
    #[arg(long)]
    score: bool,
}

impl PageArgs {
    fn page(&self) -> Page {
        Page {
            margin: Mm::new(self.margin_mm),
            layer: self.layer.clone(),
            operation: if self.score {
                Operation::Score
            } else {
                Operation::FillEngrave
            },
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum AlignArg {
    Left,
    Center,
    Right,
}

impl From<AlignArg> for Align {
    fn from(align: AlignArg) -> Self {
        match align {
            AlignArg::Left => Align::Left,
            AlignArg::Center => Align::Center,
            AlignArg::Right => Align::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum SideArg {
    /// Over the top of the circle
    Top,
    /// Under the bottom of the circle, reading upright
    Bottom,
}

impl From<SideArg> for Side {
    fn from(side: SideArg) -> Self {
        match side {
            SideArg::Top => Side::Top,
            SideArg::Bottom => Side::Bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OnArg {
    /// The letters stand on the circle
    Baseline,
    /// The letters are centred on the circle
    Middle,
    /// The letters hang from the circle
    CapLine,
}

impl From<OnArg> for On {
    fn from(on: OnArg) -> Self {
        match on {
            OnArg::Baseline => On::Baseline,
            OnArg::Middle => On::Middle,
            OnArg::CapLine => On::CapLine,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CurveArg {
    /// Bent if the letters join, upright if they do not
    Auto,
    /// Each letter keeps its shape and stands on the curve
    Upright,
    /// The whole line is bent round the curve
    Bent,
}

impl From<CurveArg> for Curve {
    fn from(curve: CurveArg) -> Self {
        match curve {
            CurveArg::Auto => Curve::Auto,
            CurveArg::Upright => Curve::Upright,
            CurveArg::Bent => Curve::Bent,
        }
    }
}

#[derive(Debug, clap::Args)]
struct LineArgs {
    /// The text; each argument is a line
    #[arg(required = true, value_name = "TEXT")]
    lines: Vec<String>,

    #[command(flatten)]
    font: FontArgs,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    limits: LimitArgs,
    #[command(flatten)]
    spacing: SpacingArgs,

    /// How several lines are lined up with each other
    #[arg(long, value_enum, default_value_t = AlignArg::Center)]
    align: AlignArg,

    /// The distance between lines, as a multiple of the font's own
    #[arg(long, value_name = "FACTOR", default_value_t = 1.0)]
    line_spacing: f64,

    #[command(flatten)]
    page: PageArgs,

    /// The SVG file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

#[derive(Debug, clap::Args)]
struct ArcArgs {
    /// The text: one line
    text: String,

    /// The radius of the circle, in millimetres
    #[arg(long, value_name = "MM", required_unless_present = "diameter_mm")]
    radius_mm: Option<f64>,

    /// The diameter of the circle, in millimetres
    #[arg(long, value_name = "MM", conflicts_with = "radius_mm")]
    diameter_mm: Option<f64>,

    /// Which part of the circle the text lies on
    #[arg(long, value_enum, default_value_t = SideArg::Top)]
    side: SideArg,

    /// Which line of the text lies on the circle
    #[arg(long, value_enum, default_value_t = OnArg::Baseline)]
    on: OnArg,

    /// Where the middle of the text falls, in degrees clockwise from the
    /// top of the circle; the middle of its side if not given
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    at_deg: Option<f64>,

    /// How the letters follow the curve
    #[arg(long, value_enum, default_value_t = CurveArg::Auto)]
    curve: CurveArg,

    /// The most of the circle the text may take, in degrees; with no size
    /// given, the text is made to take exactly this much
    #[arg(long, value_name = "DEG")]
    max_span_deg: Option<f64>,

    #[command(flatten)]
    font: FontArgs,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    spacing: SpacingArgs,
    #[command(flatten)]
    page: PageArgs,

    /// The SVG file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

#[derive(Debug, clap::Args)]
struct CircleArgs {
    /// The text over the top of the circle
    #[arg(long, value_name = "TEXT", required_unless_present = "bottom")]
    top: Option<String>,

    /// The text under the bottom of the circle
    #[arg(long, value_name = "TEXT")]
    bottom: Option<String>,

    /// The diameter of the circle, in millimetres
    #[arg(long, value_name = "MM", required_unless_present = "radius_mm")]
    diameter_mm: Option<f64>,

    /// The radius of the circle, in millimetres
    #[arg(long, value_name = "MM", conflicts_with = "diameter_mm")]
    radius_mm: Option<f64>,

    /// Which line of the text lies on the circle
    #[arg(long, value_enum, default_value_t = OnArg::Middle)]
    on: OnArg,

    /// Turn the whole design clockwise by this many degrees
    #[arg(
        long,
        value_name = "DEG",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    turn_deg: f64,

    /// How the letters follow the curve
    #[arg(long, value_enum, default_value_t = CurveArg::Auto)]
    curve: CurveArg,

    /// The most of the circle either text may take, in degrees
    #[arg(long, value_name = "DEG")]
    max_span_deg: Option<f64>,

    /// The least clear space between the two texts at each side, in
    /// degrees
    #[arg(long, value_name = "DEG", default_value_t = DEFAULT_GAP_DEG)]
    gap_deg: f64,

    #[command(flatten)]
    font: FontArgs,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    spacing: SpacingArgs,
    #[command(flatten)]
    page: PageArgs,

    /// The SVG file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ArrangementArg {
    /// First, middle, last shown as first, LAST, middle
    Traditional,
    /// As typed, all one size
    Block,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum LevelArg {
    /// The middles of the capitals level
    Middle,
    /// All on one baseline
    Baseline,
}

#[derive(Debug, clap::Args)]
struct MonogramArgs {
    /// The initials, or with --from-name a whole name
    letters: String,

    /// Take the initials from a name: the first letter of each word
    #[arg(long)]
    from_name: bool,

    /// How the initials are arranged
    #[arg(long, value_enum, default_value_t = ArrangementArg::Traditional)]
    arrangement: ArrangementArg,

    /// How many times larger than the others the middle initial is
    /// [default: 1.5 for traditional, 1 for block]
    #[arg(long, value_name = "FACTOR")]
    emphasis: Option<f64>,

    /// How smaller initials stand beside a larger one
    #[arg(long, value_enum, default_value_t = LevelArg::Middle)]
    level: LevelArg,

    /// Extra space between the initials, in ems of the largest; negative
    /// draws them together
    #[arg(
        long,
        value_name = "EM",
        default_value_t = 0.0,
        allow_negative_numbers = true
    )]
    letter_spacing: f64,

    /// Draw a ring round the monogram
    #[arg(long)]
    ring: bool,

    /// The width of the ring's band, in heights of the largest capital
    #[arg(long, value_name = "FACTOR", requires = "ring")]
    ring_thickness: Option<f64>,

    /// The clear space between the initials and the ring, in heights of
    /// the largest capital
    #[arg(long, value_name = "FACTOR", requires = "ring")]
    ring_gap: Option<f64>,

    #[command(flatten)]
    font: FontArgs,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    limits: LimitArgs,
    #[command(flatten)]
    page: PageArgs,

    /// The SVG file to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

#[derive(Debug, Clone, Copy, ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
enum FitArg {
    /// Every name as large as the width allows
    Each,
    /// One size for all: the largest at which every name fits
    Uniform,
}

#[derive(Debug, clap::Args)]
struct BatchArgs {
    /// Names to set, after any from --names
    #[arg(value_name = "NAME")]
    names: Vec<String>,

    /// A file of names, one to a line
    #[arg(long = "names", value_name = "FILE")]
    names_file: Option<PathBuf>,

    /// The width every name is fitted to, in millimetres
    #[arg(long, value_name = "MM", required_unless_present = "arc_radius_mm")]
    width_mm: Option<f64>,

    /// No name may be taller than this, in millimetres
    #[arg(long, value_name = "MM")]
    height_mm: Option<f64>,

    /// How the names fill the width
    #[arg(long, value_enum, default_value_t = FitArg::Each)]
    fit: FitArg,

    /// Where a name narrower than the width stands
    #[arg(long, value_enum, default_value_t = AlignArg::Center)]
    align: AlignArg,

    /// Set the names on an arc of a circle of this radius, in millimetres,
    /// instead of straight
    #[arg(long, value_name = "MM", requires = "max_span_deg")]
    arc_radius_mm: Option<f64>,

    /// For names on an arc: which part of the circle they lie on
    #[arg(long, value_enum, default_value_t = SideArg::Top, requires = "arc_radius_mm")]
    arc_side: SideArg,

    /// For names on an arc: which line of the text lies on the circle
    #[arg(long, value_enum, default_value_t = OnArg::Baseline, requires = "arc_radius_mm")]
    arc_on: OnArg,

    /// For names on an arc: how the letters follow the curve
    #[arg(long, value_enum, default_value_t = CurveArg::Auto, requires = "arc_radius_mm")]
    arc_curve: CurveArg,

    /// For names on an arc: the most of the circle a name may take, in
    /// degrees
    #[arg(long, value_name = "DEG", requires = "arc_radius_mm")]
    max_span_deg: Option<f64>,

    #[command(flatten)]
    font: FontArgs,
    #[command(flatten)]
    size: SizeArgs,
    #[command(flatten)]
    spacing: SpacingArgs,
    #[command(flatten)]
    page: PageArgs,

    /// Write a file per name into this folder
    #[arg(long, value_name = "FOLDER", required_unless_present = "sheet")]
    output_dir: Option<PathBuf>,

    /// Write one file with every name on it
    #[arg(long, value_name = "FILE")]
    sheet: Option<PathBuf>,

    /// How many names there are to a row of the sheet
    #[arg(long, value_name = "N", default_value_t = 1, requires = "sheet")]
    columns: usize,

    /// The space between names on the sheet, in millimetres
    #[arg(long, value_name = "MM", default_value_t = 5.0, requires = "sheet")]
    gap_mm: f64,
}

#[derive(Debug, clap::Args)]
struct FontsArgs {
    /// Describe this font: a bundled one, or one installed on this computer
    #[arg(long, value_name = "NAME", conflicts_with_all = ["font_file", "license"])]
    font: Option<String>,

    /// List the fonts installed on this computer, and the font files in its
    /// font folders that cannot be used, with the reason
    #[arg(long, conflicts_with_all = ["font", "font_file", "license"])]
    installed: bool,

    /// Describe this font file: every face it holds
    #[arg(long, value_name = "FILE", conflicts_with = "license")]
    font_file: Option<PathBuf>,

    /// Print the licence of this bundled font, as it was published
    #[arg(long, value_name = "NAME")]
    license: Option<String>,
}

/// A character that was replaced, as it is reported.
#[derive(Debug, Serialize)]
struct ReplacedReport {
    from: String,
    to: String,
}

fn replaced_report(replaced: &[Replaced]) -> Vec<ReplacedReport> {
    replaced
        .iter()
        .map(|entry| ReplacedReport {
            from: entry.from.to_string(),
            to: entry.to.to_string(),
        })
        .collect()
}

/// Tells the person which characters were replaced by plainer ones.
fn note_replaced(replaced: &[Replaced], font: &str, context: &Context) {
    if replaced.is_empty() {
        return;
    }
    let list: Vec<String> = replaced
        .iter()
        .map(|entry| {
            format!(
                "U+{:04X} by {}",
                u32::from(entry.from),
                match entry.to {
                    ' ' => "a space".to_owned(),
                    other => format!("\u{2018}{other}\u{2019}"),
                }
            )
        })
        .collect();
    context.note(&format!(
        "{font} lacks some characters of the text, which were replaced by plain ones it has: {}",
        list.join(", ")
    ));
}

/// Tells the person if `art` is larger than the machine can engrave flat.
fn note_if_large(art: &VectorArt, path: &Path, context: &Context) {
    let area = context.profile.working_area_mm;
    let size = art.size_mm;
    if size.width.get() > area.width.get() || size.height.get() > area.height.get() {
        context.note(&format!(
            "{} is {size:.1}, larger than the {area} working area of the {}",
            path.display(),
            context.profile.name
        ));
    }
}

/// A number of millimetres as it is shown: to a hundredth, without zeros
/// that say nothing.
fn mm(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What an action that sets one piece of lettering reports.
#[derive(Debug, Serialize)]
struct Report {
    /// The font, as a person would name it.
    font: String,
    /// The font size that resulted.
    font_size_mm: f64,
    /// The height of a capital at that size.
    cap_height_mm: f64,
    /// The size of the lettering itself, without any margin.
    ink_mm: Size,
    /// Characters the font lacks that were replaced by plain ones.
    replaced: Vec<ReplacedReport>,
    /// The file that was written.
    wrote: Vec<Written>,
}

impl Report {
    fn text(&self) -> String {
        let mut text = String::new();
        for file in &self.wrote {
            let _ = writeln!(text, "{}", file.line());
        }
        let _ = writeln!(text, "  Font            {}", self.font);
        let _ = writeln!(
            text,
            "  Capital height  {} mm (font size {} mm)",
            mm(self.cap_height_mm),
            mm(self.font_size_mm)
        );
        let _ = writeln!(
            text,
            "  Lettering       {} x {} mm",
            mm(self.ink_mm.width.get()),
            mm(self.ink_mm.height.get())
        );
        text
    }
}

/// Puts `lettering` on its page, writes it to `output` and reports.
fn finish(lettering: &Lettering, page: &Page, output: &Path, context: &Context) -> Result<()> {
    // The page is made, and so checked, before anything is written.
    let art = lettering.to_art(page)?;
    let ink = lettering.ink().map_or(art.size_mm, |bounds| bounds.size());
    let written = io::write_art(output, &art)?;
    note_replaced(&lettering.replaced, &lettering.font, context);
    note_if_large(&art, output, context);
    let report = Report {
        font: lettering.font.clone(),
        font_size_mm: lettering.em_mm,
        cap_height_mm: lettering.cap_height_mm,
        ink_mm: ink,
        replaced: replaced_report(&lettering.replaced),
        wrote: vec![written],
    };
    if context.json {
        print_json(&report)
    } else {
        print_text(&report.text());
        Ok(())
    }
}

/// Refuses an output that is the font file given.
fn keep_font_apart(font: &FontArgs, output: &Path) -> Result<()> {
    match &font.font_file {
        Some(file) => io::keep_apart(file, output),
        None => Ok(()),
    }
}

fn line(args: &LineArgs, context: &Context) -> Result<()> {
    keep_font_apart(&args.font, &args.output)?;
    let font = args.font.load()?;
    let lettering = Straight {
        lines: args.lines.clone(),
        align: args.align.into(),
        line_spacing: args.line_spacing,
        spacing: args.spacing.spacing(),
        sizing: sizing(&args.size, &args.limits),
    }
    .set(&font)?;
    finish(&lettering, &args.page.page(), &args.output, context)
}

fn arc(args: &ArcArgs, context: &Context) -> Result<()> {
    keep_font_apart(&args.font, &args.output)?;
    let font = args.font.load()?;
    let radius = args
        .radius_mm
        .or(args.diameter_mm.map(|diameter| diameter / 2.0))
        .unwrap_or(f64::NAN);
    let lettering = Arc {
        text: args.text.clone(),
        radius: Mm::new(radius),
        side: args.side.into(),
        on: args.on.into(),
        at_deg: args.at_deg,
        curve: args.curve.into(),
        spacing: args.spacing.spacing(),
        size: args.size.size(),
        max_span_deg: args.max_span_deg,
    }
    .set(&font)?;
    finish(&lettering, &args.page.page(), &args.output, context)
}

fn circle(args: &CircleArgs, context: &Context) -> Result<()> {
    keep_font_apart(&args.font, &args.output)?;
    let font = args.font.load()?;
    let diameter = args
        .diameter_mm
        .or(args.radius_mm.map(|radius| radius * 2.0))
        .unwrap_or(f64::NAN);
    let lettering = Circle {
        diameter: Mm::new(diameter),
        top: args.top.clone(),
        bottom: args.bottom.clone(),
        on: args.on.into(),
        turn_deg: args.turn_deg,
        curve: args.curve.into(),
        spacing: args.spacing.spacing(),
        size: args.size.size(),
        max_span_deg: args.max_span_deg,
        gap_deg: args.gap_deg,
    }
    .set(&font)?;
    finish(&lettering, &args.page.page(), &args.output, context)
}

fn monogram(args: &MonogramArgs, context: &Context) -> Result<()> {
    keep_font_apart(&args.font, &args.output)?;
    let font = args.font.load()?;
    let letters = if args.from_name {
        let initials = monogram::initials(&args.letters);
        if initials.is_empty() {
            return Err(monogram::no_initials(&args.letters));
        }
        initials
    } else {
        args.letters.clone()
    };
    let (arrangement, usual) = match args.arrangement {
        ArrangementArg::Traditional => (Arrangement::Traditional, TRADITIONAL_EMPHASIS),
        ArrangementArg::Block => (Arrangement::Block, 1.0),
    };
    let frame = args.ring.then(|| {
        let usual = Frame::default();
        Frame {
            thickness: args.ring_thickness.unwrap_or(usual.thickness),
            gap: args.ring_gap.unwrap_or(usual.gap),
        }
    });
    let lettering = Monogram {
        letters,
        arrangement,
        emphasis: args.emphasis.unwrap_or(usual),
        level: match args.level {
            LevelArg::Middle => Level::Middle,
            LevelArg::Baseline => Level::Baseline,
        },
        spacing: args.letter_spacing,
        frame,
        sizing: sizing(&args.size, &args.limits),
    }
    .set(&font)?;
    finish(&lettering, &args.page.page(), &args.output, context)
}

/// One name of a batch, as it is reported.
#[derive(Debug, Serialize)]
struct NameReport {
    name: String,
    cap_height_mm: f64,
    /// The size of the name's lettering.
    ink_mm: Size,
    /// The name's own file, if one was written.
    file: Option<String>,
}

/// What `text batch` reports.
#[derive(Debug, Serialize)]
struct BatchReport {
    font: String,
    fit: FitArg,
    /// The slot every name has: the set width, and the height the names
    /// need between them.
    slot_mm: Size,
    names: Vec<NameReport>,
    replaced: Vec<ReplacedReport>,
    wrote: Vec<Written>,
}

impl BatchReport {
    fn text(&self) -> String {
        let count = self.names.len();
        let mut text = format!(
            "{count} name{} in {}, each in a slot of {} x {} mm\n",
            if count == 1 { "" } else { "s" },
            self.font,
            mm(self.slot_mm.width.get()),
            mm(self.slot_mm.height.get())
        );
        let width = self
            .names
            .iter()
            .map(|name| name.name.chars().count())
            .max()
            .unwrap_or(0);
        for name in &self.names {
            let _ = writeln!(
                text,
                "  {:<width$}  capitals {} mm, lettering {} x {} mm",
                name.name,
                mm(name.cap_height_mm),
                mm(name.ink_mm.width.get()),
                mm(name.ink_mm.height.get())
            );
        }
        for file in &self.wrote {
            let _ = writeln!(text, "{}", file.line());
        }
        text
    }
}

/// Refuses a sheet that would land on one of the batch's own files: the
/// sheet is written last and would replace that name's file. The two are
/// told apart by name within one folder, ignoring case, as Windows and
/// macOS do; a file that does not exist yet cannot be resolved, so the
/// folders are compared as written, and resolved where they exist.
fn keep_sheet_apart(sheet: &Path, folder: &Path, files: &[(PathBuf, VectorArt)]) -> Result<()> {
    let resolve = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let sheet_folder = sheet.parent().unwrap_or(Path::new(""));
    let same_folder = resolve(sheet_folder) == resolve(folder)
        || (sheet_folder.as_os_str().is_empty() && folder == Path::new("."));
    let sheet_name = sheet
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase());
    let clash = same_folder
        && files.iter().any(|(path, _)| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                == sheet_name
        });
    if clash {
        Err(Error::invalid(
            "text batch",
            "sheet",
            format!(
                "{} is also the name of one of the batch's own files; give the sheet another name",
                sheet.display()
            ),
        ))
    } else {
        Ok(())
    }
}

fn batch(args: &BatchArgs, context: &Context) -> Result<()> {
    let mut names = match &args.names_file {
        Some(path) => batch::names(&io::read_text(path)?),
        None => Vec::new(),
    };
    names.extend(batch::names(&args.names.join("\n")));
    let font = args.font.load()?;

    let layout = match args.arc_radius_mm {
        Some(radius) => NameLayout::Arc {
            radius: Mm::new(radius),
            side: args.arc_side.into(),
            on: args.arc_on.into(),
            curve: args.arc_curve.into(),
            max_span_deg: args.max_span_deg.unwrap_or(f64::NAN),
        },
        None => NameLayout::Straight,
    };
    let fitted = Batch {
        names,
        layout,
        spacing: args.spacing.spacing(),
        width: Mm::new(args.width_mm.unwrap_or(0.0)),
        max_height: args.height_mm.map(Mm::new),
        size: args.size.size(),
        fit: match args.fit {
            FitArg::Each => Fit::Each,
            FitArg::Uniform => Fit::Uniform,
        },
        align: args.align.into(),
    }
    .set(&font)?;

    // Every page is made, and so checked, before any is written.
    let page = args.page.page();
    let listed: Vec<String> = fitted
        .names
        .iter()
        .map(|named| named.name.clone())
        .collect();
    let files: Vec<(PathBuf, VectorArt)> = match &args.output_dir {
        Some(folder) => batch::file_stems(&listed)
            .into_iter()
            .map(|stem| folder.join(format!("{stem}.svg")))
            .zip(fitted.pages(&page)?)
            .collect(),
        None => Vec::new(),
    };
    let sheet = match &args.sheet {
        Some(path) => {
            let grid = Grid {
                columns: args.columns,
                gap_x: Mm::new(args.gap_mm),
                gap_y: Mm::new(args.gap_mm),
            };
            Some((path.clone(), fitted.sheet(&grid, &page)?))
        }
        None => None,
    };

    // Nothing is written over what is read, and the sheet over no name's
    // file: every output is checked before the first is written, so that a
    // slip leaves no batch half written.
    for (output, _) in files.iter().chain(&sheet) {
        keep_font_apart(&args.font, output)?;
        if let Some(list) = &args.names_file {
            io::keep_apart(list, output)?;
        }
    }
    if let (Some((sheet, _)), Some(folder)) = (&sheet, &args.output_dir) {
        keep_sheet_apart(sheet, folder, &files)?;
    }

    let mut written = Vec::new();
    for (path, art) in files.iter().chain(&sheet) {
        written.push(io::write_art(path, art)?);
    }
    let mut replaced: Vec<Replaced> = Vec::new();
    for entry in fitted
        .names
        .iter()
        .flat_map(|named| &named.lettering.replaced)
    {
        if !replaced.contains(entry) {
            replaced.push(*entry);
        }
    }
    let font_name = fitted
        .names
        .first()
        .map(|named| named.lettering.font.clone())
        .unwrap_or_default();
    note_replaced(&replaced, &font_name, context);
    if let Some((path, art)) = &sheet {
        note_if_large(art, path, context);
    }
    if let Some((path, art)) = files.first() {
        note_if_large(art, path, context);
    }

    let report = BatchReport {
        font: font_name,
        fit: args.fit,
        slot_mm: fitted.slot,
        names: fitted
            .names
            .iter()
            .enumerate()
            .map(|(index, named)| NameReport {
                name: named.name.clone(),
                cap_height_mm: named.lettering.cap_height_mm,
                ink_mm: named
                    .lettering
                    .ink()
                    .map_or(Size::new(0.0, 0.0), |bounds| bounds.size()),
                file: files.get(index).map(|(path, _)| path.display().to_string()),
            })
            .collect(),
        replaced: replaced_report(&replaced),
        wrote: written,
    };
    if context.json {
        print_json(&report)
    } else {
        print_text(&report.text());
        Ok(())
    }
}

/// A bundled font, as `text fonts` lists it.
#[derive(Debug, Serialize)]
struct BundledReport {
    id: &'static str,
    family: &'static str,
    kind: &'static str,
    suits: &'static str,
    /// The weights the family has and the one used when none is asked for,
    /// if it has a range.
    weights: Option<Weights>,
    license: &'static str,
    copyright: &'static str,
    file: &'static str,
    sha256: &'static str,
}

#[derive(Debug, Serialize)]
struct Weights {
    lightest: f64,
    heaviest: f64,
    usual: f64,
}

fn bundled_report(bundled: &'static Bundled) -> Result<BundledReport> {
    let font = bundled.font()?;
    Ok(BundledReport {
        id: bundled.id,
        family: bundled.family,
        kind: bundled.kind,
        suits: bundled.suits,
        weights: font.axis(ember_text::font::WEIGHT).map(|axis| Weights {
            lightest: axis.min,
            heaviest: axis.max,
            usual: axis.value,
        }),
        license: bundled::LICENSE_NAME,
        copyright: bundled.copyright(),
        file: bundled.file,
        sha256: bundled.sha256,
    })
}

fn bundled_list(fonts: &[BundledReport]) -> String {
    let mut text = format!(
        "The bundled fonts, all under the {}:\n",
        bundled::LICENSE_NAME
    );
    let id_width = fonts.iter().map(|font| font.id.len()).max().unwrap_or(0);
    let family_width = fonts
        .iter()
        .map(|font| font.family.len())
        .max()
        .unwrap_or(0);
    for font in fonts {
        let weights = match &font.weights {
            Some(weights) => format!(
                "; weights {} to {}, usually {}",
                weights.lightest,
                weights.heaviest,
                weight_name(weights.usual)
            ),
            None => String::new(),
        };
        let _ = writeln!(
            text,
            "  {:<id_width$}  {:<family_width$}  {}{weights}",
            font.id, font.family, font.kind
        );
        let _ = writeln!(text, "  {:<id_width$}  {}", "", font.suits);
    }
    text.push_str(
        "`text fonts --installed` lists the fonts installed on this computer, which are\n\
         given by name the same way; any other font is given as a file: --font-file <FILE>.\n\
         `text fonts --license <NAME>` prints a font's licence.\n",
    );
    text
}

/// What `text fonts --installed` reports.
#[derive(Debug, Serialize)]
struct InstalledReport<'a> {
    /// The folders searched.
    folders: Vec<String>,
    /// What is offered.
    fonts: &'a [Installed],
    /// The font files that are not, and why.
    refused: &'a [Refused],
}

fn installed_list(report: &InstalledReport<'_>) -> String {
    let mut text = format!(
        "The fonts installed on this computer, in {}:\n",
        report.folders.join(", ")
    );
    if report.fonts.is_empty() {
        text.push_str("  none\n");
    }
    let width = report
        .fonts
        .iter()
        .map(|font| font.name.label().chars().count())
        .max()
        .unwrap_or(0);
    for font in report.fonts {
        let mut from = font.file.clone();
        if font.face > 0 {
            let _ = write!(from, ", face {}", font.face);
        }
        if let Some(kind) = font.kind() {
            let _ = write!(from, "; {kind}");
        }
        let _ = writeln!(text, "  {:<width$}  {from}", font.name.label());
    }
    if !report.refused.is_empty() {
        text.push_str("Font files that are not offered:\n");
        for refused in report.refused {
            let _ = writeln!(text, "  {}: {}", refused.file, refused.reason);
        }
    }
    text.push_str(
        "Set text in one with --font and its name as listed. A job set in an installed font\n\
         is set the same only where that font is installed; a bundled font is the same anywhere.\n",
    );
    text
}

fn installed(context: &Context) -> Result<()> {
    let computer = ThisComputer::new();
    let catalogue = computer.catalogue();
    let report = InstalledReport {
        folders: computer
            .folders()
            .iter()
            .map(|folder| folder.display().to_string())
            .collect(),
        fonts: &catalogue.fonts,
        refused: &catalogue.refused,
    };
    if context.json {
        print_json(&report)
    } else {
        print_text(&installed_list(&report));
        Ok(())
    }
}

/// What `text fonts` says of one font or font file.
#[derive(Debug, Serialize)]
struct Described {
    /// The bundled font's id, or the file's name.
    font: String,
    /// The licence the font is bundled under, for a bundled one.
    license: Option<&'static str>,
    /// For a bundled font, its name at the weight it is set in unless
    /// another is asked for.
    set_as: Option<String>,
    faces: Vec<FaceInfo>,
}

impl Described {
    fn text(&self) -> String {
        const LABEL: usize = 12;
        let mut text = String::new();
        for face in &self.faces {
            let name = self.set_as.as_deref().unwrap_or(&face.full_name);
            let _ = writeln!(text, "{}: {name}", self.font);
            let mut line = |label: &str, value: &str| {
                let _ = writeln!(text, "  {label:<LABEL$}{value}");
            };
            if self.faces.len() > 1 {
                line("Face", &face.face.to_string());
            }
            line("Family", &face.family);
            match &self.set_as {
                Some(name) if *name != face.full_name => line(
                    "Style",
                    &format!("{} in the file; set as {name}", face.style),
                ),
                _ => line("Style", &face.style),
            }
            if let Some(version) = &face.version {
                line("Version", version);
            }
            line(
                "Glyphs",
                &format!("{}, {}", face.glyphs, face.outlines.label()),
            );
            line("Kerning", face.kerning.label());
            for axis in &face.axes {
                line(
                    "Varies by",
                    &format!(
                        "{} ({}), from {} to {}; {} unless asked",
                        axis.name, axis.tag, axis.min, axis.max, axis.value
                    ),
                );
            }
            if let Some(copyright) = &face.copyright {
                line("Copyright", first_line(copyright));
            }
            match (self.license, &face.license) {
                (Some(license), _) => line("Licence", license),
                (None, Some(stated)) => line("Licence", first_line(stated)),
                (None, None) => line("Licence", "none stated in the font"),
            }
        }
        text
    }
}

/// The first line of a notice, which is all a summary has room for.
fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

fn fonts(args: &FontsArgs, context: &Context) -> Result<()> {
    if let Some(name) = &args.license {
        let font = bundled_font(name)?;
        return if context.json {
            print_json(&serde_json::json!({
                "font": font.id,
                "license": bundled::LICENSE_NAME,
                "text": font.license,
            }))
        } else {
            print_text(font.license);
            if !font.license.ends_with('\n') {
                print_text("\n");
            }
            Ok(())
        };
    }
    if args.installed {
        return installed(context);
    }
    let described = match (&args.font_file, &args.font) {
        (Some(path), _) => {
            let bytes = read_font_file(path)?;
            Some(Described {
                font: path.display().to_string(),
                license: None,
                set_as: None,
                faces: Font::faces(&bytes).map_err(|error| of_file(error, path))?,
            })
        }
        (None, Some(name)) => Some(match named_font(name)? {
            Named::Bundled(bundled) => {
                let font = bundled.font()?;
                Described {
                    font: bundled.id.to_owned(),
                    license: Some(bundled::LICENSE_NAME),
                    set_as: Some(font.label()),
                    faces: vec![font.info().clone()],
                }
            }
            Named::Installed(installed) => {
                let font = installed_font(&installed)?;
                Described {
                    font: installed.file.clone(),
                    license: None,
                    set_as: Some(installed.name.label()),
                    faces: vec![font.info().clone()],
                }
            }
        }),
        (None, None) => None,
    };
    match described {
        Some(described) => {
            if context.json {
                print_json(&described)
            } else {
                print_text(&described.text());
                Ok(())
            }
        }
        None => {
            let fonts: Vec<BundledReport> = bundled::ALL
                .iter()
                .map(bundled_report)
                .collect::<Result<_>>()?;
            if context.json {
                print_json(&fonts)
            } else {
                print_text(&bundled_list(&fonts));
                Ok(())
            }
        }
    }
}

/// Runs `text`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Line(args) => line(args, context),
        Action::Arc(args) => arc(args, context),
        Action::Circle(args) => circle(args, context),
        Action::Monogram(args) => monogram(args, context),
        Action::Batch(args) => batch(args, context),
        Action::Fonts(args) => fonts(args, context),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::What;

    #[test]
    fn millimetres_are_shown_to_a_hundredth_without_idle_zeros() {
        assert_eq!(mm(60.0), "60");
        assert_eq!(mm(14.2304), "14.23");
        assert_eq!(mm(8.6), "8.6");
        assert_eq!(mm(0.005), "0.01");
        assert_eq!(mm(100.0), "100");
    }

    #[test]
    fn a_piece_of_lettering_is_reported_in_a_few_lines() {
        let report = Report {
            font: "Montserrat SemiBold".to_owned(),
            font_size_mm: 12.3,
            cap_height_mm: 8.61,
            ink_mm: Size::new(60.0, 11.4567),
            replaced: Vec::new(),
            wrote: vec![Written {
                path: "jeff.svg".to_owned(),
                what: What::Svg {
                    size_mm: Size::new(60.0, 11.4567),
                    layers: 1,
                    paths: 4,
                },
            }],
        };
        let expected = "\
wrote jeff.svg: 60 x 11.4567 mm, 1 layer, 4 paths
  Font            Montserrat SemiBold
  Capital height  8.61 mm (font size 12.3 mm)
  Lettering       60 x 11.46 mm
";
        assert_eq!(report.text(), expected);
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            serde_json::json!({
                "font": "Montserrat SemiBold",
                "font_size_mm": 12.3,
                "cap_height_mm": 8.61,
                "ink_mm": { "width": 60.0, "height": 11.4567 },
                "replaced": [],
                "wrote": [{
                    "path": "jeff.svg", "kind": "svg",
                    "size_mm": { "width": 60.0, "height": 11.4567 },
                    "layers": 1, "paths": 4
                }]
            })
        );
    }

    #[test]
    fn a_batch_is_reported_name_by_name() {
        let report = BatchReport {
            font: "Pacifico Regular".to_owned(),
            fit: FitArg::Uniform,
            slot_mm: Size::new(60.0, 20.5),
            names: vec![
                NameReport {
                    name: "Ada".to_owned(),
                    cap_height_mm: 12.0,
                    ink_mm: Size::new(34.5, 15.25),
                    file: Some("out/01-Ada.svg".to_owned()),
                },
                NameReport {
                    name: "Grace Hopper".to_owned(),
                    cap_height_mm: 12.0,
                    ink_mm: Size::new(60.0, 20.5),
                    file: Some("out/02-Grace-Hopper.svg".to_owned()),
                },
            ],
            replaced: Vec::new(),
            wrote: Vec::new(),
        };
        let expected = "\
2 names in Pacifico Regular, each in a slot of 60 x 20.5 mm
  Ada           capitals 12 mm, lettering 34.5 x 15.25 mm
  Grace Hopper  capitals 12 mm, lettering 60 x 20.5 mm
";
        assert_eq!(report.text(), expected);
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["fit"], "uniform");
        assert_eq!(json["names"][1]["file"], "out/02-Grace-Hopper.svg");
        assert_eq!(json["slot_mm"]["width"], 60.0);
    }

    #[test]
    fn the_list_of_fonts_names_every_bundled_font_and_fits_a_terminal() {
        let fonts: Vec<BundledReport> = bundled::ALL
            .iter()
            .map(|font| bundled_report(font).unwrap())
            .collect();
        let text = bundled_list(&fonts);
        for font in &bundled::ALL {
            assert!(text.contains(font.id), "{} is not listed", font.id);
            assert!(text.contains(font.family), "{} is not listed", font.family);
        }
        assert!(text.contains("SIL Open Font License 1.1"), "{text}");
        assert!(
            text.contains("weights 100 to 900, usually SemiBold"),
            "{text}"
        );
        assert!(
            text.lines().all(|line| line.chars().count() <= 100),
            "{text}"
        );
    }

    #[test]
    fn an_unknown_font_is_refused_with_the_ones_there_are() {
        let error = bundled_font("Helvetica").unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("there is no bundled font called \"Helvetica\""),
            "{message}"
        );
        assert!(
            message.contains("montserrat, baskerville, bebas"),
            "{message}"
        );
        assert!(message.contains("--font-file"), "{message}");
    }
}
