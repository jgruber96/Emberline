//! `emberline-cli sim`: the burn preview, the calibration cards, reading a
//! card back and the logbook (brief sections 4.5 and 4.6).
//!
//! The whole of `ember-sim` from the command line:
//!
//! - `sim preview` draws what a file for xTool Studio is predicted to leave
//!   on the material: the actual file, a PNG or an SVG that Emberline
//!   wrote. With `--rotary` it is redrawn as it sits on the object.
//! - `sim compare` draws two rasters side by side at one scale: two dithers,
//!   or two line intervals.
//! - `sim card` writes a calibration card: the grey ramp, the dither
//!   methods, the line intervals, or text and line widths.
//! - `sim read` turns a burned grey ramp into the material's tone curve,
//!   from a photo of it or from two patches counted by eye.
//! - `sim logbook` records what worked, shows it, lists it, and starts a job
//!   from it.
//!
//! The material is named the same way throughout: `--job`, or `--material`
//! (or `--burns` where no logbook is involved), with `--module` for the
//! laser where the material or the job does not settle it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::id::ModuleId;
use ember_core::job::{Job, Operation};
use ember_core::machine::LaserModule;
use ember_core::material::{BurnResult, Material};
use ember_core::raster::BurnRaster;
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;
use ember_core::vector::{Point, VectorArt};
use ember_core::warp::{Identity, Warp};
use ember_geom::rotary::RotarySetup;
use ember_job::calibration::{self, FoundCard};
use ember_photo::dither::Method;
use ember_photo::{Settings, Source, Target};
use ember_sim::card::dither::{self as dither_card, Panel};
use ember_sim::card::intervals::{self as interval_card, IntervalSpec};
use ember_sim::card::legibility::{self as legibility_card, LegibilitySpec};
use ember_sim::card::ramp::{self as ramp_card, RampSpec, RampTicket};
use ember_sim::card::{Artwork, Card};
use ember_sim::logbook::{LogbookEntry, LogbookKey};
use ember_sim::preview::{self, Appearance, ArtOptions, BurnOptions, Preview, Spot, View};
use ember_sim::readback::{self, Reading};

use crate::context::{Context, print_json, print_text};
use crate::io::{self, Export, Written};

/// The arguments of `sim`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Draw what a file for xTool Studio will look like burned
    ///
    /// Reads a PNG or an SVG that Emberline wrote and writes a picture of
    /// the finished piece: dots at the laser's real spot size, overlapping
    /// as they do, on the material's own colours. The preview is a model,
    /// not a promise: it shows what the spot, the line interval and the
    /// material's tone curve predict, and the material has the last word.
    Preview(Box<PreviewArgs>),
    /// Draw two rasters side by side at one scale
    ///
    /// For comparing two dither methods, or two line intervals: each is
    /// drawn over the same area, the larger of the two, at the same scale.
    Compare(Box<CompareArgs>),
    /// Write a calibration card to burn
    #[command(subcommand)]
    Card(CardAction),
    /// Read a burned grey ramp back into the material's tone curve
    ///
    /// From a photo of the card, or from two patches counted by eye
    /// (--first and --last). Writes the reading, which `sim logbook record`
    /// and `sim preview` take.
    Read(Box<ReadArgs>),
    /// Record what worked on a material, show it, and start a job from it
    #[command(subcommand)]
    Logbook(LogbookAction),
}

/// Which material, which laser, and what is already known of them.
#[derive(Debug, clap::Args)]
struct MaterialArgs {
    /// A job document: its material, its laser module and its layers' line
    /// intervals and tone curves are used
    #[arg(long, value_name = "FILE", conflicts_with_all = ["material", "burns"])]
    job: Option<PathBuf>,

    /// The material, by the id `materials` lists for it, such as wood or
    /// slate
    #[arg(long, value_name = "ID", conflicts_with = "burns")]
    material: Option<String>,

    /// For a material that is not built in: whether a burn comes out light
    /// or dark on it
    #[arg(long, value_name = "HOW", value_parser = parse_burns)]
    burns: Option<BurnResult>,

    /// The laser module, by its id in the machine profile; left out, it is
    /// the job's, or the first module that takes the material
    #[arg(long, value_name = "ID")]
    module: Option<String>,
}

/// Where a preview finds what has been measured of the material.
#[derive(Debug, clap::Args)]
struct KnownArgs {
    /// A logbook folder: the entry for the material, the module and the
    /// kind of burn gives the tone curve and the material's colours
    #[arg(long, value_name = "FOLDER")]
    logbook: Option<PathBuf>,

    /// A reading of a grey ramp (`sim read` writes one): its tone curve and
    /// colours are used ahead of the job's and the logbook's
    #[arg(long, value_name = "FILE")]
    reading: Option<PathBuf>,
}

/// The arguments of `sim preview`.
#[derive(Debug, clap::Args)]
struct PreviewArgs {
    /// The file to preview: a PNG or an SVG that Emberline wrote
    file: PathBuf,

    /// The picture to write, as a PNG
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    #[command(flatten)]
    material: MaterialArgs,

    #[command(flatten)]
    known: KnownArgs,

    /// The width of the picture, in pixels
    #[arg(long, value_name = "PX", default_value_t = 1024)]
    width: u32,

    /// Show only this part of the file, in millimetres from its top-left
    /// corner: left, top, width and height. Close in, single dots show
    #[arg(long, value_name = "X,Y,W,H", value_parser = parse_area, conflicts_with = "rotary")]
    area: Option<[f64; 4]>,

    /// An SVG: the line interval its filled layers are engraved at, as
    /// xTool Studio states it, in whole lines per cm from 10 to 300. Left
    /// out, it is the job's, the logbook's or the one that matches the spot
    #[arg(long, value_name = "N")]
    lines_per_cm: Option<u32>,

    /// An SVG: how strongly a layer marks, from 0 to 1, by its name, as
    /// NAME=N; repeat for each layer. A layer not named marks fully
    #[arg(long = "strength", value_name = "NAME=N", value_parser = parse_strength)]
    strengths: Vec<(String, f64)>,

    /// A rotary setup document (`geom rotary --save-setup` writes one):
    /// the preview is redrawn as the design sits on the object
    #[arg(long, value_name = "FILE")]
    rotary: Option<PathBuf>,
}

/// The arguments of `sim compare`.
#[derive(Debug, clap::Args)]
struct CompareArgs {
    /// The first raster: a PNG that Emberline wrote; drawn on the left
    first: PathBuf,

    /// The second raster; drawn on the right
    second: PathBuf,

    /// The picture to write, as a PNG
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    #[command(flatten)]
    material: MaterialArgs,

    #[command(flatten)]
    known: KnownArgs,

    /// The width of each of the two pictures, in pixels
    #[arg(long, value_name = "PX", default_value_t = 800)]
    width: u32,
}

#[derive(Debug, clap::Subcommand)]
enum CardAction {
    /// The grey ramp: patches from nothing to everything, to be burned,
    /// photographed and read back with `sim read`
    ///
    /// Writes the card and its ticket, a document that says where each
    /// patch is and what it holds; keep the two together.
    Ramp(Box<RampArgs>),
    /// One picture dithered with each method, side by side
    Dither(Box<DitherArgs>),
    /// The same patches made for each of several line intervals, one file
    /// each
    Intervals(Box<IntervalsArgs>),
    /// Text, lines and gaps at falling sizes, as vector artwork
    Legibility(Box<LegibilityArgs>),
}

/// What every card has.
#[derive(Debug, clap::Args)]
struct CardCommon {
    /// The folder to write the card into
    #[arg(short, long, value_name = "FOLDER")]
    output: PathBuf,

    /// A line engraved on the card, such as the material and the power and
    /// speed it is burned at, so that it says what it is a year on: capital
    /// letters, digits and common punctuation, at most 40
    #[arg(long, value_name = "TEXT")]
    note: Option<String>,
}

/// Which laser a raster card is made for.
#[derive(Debug, clap::Args)]
struct SpotArgs {
    /// The laser module, by its id in the machine profile, whose spot
    /// decides the line interval that is not given; left out, the first
    #[arg(long, value_name = "ID")]
    module: Option<String>,
}

/// The arguments of `sim card ramp`.
#[derive(Debug, clap::Args)]
struct RampArgs {
    #[command(flatten)]
    common: CardCommon,

    #[command(flatten)]
    spot: SpotArgs,

    /// A ramp in power instead of dots, for engraving in grayscale
    #[arg(long)]
    grayscale: bool,

    /// The line interval, in whole lines per cm from 10 to 300; left out,
    /// the one that matches the laser's spot
    #[arg(long, value_name = "N")]
    lines_per_cm: Option<u32>,

    /// How many patches, from nothing to everything in equal steps: 2 to 64
    #[arg(long, value_name = "N", default_value_t = 21)]
    steps: u32,

    /// The side of a patch, in millimetres: 3 to 30
    #[arg(long, value_name = "MM", default_value_t = 6.0)]
    patch_mm: f64,
}

/// The arguments of `sim card dither`.
#[derive(Debug, clap::Args)]
struct DitherArgs {
    #[command(flatten)]
    common: CardCommon,

    #[command(flatten)]
    spot: SpotArgs,

    /// The material, by the id `materials` lists for it: it says whether
    /// the picture is inverted
    #[arg(long, value_name = "ID", conflicts_with = "burns")]
    material: Option<String>,

    /// For a material that is not built in: whether a burn comes out light
    /// or dark on it
    #[arg(long, value_name = "HOW", value_parser = parse_burns)]
    burns: Option<BurnResult>,

    /// The methods to compare, separated by commas; `photo methods` lists
    /// them. Left out, every one
    #[arg(long, value_name = "LIST", value_delimiter = ',', value_parser = parse_method)]
    methods: Vec<Method>,

    /// The line interval, in whole lines per cm from 10 to 300; left out,
    /// the one that matches the laser's spot
    #[arg(long, value_name = "N")]
    lines_per_cm: Option<u32>,

    /// The size of each panel in millimetres, as WIDTH,HEIGHT
    #[arg(long, value_name = "W,H", value_parser = parse_size, default_value = "20,16")]
    panel_mm: Size,
}

/// The arguments of `sim card intervals`.
#[derive(Debug, clap::Args)]
struct IntervalsArgs {
    #[command(flatten)]
    common: CardCommon,

    #[command(flatten)]
    spot: SpotArgs,

    /// Strips in power instead of dots, for engraving in grayscale
    #[arg(long)]
    grayscale: bool,

    /// The line intervals to compare, in whole lines per cm from 10 to 300,
    /// separated by commas. Left out, six around the one that matches the
    /// laser's spot
    #[arg(long, value_name = "LIST", value_delimiter = ',')]
    lines_per_cm: Vec<u32>,
}

/// The arguments of `sim card legibility`.
#[derive(Debug, clap::Args)]
struct LegibilityArgs {
    #[command(flatten)]
    common: CardCommon,

    /// A card to score, single lines, instead of one to fill
    #[arg(long)]
    score: bool,

    /// The heights of text to try, in millimetres, separated by commas
    #[arg(long, value_name = "LIST", value_delimiter = ',')]
    text_mm: Vec<f64>,

    /// The widths of line and gap to try, in millimetres, separated by
    /// commas
    #[arg(long, value_name = "LIST", value_delimiter = ',')]
    widths_mm: Vec<f64>,
}

/// The arguments of `sim read`.
#[derive(Debug, clap::Args)]
struct ReadArgs {
    /// A photo of the burned card: a PNG, a JPEG or a HEIC, square on and
    /// evenly lit, without flash
    #[arg(required_unless_present = "first")]
    photo: Option<PathBuf>,

    /// The card's ticket, written beside it by `sim card ramp`
    #[arg(long, value_name = "FILE")]
    ticket: PathBuf,

    /// The reading to write, as a document
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    /// Where the card's four corners are in the photo, in its pixels:
    /// top-left, top-right, bottom-right and bottom-left, as eight numbers.
    /// Left out, the photo is taken to be cropped to the card
    #[arg(long, value_name = "X,Y,...", value_parser = parse_corners, requires = "photo")]
    corners: Option<[Point; 4]>,

    /// Find the card in the photo by its corner squares, however it is
    /// turned, instead of giving its corners
    #[arg(long, requires = "photo", conflicts_with = "corners")]
    find_card: bool,

    /// By eye: the number of the first patch on which any mark shows,
    /// counting the blank patch as 0
    #[arg(long, value_name = "N", requires = "last", conflicts_with = "photo")]
    first: Option<usize>,

    /// By eye: the number of the last patch that can still be told from the
    /// one after it
    #[arg(long, value_name = "N", requires = "first")]
    last: Option<usize>,
}

#[derive(Debug, clap::Subcommand)]
enum LogbookAction {
    /// Record the settings that worked, with the tone curve and a photo
    ///
    /// Writes one entry, for the material, the laser module and the kind of
    /// burn, into the logbook folder; an entry already there for the same
    /// three is replaced.
    Record(Box<RecordArgs>),
    /// Show the entry for a material, a laser module and a kind of burn
    Show(Box<ShowArgs>),
    /// List every entry in the logbook folder
    ///
    /// An entry that cannot be read is named on standard error and left
    /// out; the others are listed all the same.
    List(ListArgs),
    /// Start a job from the logbook
    ///
    /// Each layer of the job that has an entry for the job's material and
    /// module and its own kind of burn takes the entry's settings, marked
    /// proven, its line interval and its tone curve.
    Apply(Box<ApplyArgs>),
}

/// What an entry is the entry of.
#[derive(Debug, clap::Args)]
struct EntryOf {
    /// The logbook folder
    #[arg(long, value_name = "FOLDER")]
    logbook: PathBuf,

    /// A job document, for its material and its laser module
    #[arg(long, value_name = "FILE", conflicts_with = "material")]
    job: Option<PathBuf>,

    /// The material, by the id `materials` lists for it
    #[arg(long, value_name = "ID")]
    material: Option<String>,

    /// The laser module, by its id in the machine profile; left out, it is
    /// the job's, or the first module that takes the material
    #[arg(long, value_name = "ID")]
    module: Option<String>,

    /// The kind of burn: dither-engrave, grayscale-engrave, fill-engrave or
    /// score
    #[arg(long, value_name = "KIND", value_parser = parse_operation)]
    operation: Option<Operation>,
}

/// The arguments of `sim logbook record`.
#[derive(Debug, clap::Args)]
struct RecordArgs {
    #[command(flatten)]
    entry: EntryOf,

    /// The power that was burned, in per cent
    #[arg(long, value_name = "PERCENT")]
    power: f64,

    /// The speed that was burned, in millimetres a second
    #[arg(long, value_name = "MM/S")]
    speed: f64,

    /// How many passes
    #[arg(long, value_name = "N", default_value_t = 1)]
    passes: u32,

    /// The line interval, in whole lines per cm from 10 to 300; left out,
    /// the reading's. A score has none
    #[arg(long, value_name = "N")]
    lines_per_cm: Option<u32>,

    /// A reading of a grey ramp burned with these settings (`sim read`
    /// writes one): its tone curve and colours are recorded
    #[arg(long, value_name = "FILE")]
    reading: Option<PathBuf>,

    /// Anything worth remembering
    #[arg(long, value_name = "TEXT", default_value = "")]
    notes: String,

    /// A photo of the result, a PNG, a JPEG or a HEIC: kept beside the entry
    #[arg(long, value_name = "FILE")]
    photo: Option<PathBuf>,

    /// The day it was burned, as 2026-12-09
    #[arg(long, value_name = "DAY")]
    date: Option<String>,
}

/// The arguments of `sim logbook show`.
#[derive(Debug, clap::Args)]
struct ShowArgs {
    #[command(flatten)]
    entry: EntryOf,
}

/// The arguments of `sim logbook list`.
#[derive(Debug, clap::Args)]
struct ListArgs {
    /// The logbook folder
    #[arg(long, value_name = "FOLDER")]
    logbook: PathBuf,
}

/// The arguments of `sim logbook apply`.
#[derive(Debug, clap::Args)]
struct ApplyArgs {
    /// The job document to start from
    job: PathBuf,

    /// The logbook folder
    #[arg(long, value_name = "FOLDER")]
    logbook: PathBuf,

    /// The job document to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,
}

// ---------------------------------------------------------------------------
// Parsing what is typed.

/// A name as it may be typed: lower case, with `-` for `_`.
fn typed(text: &str) -> String {
    text.trim().to_lowercase().replace('-', "_")
}

fn numbers(text: &str, count: usize, what: &str) -> std::result::Result<Vec<f64>, String> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|part| part.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| format!("{text:?} is not {count} numbers: {what}"))?;
    if numbers.len() != count {
        return Err(format!(
            "{text:?} is {} numbers; {count} are needed: {what}",
            numbers.len()
        ));
    }
    if numbers.iter().any(|number| !number.is_finite()) {
        return Err(format!("{text:?} holds a number that is not finite"));
    }
    Ok(numbers)
}

fn parse_area(text: &str) -> std::result::Result<[f64; 4], String> {
    let n = numbers(text, 4, "left,top,width,height in millimetres")?;
    Ok([n[0], n[1], n[2], n[3]])
}

fn parse_size(text: &str) -> std::result::Result<Size, String> {
    let n = numbers(text, 2, "width,height in millimetres")?;
    Ok(Size::new(n[0], n[1]))
}

fn parse_corners(text: &str) -> std::result::Result<[Point; 4], String> {
    let n = numbers(
        text,
        8,
        "x,y of the top-left, top-right, bottom-right and bottom-left corners",
    )?;
    Ok([
        Point::new(n[0], n[1]),
        Point::new(n[2], n[3]),
        Point::new(n[4], n[5]),
        Point::new(n[6], n[7]),
    ])
}

fn parse_strength(text: &str) -> std::result::Result<(String, f64), String> {
    let (name, value) = text
        .rsplit_once('=')
        .ok_or_else(|| format!("{text:?} is not NAME=N"))?;
    let value: f64 = value
        .trim()
        .parse()
        .map_err(|_| format!("{value:?} is not a number"))?;
    Ok((name.to_owned(), value))
}

fn parse_burns(text: &str) -> std::result::Result<BurnResult, String> {
    BurnResult::ALL
        .into_iter()
        .find(|burn| burn.label() == typed(text))
        .ok_or_else(|| format!("{text:?} is neither light nor dark"))
}

fn parse_method(text: &str) -> std::result::Result<Method, String> {
    Method::ALL
        .into_iter()
        .find(|method| method.id() == typed(text))
        .ok_or_else(|| {
            let names: Vec<String> = Method::ALL
                .iter()
                .map(|method| method.id().replace('_', "-"))
                .collect();
            format!(
                "{text:?} is not a dither method; they are: {}",
                names.join(", ")
            )
        })
}

/// The name of a kind of burn as it is typed: `dither-engrave`.
fn operation_id(operation: Operation) -> &'static str {
    match operation {
        Operation::DitherEngrave => "dither-engrave",
        Operation::GrayscaleEngrave => "grayscale-engrave",
        Operation::FillEngrave => "fill-engrave",
        Operation::Score => "score",
    }
}

fn parse_operation(text: &str) -> std::result::Result<Operation, String> {
    Operation::ALL
        .into_iter()
        .find(|operation| typed(operation_id(*operation)) == typed(text))
        .ok_or_else(|| {
            let names: Vec<&str> = Operation::ALL.into_iter().map(operation_id).collect();
            format!(
                "{text:?} is not a kind of burn; they are: {}",
                names.join(", ")
            )
        })
}

// ---------------------------------------------------------------------------
// Which material, which laser.

/// A built-in material by the id it is typed with.
fn builtin_material(id: &str) -> Result<Material> {
    let builtin = Material::builtin();
    let wanted = typed(id).replace('_', "-");
    builtin
        .iter()
        .find(|material| material.id.as_str() == wanted)
        .cloned()
        .ok_or_else(|| {
            let ids: Vec<&str> = builtin.iter().map(|m| m.id.as_str()).collect();
            Error::invalid(
                "arguments",
                "material",
                format!(
                    "{id:?} is not a built-in material; they are: {}. For any other, give a job \
                     with --job, or say how it burns with --burns light or --burns dark",
                    ids.join(", ")
                ),
            )
        })
}

/// The laser module: the one named, else the job's, else the machine's
/// first that takes the material, else its first.
fn module_for<'a>(
    context: &'a Context,
    named: Option<&str>,
    job: Option<&Job>,
    material: Option<&Material>,
) -> Result<&'a LaserModule> {
    let profile = &context.profile;
    if let Some(id) = named {
        let id = ModuleId::new(id.trim())?;
        return profile.module(&id).ok_or_else(|| {
            let ids: Vec<&str> = profile.modules.iter().map(|m| m.id.as_str()).collect();
            Error::invalid(
                "arguments",
                "module",
                format!(
                    "{id} is not a module of the machine; its modules are: {}",
                    ids.join(", ")
                ),
            )
        });
    }
    let found = match job {
        Some(job) => profile.module(&job.module),
        None => material
            .and_then(|material| {
                material
                    .lasers
                    .iter()
                    .find_map(|&kind| profile.module_of_kind(kind))
            })
            .or(profile.modules.first()),
    };
    found.ok_or_else(|| Error::invalid("machine profile", "modules", "has no such laser module"))
}

/// Tells the person if the material is on the do-not-laser list.
fn warn_if_dangerous(material: &Material, context: &Context) {
    for entry in material.do_not_laser() {
        context.note(&format!(
            "{} is on the do-not-laser list ({}): {}",
            material.name, entry.name, entry.danger
        ));
    }
}

/// The material and laser a preview or a card is for.
struct Subject<'a> {
    /// The material, where one was named; only its burn result where
    /// `--burns` was given.
    material: Option<Material>,
    burns: BurnResult,
    module: &'a LaserModule,
    job: Option<Job>,
}

impl MaterialArgs {
    fn subject<'a>(&self, context: &'a Context) -> Result<Subject<'a>> {
        let job: Option<Job> = match &self.job {
            Some(path) => {
                let job: Job = io::read_document(path)?;
                job.validate(&context.profile)?;
                Some(job)
            }
            None => None,
        };
        let material = match (&job, &self.material) {
            (Some(job), _) => Some(job.material.clone()),
            (None, Some(id)) => Some(builtin_material(id)?),
            (None, None) => None,
        };
        let burns = match (&material, self.burns) {
            (Some(material), _) => material.burn_result,
            (None, Some(burns)) => burns,
            (None, None) => {
                return Err(Error::invalid(
                    "arguments",
                    "material",
                    "say what the material is: --material with a built-in material's id, \
                     --burns light or --burns dark, or --job with a job document",
                ));
            }
        };
        if let Some(material) = &material {
            warn_if_dangerous(material, context);
        }
        let module = module_for(
            context,
            self.module.as_deref(),
            job.as_ref(),
            material.as_ref(),
        )?;
        Ok(Subject {
            material,
            burns,
            module,
            job,
        })
    }
}

/// Where a tone curve came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum CurveFrom {
    /// `--reading`.
    Reading,
    /// A layer of `--job`.
    Job,
    /// An entry of `--logbook`.
    Logbook,
}

impl CurveFrom {
    fn label(self) -> &'static str {
        match self {
            CurveFrom::Reading => "the reading",
            CurveFrom::Job => "the job",
            CurveFrom::Logbook => "the logbook",
        }
    }
}

/// What is known of the material: a reading, and the logbook.
struct Known {
    reading: Option<Reading>,
    logbook: Option<PathBuf>,
}

impl KnownArgs {
    fn load(&self) -> Result<Known> {
        Ok(Known {
            reading: self.reading.as_deref().map(io::read_document).transpose()?,
            logbook: self.logbook.clone(),
        })
    }
}

impl Known {
    /// The logbook's entry for `operation` on the subject, if the logbook
    /// has one.
    fn entry(&self, subject: &Subject<'_>, operation: Operation) -> Result<Option<LogbookEntry>> {
        let Some(folder) = &self.logbook else {
            return Ok(None);
        };
        let Some(material) = &subject.material else {
            return Err(Error::invalid(
                "arguments",
                "logbook",
                "the logbook is kept by material: name it with --material or --job",
            ));
        };
        let key = LogbookKey {
            material: material.id.clone(),
            module: subject.module.id.clone(),
            operation,
        };
        read_entry(folder, &key)
    }

    /// The tone curve for a raster of `operation` at `pitch`: the reading's,
    /// else the job's, else the logbook's, whichever is first for that kind
    /// of raster at that interval. A curve belongs to the interval it was
    /// measured at; one for another is said and not used.
    fn tone_curve(
        &self,
        subject: &Subject<'_>,
        operation: Operation,
        pitch: LineInterval,
        context: &Context,
    ) -> Result<Option<(ToneCurve, CurveFrom)>> {
        if let Some(reading) = &self.reading {
            if reading.operation == operation && reading.line_interval_mm == pitch {
                return Ok(Some((reading.tone_curve.clone(), CurveFrom::Reading)));
            }
            context.note(&format!(
                "the reading is for a {} at {}, and the file is a {operation} at {pitch}: its \
                 tone curve is not used",
                reading.operation, reading.line_interval_mm
            ));
        }
        if let Some(job) = &subject.job {
            let layer = job.layers.iter().find(|layer| {
                layer.operation == operation
                    && layer.line_interval_mm == Some(pitch)
                    && layer.tone_curve.is_some()
            });
            if let Some(curve) = layer.and_then(|layer| layer.tone_curve.clone()) {
                return Ok(Some((curve, CurveFrom::Job)));
            }
        }
        if let Some(entry) = self.entry(subject, operation)? {
            match (&entry.tone_curve, entry.line_interval_mm) {
                (Some(curve), Some(interval)) if interval == pitch => {
                    return Ok(Some((curve.clone(), CurveFrom::Logbook)));
                }
                (Some(_), Some(interval)) => context.note(&format!(
                    "the logbook's tone curve for a {operation} was measured at {interval}, and \
                     the file is at {pitch}: it is not used"
                )),
                _ => {}
            }
        }
        Ok(None)
    }

    /// The material's two colours: as the reading's photo showed them, else
    /// as the logbook recorded them for `operation`, else typical ones.
    fn appearance(&self, subject: &Subject<'_>, operation: Operation) -> Result<Appearance> {
        if let Some(look) = self.reading.as_ref().and_then(|reading| reading.appearance) {
            return Ok(look);
        }
        if let Some(look) = self
            .entry(subject, operation)?
            .and_then(|entry| entry.appearance)
        {
            return Ok(look);
        }
        Ok(match &subject.material {
            Some(material) => Appearance::of(material),
            None => Appearance::of_burn_result(subject.burns),
        })
    }
}

/// Reads the logbook's entry for `key`, if the folder holds one.
fn read_entry(folder: &Path, key: &LogbookKey) -> Result<Option<LogbookEntry>> {
    let path = entry_path(folder, key);
    if !path.is_file() {
        return Ok(None);
    }
    read_entry_file(&path).map(Some)
}

/// Reads the logbook entry in the file at `path`, which must be named for
/// it.
fn read_entry_file(path: &Path) -> Result<LogbookEntry> {
    let entry: LogbookEntry = io::read_document(path)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    entry.check_file_name(&name).map_err(|error| match error {
        Error::Invalid { problems, .. } => Error::Invalid {
            what: format!("logbook entry in {}", path.display()),
            problems,
        },
        other => other,
    })?;
    Ok(entry)
}

fn entry_path(folder: &Path, key: &LogbookKey) -> PathBuf {
    folder.join(format!("{}.json", key.file_stem()))
}

// ---------------------------------------------------------------------------
// sim preview and sim compare.

/// What `sim preview` reports.
#[derive(Debug, Serialize)]
struct PreviewReport {
    wrote: Vec<Written>,
    /// The share of the surface shown that is marked.
    mean_mark: f64,
    /// Where the tone curve came from; absent where none was used.
    tone_curve: Option<CurveFrom>,
}

impl PreviewArgs {
    /// What part of a page of `size` the picture shows.
    fn view(&self, page: Size) -> Result<View> {
        match self.area {
            None => View::across(page, self.width),
            Some([x, y, width, height]) => {
                let bad = |message: &str| Error::invalid("arguments", "area", message);
                if !(width > 0.0 && height > 0.0) {
                    return Err(bad("the width and the height must be greater than zero"));
                }
                if self.width == 0 {
                    return Err(bad("the picture must be at least one pixel wide"));
                }
                let mm_per_px = width / f64::from(self.width);
                let rows = (height / mm_per_px).round().max(1.0);
                if rows > f64::from(u32::MAX) {
                    return Err(bad("the picture would be too large"));
                }
                View::new(
                    Point::new(x, y),
                    mm_per_px,
                    PixelSize::new(self.width, rows as u32),
                )
            }
        }
    }
}

fn preview(args: &PreviewArgs, context: &Context) -> Result<()> {
    io::keep_apart(&args.file, &args.output)?;
    let subject = args.material.subject(context)?;
    let known = args.known.load()?;
    let spot = Spot::of(subject.module)?;
    let file = io::read_export(&args.file)?;
    // The page of the file, and how near another page must be to be the
    // same: a raster's size is a whole number of lines.
    let (page, tolerance) = match &file {
        Export::Burn(raster) => (raster.physical_size(), raster.pitch.mm()),
        Export::Art(art) => (art.size_mm, 0.01),
    };
    let plan = match &args.rotary {
        Some(path) => {
            let setup: RotarySetup = io::read_document(path)?;
            let plan = setup.plan(&context.profile, subject.module.kind)?;
            check_page(plan.warp(), page, tolerance, path)?;
            Some(plan)
        }
        None => None,
    };
    let (mut picture, from, appearance) = match &file {
        Export::Burn(raster) => {
            let operation = raster.operation();
            let curve = known.tone_curve(&subject, operation, raster.pitch, context)?;
            let options = BurnOptions {
                spot,
                appearance: known.appearance(&subject, operation)?,
                tone: curve.as_ref().map(|(curve, _)| curve),
            };
            let picture = preview::render_burn(raster, &options, &args.view(page)?)?;
            let appearance = options.appearance;
            (picture, curve.map(|(_, from)| from), appearance)
        }
        Export::Art(art) => {
            let (picture, appearance) = preview_art(art, args, &subject, &known, spot, page)?;
            (picture, None, appearance)
        }
    };
    if let Some(plan) = &plan {
        picture = preview::on_object(&picture, plan.warp(), appearance)?;
    }
    let written = io::write_picture(&args.output, &picture.image.clone().into())?;
    let report = PreviewReport {
        wrote: vec![written],
        mean_mark: picture.mean_mark(),
        tone_curve: from,
    };
    if context.json {
        print_json(&report)
    } else {
        let mut text = format!("{}\n", report.wrote[0].line());
        let _ = write!(
            text,
            "{:.1}% of the surface shown is marked",
            report.mean_mark * 100.0
        );
        match from {
            Some(from) => {
                let _ = writeln!(text, ", held to the tone curve from {}", from.label());
            }
            None => text.push('\n'),
        }
        print_text(&text);
        Ok(())
    }
}

/// Refuses a rotary setup whose output is not the page of the file, within
/// `tolerance` millimetres each way.
fn check_page(warp: &dyn Warp, page: Size, tolerance: f64, setup: &Path) -> Result<()> {
    let output = warp.output_size();
    let differs = |a: f64, b: f64| (a - b).abs() > tolerance;
    if differs(output.width.get(), page.width.get())
        || differs(output.height.get(), page.height.get())
    {
        return Err(Error::invalid(
            "arguments",
            "rotary",
            format!(
                "{} makes a file of {output}, and the file is {page}: they are not for the same \
                 design",
                setup.display()
            ),
        ));
    }
    Ok(())
}

fn preview_art(
    art: &VectorArt,
    args: &PreviewArgs,
    subject: &Subject<'_>,
    known: &Known,
    spot: Spot,
    page: Size,
) -> Result<(Preview, Appearance)> {
    let fill_interval = match args.lines_per_cm {
        Some(lines) => LineInterval::offered(lines)?,
        None => {
            let from_job = subject.job.as_ref().and_then(|job| {
                job.layers
                    .iter()
                    .find(|layer| layer.operation == Operation::FillEngrave)
                    .and_then(|layer| layer.line_interval_mm)
            });
            match from_job {
                Some(interval) => interval,
                None => match known
                    .entry(subject, Operation::FillEngrave)?
                    .and_then(|entry| entry.line_interval_mm)
                {
                    Some(interval) => interval,
                    None => subject.module.spot_matched_interval()?,
                },
            }
        }
    };
    let names: Vec<&str> = art.layers.iter().map(|layer| layer.name.as_str()).collect();
    for (name, _) in &args.strengths {
        if !names.contains(&name.as_str()) {
            return Err(Error::invalid(
                "arguments",
                "strength",
                format!(
                    "the file has no layer {name:?}; its layers are: {}",
                    names.join(", ")
                ),
            ));
        }
    }
    let strengths: Vec<(&str, f64)> = args
        .strengths
        .iter()
        .map(|(name, strength)| (name.as_str(), *strength))
        .collect();
    let operation = if art
        .layers
        .iter()
        .any(|layer| layer.operation == Operation::FillEngrave)
    {
        Operation::FillEngrave
    } else {
        Operation::Score
    };
    let options = ArtOptions {
        spot,
        appearance: known.appearance(subject, operation)?,
        fill_interval,
        strengths: &strengths,
    };
    Ok((
        preview::render_art(art, &options, &args.view(page)?)?,
        options.appearance,
    ))
}

/// What `sim compare` reports.
#[derive(Debug, Serialize)]
struct CompareReport {
    wrote: Vec<Written>,
    /// The share of the surface each marks: first, then second.
    mean_marks: [f64; 2],
    /// How far apart the two are, pixel for pixel, from 0 to 1.
    mean_difference: f64,
    /// Where each one's tone curve came from.
    tone_curves: [Option<CurveFrom>; 2],
}

fn compare(args: &CompareArgs, context: &Context) -> Result<()> {
    io::keep_apart(&args.first, &args.output)?;
    io::keep_apart(&args.second, &args.output)?;
    let subject = args.material.subject(context)?;
    let known = args.known.load()?;
    let spot = Spot::of(subject.module)?;
    let first = io::read_burn(&args.first)?;
    let second = io::read_burn(&args.second)?;
    let curve =
        |raster: &BurnRaster| known.tone_curve(&subject, raster.operation(), raster.pitch, context);
    let (first_curve, second_curve) = (curve(&first)?, curve(&second)?);
    let first_options = BurnOptions {
        spot,
        appearance: known.appearance(&subject, first.operation())?,
        tone: first_curve.as_ref().map(|(curve, _)| curve),
    };
    let second_options = BurnOptions {
        spot,
        appearance: known.appearance(&subject, second.operation())?,
        tone: second_curve.as_ref().map(|(curve, _)| curve),
    };
    let comparison =
        preview::compare(&first, &first_options, &second, &second_options, args.width)?;
    // The gap is the bare material, so that it reads as space between two
    // pieces and not as a mark.
    let gap = known.appearance(&subject, first.operation())?.untouched;
    let gap_px = (args.width / 40).max(4);
    let image = preview::side_by_side(&comparison, gap_px, gap)?;
    let written = io::write_picture(&args.output, &image.into())?;
    let report = CompareReport {
        wrote: vec![written],
        mean_marks: comparison.mean_marks(),
        mean_difference: comparison.mean_difference(),
        tone_curves: [
            first_curve.map(|(_, from)| from),
            second_curve.map(|(_, from)| from),
        ],
    };
    if context.json {
        print_json(&report)
    } else {
        let [a, b] = report.mean_marks;
        print_text(&format!(
            "{}\nthe first marks {:.1}% of the surface and the second {:.1}%; they differ by \
             {:.1}% pixel for pixel\n",
            report.wrote[0].line(),
            a * 100.0,
            b * 100.0,
            report.mean_difference * 100.0
        ));
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// sim card.

/// One file of a card as reported.
#[derive(Debug, Serialize)]
struct SheetReport {
    file: String,
    /// How it is engraved in xTool Studio.
    how: String,
}

/// What `sim card` reports.
#[derive(Debug, Serialize)]
struct CardReport {
    title: String,
    wrote: Vec<Written>,
    sheets: Vec<SheetReport>,
    steps: Vec<String>,
}

/// Writes every file of `card` into `folder`, and `ticket` beside the
/// first, then reports them.
fn write_card(
    card: Card,
    folder: &Path,
    ticket: Option<&RampTicket>,
    context: &Context,
) -> Result<()> {
    let mut wrote = Vec::new();
    let mut sheets = Vec::new();
    for sheet in &card.sheets {
        let written = match &sheet.artwork {
            Artwork::Burn(raster) => {
                io::write_burn(&folder.join(format!("{}.png", sheet.name)), raster)?
            }
            Artwork::Art(art) => io::write_art(&folder.join(format!("{}.svg", sheet.name)), art)?,
        };
        sheets.push(SheetReport {
            file: written.path.clone(),
            how: sheet.how.clone(),
        });
        wrote.push(written);
    }
    if let (Some(ticket), Some(first)) = (ticket, card.sheets.first()) {
        wrote.push(io::write_document(
            &folder.join(format!("{}.json", first.name)),
            ticket,
        )?);
    }
    let report = CardReport {
        title: card.title,
        wrote,
        sheets,
        steps: card.steps,
    };
    if context.json {
        return print_json(&report);
    }
    let mut text = format!("{}\n", report.title);
    for written in &report.wrote {
        let _ = writeln!(text, "{}", written.line());
        if let Some(sheet) = report.sheets.iter().find(|s| s.file == written.path) {
            let _ = writeln!(text, "  engrave it: {}", sheet.how);
        }
    }
    text.push_str("then:\n");
    for (number, step) in report.steps.iter().enumerate() {
        let _ = writeln!(text, "  {}. {step}", number + 1);
    }
    print_text(&text);
    Ok(())
}

impl SpotArgs {
    fn module<'a>(
        &self,
        context: &'a Context,
        material: Option<&Material>,
    ) -> Result<&'a LaserModule> {
        module_for(context, self.module.as_deref(), None, material)
    }

    /// The interval given, or the one that matches the spot.
    fn interval(
        &self,
        lines: Option<u32>,
        context: &Context,
        material: Option<&Material>,
    ) -> Result<LineInterval> {
        match lines {
            Some(lines) => LineInterval::offered(lines),
            None => self.module(context, material)?.spot_matched_interval(),
        }
    }
}

fn card(action: &CardAction, context: &Context) -> Result<()> {
    match action {
        CardAction::Ramp(args) => {
            let spec = RampSpec {
                steps: args.steps,
                patch_mm: args.patch_mm,
                note: args.common.note.clone(),
                ..RampSpec::new(
                    if args.grayscale {
                        Operation::GrayscaleEngrave
                    } else {
                        Operation::DitherEngrave
                    },
                    args.spot.interval(args.lines_per_cm, context, None)?,
                )
            };
            let ramp = ramp_card::ramp(&spec)?;
            write_card(ramp.card, &args.common.output, Some(&ramp.ticket), context)
        }
        CardAction::Dither(args) => {
            let material = args.material.as_deref().map(builtin_material).transpose()?;
            let burns = match (&material, args.burns) {
                (Some(material), _) => material.burn_result,
                (None, Some(burns)) => burns,
                (None, None) => {
                    return Err(Error::invalid(
                        "arguments",
                        "material",
                        "say what the card is for, since a picture is inverted for a material \
                         that burns light: --material with a built-in material's id, or --burns \
                         light or --burns dark",
                    ));
                }
            };
            if let Some(material) = &material {
                warn_if_dangerous(material, context);
            }
            let interval = args
                .spot
                .interval(args.lines_per_cm, context, material.as_ref())?;
            let methods: &[Method] = if args.methods.is_empty() {
                &Method::ALL
            } else {
                &args.methods
            };
            let panels = dither_panels(methods, interval, args.panel_mm, burns)?;
            let card = dither_card::card(&panels, args.common.note.as_deref())?;
            write_card(card, &args.common.output, None, context)
        }
        CardAction::Intervals(args) => {
            let intervals = if args.lines_per_cm.is_empty() {
                let spot = args.spot.module(context, None)?.effective_spot();
                interval_card::around_the_spot(spot.height.get())?
            } else {
                args.lines_per_cm
                    .iter()
                    .map(|&lines| LineInterval::offered(lines))
                    .collect::<Result<_>>()?
            };
            let card = interval_card::intervals(&IntervalSpec {
                operation: if args.grayscale {
                    Operation::GrayscaleEngrave
                } else {
                    Operation::DitherEngrave
                },
                intervals,
                note: args.common.note.clone(),
            })?;
            write_card(card, &args.common.output, None, context)
        }
        CardAction::Legibility(args) => {
            let mut spec = LegibilitySpec::new(if args.score {
                Operation::Score
            } else {
                Operation::FillEngrave
            });
            if !args.text_mm.is_empty() {
                spec.text_heights_mm.clone_from(&args.text_mm);
            }
            if !args.widths_mm.is_empty() {
                spec.widths_mm.clone_from(&args.widths_mm);
            }
            spec.note.clone_from(&args.common.note);
            write_card(
                legibility_card::legibility(&spec)?,
                &args.common.output,
                None,
                context,
            )
        }
    }
}

/// The dither card's panels: its target picture through the photo
/// pipeline, once with each method, at `interval` and nothing resampled.
fn dither_panels(
    methods: &[Method],
    interval: LineInterval,
    panel_mm: Size,
    burns: BurnResult,
) -> Result<Vec<Panel>> {
    let picture = dither_card::target(interval, panel_mm)?;
    let source = Source::new(&picture);
    let target = Target {
        interval,
        operation: Operation::DitherEngrave,
        burn_result: burns,
        tone_curve: None,
    };
    let page = Identity::new(panel_mm);
    methods
        .iter()
        .map(|&method| {
            let mut settings = Settings::default();
            settings.dither.method = method;
            Ok(Panel {
                label: method.label().to_uppercase(),
                raster: ember_photo::process(&source, &settings, &page, &target)?,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// sim read.

/// What `sim read` reports.
#[derive(Debug, Serialize)]
struct ReadReport<'a> {
    wrote: Vec<Written>,
    /// Where the card was found in the photo, with `--find-card`.
    found: Option<FoundCard>,
    reading: &'a Reading,
    /// How much stronger than asked a half burn comes out.
    dot_gain: f64,
}

fn read(args: &ReadArgs, context: &Context) -> Result<()> {
    io::keep_apart(&args.ticket, &args.output)?;
    if let Some(photo) = &args.photo {
        io::keep_apart(photo, &args.output)?;
    }
    let ticket: RampTicket = io::read_document(&args.ticket)?;
    let mut found = None;
    let reading = match (&args.photo, args.first, args.last) {
        (Some(photo), _, _) => {
            let image = io::read_picture(photo, context)?;
            let corners = if args.find_card {
                let card = calibration::find_ramp(&image.picture, &ticket).ok_or_else(|| {
                    Error::invalid(
                        "photo",
                        "photo",
                        "the card cannot be found in it: all four corner squares must be in \
                         the photo and clear of glare. Give its corners with --corners",
                    )
                })?;
                if !card.measured {
                    context.note(
                        "the card's sides could not be measured along its corner squares; \
                         its corners are where the squares' middles put them",
                    );
                }
                found = Some(card);
                Some(card.corners.map(|corner| Point::new(corner.x, corner.y)))
            } else {
                args.corners
            };
            readback::read_ramp(&image.picture, &ticket, corners)?
        }
        (None, Some(first), Some(last)) => readback::read_taps(&ticket, first, last)?,
        _ => {
            return Err(Error::invalid(
                "arguments",
                "photo",
                "give a photo of the card, or the patches counted by eye with --first and --last",
            ));
        }
    };
    if reading.turned {
        context.note("the card is upside down in the photo; it was read the other way up");
    }
    for warning in &reading.warnings {
        context.note(warning);
    }
    let written = io::write_document(&args.output, &reading)?;
    let report = ReadReport {
        wrote: vec![written],
        found,
        reading: &reading,
        dot_gain: reading.dot_gain(),
    };
    if context.json {
        return print_json(&report);
    }
    let mut text = String::new();
    if let Some(found) = &report.found {
        let corners: Vec<String> = found
            .corners
            .iter()
            .map(|corner| format!("{:.1},{:.1}", corner.x, corner.y))
            .collect();
        let _ = writeln!(
            text,
            "the card was found in the photo at {}",
            corners.join(" ")
        );
    }
    let _ = writeln!(
        text,
        "the tone curve of a {} at {}:",
        reading.operation, reading.line_interval_mm
    );
    for &(burn, mark) in reading.tone_curve.points() {
        let _ = writeln!(
            text,
            "  asked {:>5.1}%  marks {:>5.1}%",
            burn * 100.0,
            mark * 100.0
        );
    }
    let _ = writeln!(
        text,
        "dot gain {:+.3}: a half burn marks {:.1}%",
        report.dot_gain,
        reading.tone_curve.response(0.5) * 100.0
    );
    let _ = writeln!(text, "{}", report.wrote[0].line());
    print_text(&text);
    Ok(())
}

// ---------------------------------------------------------------------------
// sim logbook.

impl EntryOf {
    /// The material and the laser module the entry is of.
    fn material_and_module(&self, context: &Context) -> Result<(Material, ModuleId)> {
        let job: Option<Job> = match &self.job {
            Some(path) => {
                let job: Job = io::read_document(path)?;
                job.validate(&context.profile)?;
                Some(job)
            }
            None => None,
        };
        let material = match (&job, &self.material) {
            (Some(job), _) => job.material.clone(),
            (None, Some(id)) => builtin_material(id)?,
            (None, None) => {
                return Err(Error::invalid(
                    "arguments",
                    "material",
                    "say which material: --material with a built-in material's id, or --job \
                     with a job document for any other",
                ));
            }
        };
        warn_if_dangerous(&material, context);
        let module = module_for(
            context,
            self.module.as_deref(),
            job.as_ref(),
            Some(&material),
        )?;
        Ok((material, module.id.clone()))
    }
}

fn record(args: &RecordArgs, context: &Context) -> Result<()> {
    let folder = &args.entry.logbook;
    let reading: Option<Reading> = args.reading.as_deref().map(io::read_document).transpose()?;
    let operation = match (args.entry.operation, &reading) {
        (Some(operation), _) => operation,
        (None, Some(reading)) => reading.operation,
        (None, None) => {
            return Err(Error::invalid(
                "arguments",
                "operation",
                "say what kind of burn the settings are for: --operation dither-engrave, \
                 grayscale-engrave, fill-engrave or score",
            ));
        }
    };
    if let Some(reading) = &reading
        && reading.operation != operation
    {
        return Err(Error::invalid(
            "arguments",
            "reading",
            format!(
                "the reading is of a {}, and the entry is for a {operation}",
                reading.operation
            ),
        ));
    }
    let (material, module) = args.entry.material_and_module(context)?;
    let given = args.lines_per_cm.map(LineInterval::offered).transpose()?;
    let line_interval = match (&reading, given) {
        (Some(reading), Some(given)) if reading.line_interval_mm != given => {
            return Err(Error::invalid(
                "arguments",
                "lines_per_cm",
                format!(
                    "the reading was burned at {}, and --lines-per-cm says {given}; a tone \
                     curve belongs to the interval it was measured at",
                    reading.line_interval_mm
                ),
            ));
        }
        (_, Some(given)) => Some(given),
        (Some(reading), None) if operation.needs_line_interval() => Some(reading.line_interval_mm),
        _ => None,
    };
    let key = LogbookKey {
        material: material.id.clone(),
        module: module.clone(),
        operation,
    };
    let stem = key.file_stem();
    let entry = LogbookEntry {
        material,
        module,
        operation,
        power_percent: args.power,
        speed_mm_per_s: args.speed,
        passes: args.passes,
        line_interval_mm: line_interval,
        tone_curve: reading.as_ref().map(|reading| reading.tone_curve.clone()),
        appearance: reading.as_ref().and_then(|reading| reading.appearance),
        notes: args.notes.trim().to_owned(),
        photo: args.photo.as_ref().map(|_| format!("{stem}.png")),
        recorded_on: args.date.as_ref().map(|day| day.trim().to_owned()),
    };
    entry.validate()?;
    let path = entry_path(folder, &key);
    let photo_path = folder.join(format!("{stem}.png"));
    if let Some(reading) = &args.reading {
        io::keep_apart(reading, &path)?;
    }
    if let Some(photo) = &args.photo {
        io::keep_apart(photo, &photo_path)?;
        io::keep_apart(photo, &path)?;
    }
    let replacing = path.is_file();
    let old_photo = args.photo.is_none() && photo_path.is_file();
    let mut wrote = Vec::new();
    if let Some(photo) = &args.photo {
        let image = io::read_picture(photo, context)?;
        wrote.push(io::write_picture(&photo_path, &image.picture)?);
    }
    wrote.push(io::write_document(&path, &entry)?);
    if replacing {
        context.note(&format!(
            "the logbook already had an entry for {stem}; it is replaced"
        ));
    }
    if old_photo {
        context.note(&format!(
            "{stem}.png, the photo of an earlier burn, is still in the folder but is not part of \
             the new entry; give --photo to replace it"
        ));
    }
    io::report(&wrote, context)
}

/// An entry as a person reads it.
fn entry_text(entry: &LogbookEntry) -> String {
    let mut text = format!(
        "{}: {}, {}, {}\n",
        entry.key().file_stem(),
        entry.material.name,
        entry.module,
        entry.operation
    );
    let passes = if entry.passes == 1 { "pass" } else { "passes" };
    let _ = write!(
        text,
        "  power {}%, speed {} mm/s, {} {passes}",
        entry.power_percent, entry.speed_mm_per_s, entry.passes
    );
    match entry.line_interval_mm {
        Some(interval) => {
            let _ = writeln!(text, ", {interval}");
        }
        None => text.push('\n'),
    }
    if let Some(curve) = &entry.tone_curve {
        let _ = writeln!(
            text,
            "  tone curve: a half burn marks {:.1}% (dot gain {:+.3})",
            curve.response(0.5) * 100.0,
            curve.dot_gain()
        );
    }
    if let Some(photo) = &entry.photo {
        let _ = writeln!(text, "  photo: {photo}");
    }
    if let Some(day) = &entry.recorded_on {
        let _ = writeln!(text, "  recorded on {day}");
    }
    if !entry.notes.is_empty() {
        let _ = writeln!(text, "  notes: {}", entry.notes);
    }
    text
}

fn show(args: &ShowArgs, context: &Context) -> Result<()> {
    let operation = args.entry.operation.ok_or_else(|| {
        Error::invalid(
            "arguments",
            "operation",
            "say which kind of burn: --operation dither-engrave, grayscale-engrave, \
             fill-engrave or score",
        )
    })?;
    let (material, module) = args.entry.material_and_module(context)?;
    let key = LogbookKey {
        material: material.id,
        module,
        operation,
    };
    let entry = read_entry(&args.entry.logbook, &key)?.ok_or_else(|| {
        Error::invalid(
            "logbook",
            "entry",
            format!(
                "{} has no entry for {}",
                args.entry.logbook.display(),
                key.file_stem()
            ),
        )
    })?;
    if context.json {
        print_json(&entry)
    } else {
        print_text(&entry_text(&entry));
        Ok(())
    }
}

/// What `sim logbook list` reports.
#[derive(Debug, Serialize)]
struct Listing {
    /// The folder listed.
    folder: String,
    /// Every entry that could be read, in the order of their files' names.
    entries: Vec<LogbookEntry>,
    /// The entries' files that could not be read, each with why.
    unread: Vec<Unread>,
}

/// A file of the logbook that could not be read.
#[derive(Debug, Serialize)]
pub(crate) struct Unread {
    file: String,
    problem: String,
}

/// Every entry in a logbook's folder that can be read, in the order of
/// their files' names, and the files named as entries that cannot, each
/// with why; each of those is noted as left out.
pub(crate) fn read_logbook(
    folder: &Path,
    context: &Context,
) -> Result<(Vec<LogbookEntry>, Vec<Unread>)> {
    let mut entries = Vec::new();
    let mut unread = Vec::new();
    for path in io::list_folder(folder, "json")? {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Only the files named as entries are entries; anything else the
        // owner keeps in the folder is theirs.
        if LogbookKey::from_file_name(&name).is_none() {
            continue;
        }
        match read_entry_file(&path) {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                context.note(&format!("{name} is left out: {error}"));
                unread.push(Unread {
                    file: name,
                    problem: error.to_string(),
                });
            }
        }
    }
    Ok((entries, unread))
}

fn list(args: &ListArgs, context: &Context) -> Result<()> {
    let (entries, unread) = read_logbook(&args.logbook, context)?;
    let listing = Listing {
        folder: args.logbook.display().to_string(),
        entries,
        unread,
    };
    if context.json {
        return print_json(&listing);
    }
    if listing.entries.is_empty() {
        print_text(&format!(
            "{} has no entries
",
            listing.folder
        ));
    }
    for entry in &listing.entries {
        print_text(&entry_text(entry));
    }
    Ok(())
}

/// What `sim logbook apply` did to one layer.
#[derive(Debug, Serialize)]
struct LayerReport {
    layer: String,
    /// The entry it started from; absent where the logbook has none.
    entry: Option<String>,
}

/// What `sim logbook apply` reports.
#[derive(Debug, Serialize)]
struct ApplyReport {
    wrote: Vec<Written>,
    layers: Vec<LayerReport>,
}

fn apply(args: &ApplyArgs, context: &Context) -> Result<()> {
    io::keep_apart(&args.job, &args.output)?;
    let mut job: Job = io::read_document(&args.job)?;
    job.validate(&context.profile)?;
    warn_if_dangerous(&job.material, context);
    let mut layers = Vec::new();
    for layer in &mut job.layers {
        let key = LogbookKey {
            material: job.material.id.clone(),
            module: job.module.clone(),
            operation: layer.operation,
        };
        let entry = read_entry(&args.logbook, &key)?;
        if let Some(entry) = &entry {
            if entry.material.burn_result != job.material.burn_result {
                context.note(&format!(
                    "the logbook has {} burning {}, and the job has it burning {}",
                    entry.material.id, entry.material.burn_result, job.material.burn_result
                ));
            }
            entry.apply_to(layer)?;
        }
        layers.push(LayerReport {
            layer: layer.name.clone(),
            entry: entry.map(|_| format!("{}.json", key.file_stem())),
        });
    }
    // The entries may have changed line intervals; the job must still hold.
    job.validate(&context.profile)?;
    let written = io::write_document(&args.output, &job)?;
    let report = ApplyReport {
        wrote: vec![written],
        layers,
    };
    if context.json {
        return print_json(&report);
    }
    let mut text = String::new();
    for layer in &report.layers {
        let _ = match &layer.entry {
            Some(entry) => writeln!(
                text,
                "layer {:?}: from {entry}, its settings proven",
                layer.layer
            ),
            None => writeln!(
                text,
                "layer {:?}: no entry in the logbook; left as it was",
                layer.layer
            ),
        };
    }
    let _ = writeln!(text, "{}", report.wrote[0].line());
    print_text(&text);
    Ok(())
}

// ---------------------------------------------------------------------------

/// Runs `sim`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Preview(args) => preview(args, context),
        Action::Compare(args) => compare(args, context),
        Action::Card(action) => card(action, context),
        Action::Read(args) => read(args, context),
        Action::Logbook(LogbookAction::Record(args)) => record(args, context),
        Action::Logbook(LogbookAction::Show(args)) => show(args, context),
        Action::Logbook(LogbookAction::List(args)) => list(args, context),
        Action::Logbook(LogbookAction::Apply(args)) => apply(args, context),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_read() {
        assert_eq!(parse_area("1, 2,3,4.5"), Ok([1.0, 2.0, 3.0, 4.5]));
        assert!(parse_area("1,2,3").unwrap_err().contains("3 numbers; 4"));
        assert!(parse_area("1,2,3,inf").is_err());
        assert_eq!(parse_size("20,16"), Ok(Size::new(20.0, 16.0)));
        assert_eq!(
            parse_corners("0,0,10,0,10,5,0,5").unwrap()[2],
            Point::new(10.0, 5.0)
        );
        assert_eq!(
            parse_strength("Layer 1=0.5"),
            Ok(("Layer 1".to_owned(), 0.5))
        );
        assert!(parse_strength("Layer").is_err());
        for operation in Operation::ALL {
            assert_eq!(parse_operation(operation_id(operation)), Ok(operation));
        }
        assert_eq!(
            parse_operation("Dither_Engrave"),
            Ok(Operation::DitherEngrave)
        );
        assert!(parse_operation("engrave").unwrap_err().contains("score"));
        assert_eq!(parse_method("blue-noise"), Ok(Method::BlueNoise));
        assert_eq!(parse_burns("Light"), Ok(BurnResult::Light));
    }
}
