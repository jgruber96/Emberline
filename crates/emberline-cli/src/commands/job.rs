//! `emberline-cli job`: a whole job, from the draft the app keeps to the
//! files for xTool Studio and the job sheet; and the job document itself,
//! written as an example or checked against the machine profile.
//!
//! A draft (`emberline.draft`) is every choice the owner has made, as the
//! app keeps it. `job new` starts one; `job report` says everything that
//! follows from it; `job preview` draws any stage of it; `job export`
//! writes its files. `job subject` finds the subject of a photo draft and
//! writes the draft with it, as the app's "Find the subject" does. The draft names its picture by a path, which a
//! relative one is taken from the draft's own folder, or `--picture` gives
//! another. A draft set in a font installed on the computer names it by
//! family and style; the fonts installed here are searched for it
//! (`emberline-fonts`), and if it is not one of them the report says so.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;

use ember_core::error::Result;
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Job, JobLayer, Operation};
use ember_core::machine::MachineProfile;
use ember_core::settings::LaserSettings;

use ember_core::error::Error;
use ember_core::job::SourceKind;
use ember_job::art::Opened;
use ember_job::check::{Inputs, Limits};
use ember_job::draft::{Draft, Rect};
use ember_job::export::Content;
use ember_job::render::{Stage, View};
use ember_job::report::{GeometryReport, JobReport, SettingsState as DraftSettings};

use crate::context::{Context, print_json, print_text};
use crate::io;

/// The arguments of `job`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Print an example job document, as a starting point for writing one
    Example {
        /// Write the document to this file instead of printing it
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
    /// Check a job file against the machine profile
    ///
    /// Reports every problem found. For a valid job, shows what it describes
    /// and, for each raster layer, the exact pixel grid it will be made on.
    /// Warns if the material's name is on the do-not-laser list.
    Check {
        /// The job file to check
        file: PathBuf,
    },
    /// Start a draft: the owner's choices for one job, as the app keeps them
    ///
    /// Writes a draft with the engine's starting values for the kind of
    /// source. For a drawing, the page's corners are found in the picture,
    /// so that a photographed page comes out straightened.
    New {
        /// What the artwork starts as: photo, clip_art, drawing or text
        #[arg(long, value_name = "KIND")]
        source: String,

        /// The job's name, which its files are named for
        #[arg(long, value_name = "NAME")]
        name: String,

        /// The picture (PNG, JPEG or HEIC); not for text
        #[arg(long, value_name = "FILE")]
        picture: Option<PathBuf>,

        /// The material, by the id of a built-in one
        #[arg(long, value_name = "ID")]
        material: Option<String>,

        /// Where to write the draft
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Say everything that follows from a draft
    ///
    /// What stands in the way of an export, by field; what to know; each
    /// layer with its interval, grid and settings and where they came from;
    /// and the geometry on the bed or the rotary. Exits 0 whether or not
    /// the draft is ready: checking is not failing.
    Report(DraftArgs),
    /// Draw one stage of a draft as a PNG
    Preview {
        #[command(flatten)]
        draft: DraftArgs,

        /// source, subject (a photo with what is left out of the engraving
        /// made clear), prepared, output or burn
        #[arg(long, value_name = "STAGE", default_value = "burn")]
        stage: String,

        /// The picture's width in pixels; the whole page is drawn
        #[arg(long, value_name = "PX", default_value_t = 800)]
        width: u32,

        /// For a batch of names, which name, counted from 0
        #[arg(long, value_name = "N")]
        item: Option<usize>,

        /// Where to write the picture
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Find the subject of a photo draft, and write the draft with it
    ///
    /// The subject, a person, a pet or an object, is told from what is
    /// behind it, and from then on only the subject is engraved. It is kept
    /// in the draft, mask and all. Strokes of the brush already in the
    /// draft count as what is known to be subject and what is known not to
    /// be. Without --box the subject is looked for wherever it stands out.
    Subject {
        #[command(flatten)]
        draft: DraftArgs,

        /// A box round the subject: left, top, width and height, in the
        /// photo's own pixels
        #[arg(long = "box", value_name = "X,Y,W,H", allow_hyphen_values = true)]
        region: Option<String>,

        /// Forget the subject instead: the whole photo is engraved again
        #[arg(long, conflicts_with = "region")]
        clear: bool,

        /// Where to write the draft
        #[arg(short, long, value_name = "FILE")]
        output: PathBuf,
    },
    /// Write a draft's files: the artwork for xTool Studio, and the job sheet
    ///
    /// The artwork is made at full size, redrawn for the object's shape on
    /// the rotary. Fails, writing nothing, if the draft is not ready.
    Export {
        #[command(flatten)]
        draft: DraftArgs,

        /// The folder to write the files into
        #[arg(short, long, value_name = "FOLDER")]
        output: PathBuf,
    },
}

/// What every action on a draft takes.
#[derive(Debug, clap::Args)]
struct DraftArgs {
    /// The draft
    draft: PathBuf,

    /// The picture, instead of the one the draft names
    #[arg(long, value_name = "FILE")]
    picture: Option<PathBuf>,

    /// The logbook's folder, whose entries settings start from
    #[arg(long, value_name = "FOLDER")]
    logbook: Option<PathBuf>,

    /// Warn when the design goes further round an object than this, in
    /// percent
    #[arg(long, value_name = "PERCENT")]
    max_wrap_percent: Option<f64>,

    /// Warn when focus drifts more than this across a design
    #[arg(long, value_name = "MM")]
    max_focus_error_mm: Option<f64>,
}

/// Runs `job`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Example { output: None } => {
            // A document, whether or not --json was given: it is meant to be
            // saved to a file.
            print!("{}", Job::example().to_json()?);
            Ok(())
        }
        Action::Example {
            output: Some(output),
        } => {
            let written = io::write_document(output, &Job::example())?;
            io::report(&[written], context)
        }
        Action::New {
            source,
            name,
            picture,
            material,
            output,
        } => new_draft(
            source,
            name,
            picture.as_deref(),
            material.as_deref(),
            output,
            context,
        ),
        Action::Report(args) => {
            let loaded = Loaded::read(args, context)?;
            let report = ember_job::check::check(&loaded.draft, &loaded.inputs());
            if context.json {
                print_json(&report)
            } else {
                print_text(&report_text(&loaded.draft, &report));
                Ok(())
            }
        }
        Action::Preview {
            draft,
            stage,
            width,
            item,
            output,
        } => {
            let loaded = Loaded::read(draft, context)?;
            if let Some(picture) = &loaded.picture_path {
                io::keep_apart(picture, output)?;
            }
            io::keep_apart(&draft.draft, output)?;
            let stage: Stage = parse_choice("stage", stage)?;
            let inputs = loaded.inputs();
            let page = match stage {
                Stage::Source | Stage::Subject => {
                    let opened = loaded.picture.as_ref().ok_or_else(|| {
                        Error::invalid("preview", "stage", "a text job has no picture")
                    })?;
                    let size = opened.picture.size();
                    (f64::from(size.width), f64::from(size.height))
                }
                _ => {
                    let report = ember_job::check::check(&loaded.draft, &inputs);
                    let design = report.design_size_mm.ok_or_else(|| Error::Invalid {
                        what: "draft".to_owned(),
                        problems: report.problems.clone(),
                    })?;
                    (design.width.get(), design.height.get())
                }
            };
            if !(1..=8000).contains(width) {
                return Err(Error::invalid(
                    "preview",
                    "width",
                    "must be 1 to 8000 pixels",
                ));
            }
            let height = ((f64::from(*width) * page.1 / page.0).round() as u32).max(1);
            let view = View {
                area: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: page.0,
                    height: page.1,
                },
                size_px: PixelSize::new(*width, height),
            };
            let drawn =
                ember_job::render::preview(&loaded.draft, &inputs, stage, &view, *item, &|| false)?;
            for note in &drawn.notes {
                context.note(note);
            }
            let written = io::write_picture(output, &drawn.picture)?;
            io::report(&[written], context)
        }
        Action::Subject {
            draft,
            region,
            clear,
            output,
        } => find_subject(draft, region.as_deref(), *clear, output, context),
        Action::Export { draft, output } => {
            let loaded = Loaded::read(draft, context)?;
            let inputs = loaded.inputs();
            let made = ember_job::export::make(
                &loaded.draft,
                &inputs,
                &context.profile.control_software,
                &|| false,
            )?;
            let paths: Vec<PathBuf> = made
                .files
                .iter()
                .map(|(name, _)| output.join(name))
                .collect();
            for path in &paths {
                if let Some(picture) = &loaded.picture_path {
                    io::keep_apart(picture, path)?;
                }
                io::keep_apart(&draft.draft, path)?;
            }
            let mut written = Vec::new();
            for (path, (_, content)) in paths.iter().zip(&made.files) {
                written.push(match content {
                    Content::Art(art) => io::write_art(path, art)?,
                    Content::Burn(raster) => io::write_burn(path, raster)?,
                    Content::Sheet(sheet) => io::write_sheet(path, sheet)?,
                });
            }
            if context.json {
                print_json(&Exported {
                    wrote: written,
                    next: made.next,
                })
            } else {
                io::report(&written, context)?;
                let mut text = format!("Next, in {}:\n", context.profile.control_software);
                for (number, step) in made.next.iter().enumerate() {
                    let _ = writeln!(text, "  {}. {step}", number + 1);
                }
                print_text(&text);
                Ok(())
            }
        }
        Action::Check { file } => {
            let job: Job = io::read_document(file)?;
            job.validate(&context.profile)?;
            let report = Report::new(&job, &context.profile)?;
            // Said on standard error as well, so that it is seen whichever
            // way the result is read.
            for entry in job.material.do_not_laser() {
                context.note(&format!(
                    "{} is on the do-not-laser list ({}): {}",
                    job.material.name, entry.name, entry.danger
                ));
            }
            if context.json {
                print_json(&report)
            } else {
                crate::context::print_text(&report.text(&job));
                Ok(())
            }
        }
    }
}

/// What `job export` reports under `--json`.
#[derive(Debug, Serialize)]
struct Exported {
    wrote: Vec<io::Written>,
    next: Vec<String>,
}

/// A choice given on the command line, read as its JSON name.
/// What `job subject` reports.
#[derive(Debug, Serialize)]
struct SubjectReport {
    /// The box the subject was looked for in: left, top, width and height,
    /// in the photo's pixels. `None` where the subject was forgotten.
    box_px: Option<[f64; 4]>,
    /// Whether the box was guessed, rather than given.
    guessed: bool,
    /// How much of the photo is subject, from 0 to 1.
    share: f64,
    wrote: Vec<io::Written>,
}

fn find_subject(
    args: &DraftArgs,
    region: Option<&str>,
    clear: bool,
    output: &Path,
    context: &Context,
) -> Result<()> {
    io::keep_apart(&args.draft, output)?;
    let mut loaded = Loaded::read(args, context)?;
    let not_a_photo = || Error::invalid("draft", "source", "only a photo has a subject to find");
    if loaded.draft.source != SourceKind::Photo {
        return Err(not_a_photo());
    }
    let opened = loaded.picture.as_ref().ok_or_else(not_a_photo)?;
    let photo = loaded.draft.photo.as_mut().ok_or_else(not_a_photo)?;
    let size = opened.picture.size();
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    if clear {
        photo.subject = None;
    } else {
        let region = match region {
            None => None,
            Some(text) => {
                let numbers: Vec<f64> = text
                    .split(',')
                    .map(|part| part.trim().parse::<f64>())
                    .collect::<std::result::Result<_, _>>()
                    .unwrap_or_default();
                let [x, y, w, h] = numbers[..] else {
                    return Err(Error::invalid(
                        "arguments",
                        "box",
                        format!("{text:?} is not four numbers: left,top,width,height"),
                    ));
                };
                Some(Rect {
                    x: x / width,
                    y: y / height,
                    width: w / width,
                    height: h / height,
                })
            }
        };
        let subject =
            ember_job::subject::find(&opened.picture, region, &photo.mask).map_err(|error| {
                match error {
                    Error::Invalid { .. } => Error::invalid(
                        "arguments",
                        "box",
                        format!("it is not a box on the photo, which is {size}"),
                    ),
                    other => other,
                }
            })?;
        photo.subject = Some(subject);
    }
    let subject = photo.subject.clone();
    if subject.as_ref().is_some_and(|subject| subject.share == 0.0) {
        context.note(
            "no subject was found, and the draft says so: it is not ready to export until a              box is given with --box, or something is brushed in",
        );
    }
    let written = io::write_document(output, &loaded.draft)?;
    let report = SubjectReport {
        box_px: subject.as_ref().map(|subject| {
            [
                subject.region.x * width,
                subject.region.y * height,
                subject.region.width * width,
                subject.region.height * height,
            ]
            .map(f64::round)
        }),
        guessed: subject.as_ref().is_some_and(|subject| subject.guessed),
        share: subject.as_ref().map_or(0.0, |subject| subject.share),
        wrote: vec![written],
    };
    if context.json {
        return print_json(&report);
    }
    let mut text = match (&subject, report.box_px) {
        (Some(subject), Some([x, y, w, h])) => format!(
            "{}: the subject is {:.0}% of the photo, found in the box {x},{y},{w},{h}{}
",
            loaded.draft.name,
            subject.share * 100.0,
            if subject.guessed {
                ", which was guessed"
            } else {
                ""
            }
        ),
        _ => format!(
            "{}: no subject is kept; the whole photo is engraved
",
            loaded.draft.name
        ),
    };
    for file in &report.wrote {
        let _ = writeln!(text, "{}", file.line());
    }
    print_text(&text);
    Ok(())
}

fn parse_choice<T: serde::de::DeserializeOwned>(what: &str, value: &str) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned())).map_err(|_| {
        Error::invalid(
            "arguments",
            what,
            format!("{value:?} is not one of the choices"),
        )
    })
}

/// A draft, read with what it is checked against.
struct Loaded {
    draft: Draft,
    picture: Option<Opened>,
    picture_path: Option<PathBuf>,
    logbook: Vec<ember_sim::logbook::LogbookEntry>,
    profile: MachineProfile,
    limits: Limits,
    /// The fonts installed on this computer, searched only if the draft is
    /// set in one.
    fonts: emberline_fonts::ThisComputer,
}

impl Loaded {
    fn read(args: &DraftArgs, context: &Context) -> Result<Self> {
        let draft: Draft = io::read_document(&args.draft)?;
        let named = draft.picture.as_ref().map(|name| {
            let path = PathBuf::from(name);
            if path.is_absolute() {
                path
            } else {
                args.draft.parent().unwrap_or(Path::new("")).join(path)
            }
        });
        let picture_path = match draft.source {
            SourceKind::Text => None,
            _ => args.picture.clone().or(named),
        };
        let picture = match &picture_path {
            Some(path) => {
                let image = io::read_picture(path, context)?;
                Some(Opened {
                    notes: image
                        .info
                        .color_profile
                        .warning()
                        .map(|w| w.to_string())
                        .into_iter()
                        .collect(),
                    picture: image.picture,
                })
            }
            None => None,
        };
        let logbook = match &args.logbook {
            Some(folder) => crate::commands::sim::read_logbook(folder, context)?.0,
            None => Vec::new(),
        };
        let mut limits = Limits::default();
        if let Some(percent) = args.max_wrap_percent {
            if !(percent > 0.0 && percent <= 100.0) {
                return Err(Error::invalid(
                    "arguments",
                    "max_wrap_percent",
                    "must be greater than 0 and at most 100",
                ));
            }
            limits.max_wrap_percent = percent;
        }
        if let Some(mm) = args.max_focus_error_mm {
            if !(mm > 0.0 && mm.is_finite()) {
                return Err(Error::invalid(
                    "arguments",
                    "max_focus_error_mm",
                    "must be greater than 0",
                ));
            }
            limits.max_focus_error_mm = Some(mm);
        }
        Ok(Self {
            draft,
            picture,
            picture_path,
            logbook,
            profile: context.profile.clone(),
            limits,
            fonts: emberline_fonts::ThisComputer::new(),
        })
    }

    fn inputs(&self) -> Inputs<'_> {
        Inputs {
            profile: &self.profile,
            picture: self.picture.as_ref(),
            logbook: &self.logbook,
            limits: &self.limits,
            fonts: &self.fonts,
        }
    }
}

fn new_draft(
    source: &str,
    name: &str,
    picture: Option<&Path>,
    material: Option<&str>,
    output: &Path,
    context: &Context,
) -> Result<()> {
    let source: SourceKind = parse_choice("source", source)?;
    if let Some(picture) = picture {
        io::keep_apart(picture, output)?;
    }
    let opened = match (source, picture) {
        (SourceKind::Text, Some(_)) => {
            return Err(Error::invalid(
                "arguments",
                "picture",
                "a text job has no picture",
            ));
        }
        (SourceKind::Text, None) => None,
        (_, None) => {
            return Err(Error::invalid(
                "arguments",
                "picture",
                "a picture is needed for this kind of source",
            ));
        }
        (_, Some(path)) => Some(io::read_picture(path, context)?.picture),
    };
    let mut draft = Draft::for_picture(
        source,
        name,
        picture.map(|path| relative_to(output, path)),
        opened.as_ref(),
    );
    if let Some(id) = material {
        let found = ember_core::material::Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == id)
            .ok_or_else(|| {
                Error::invalid(
                    "arguments",
                    "material",
                    format!("{id:?} is not a built-in material"),
                )
            })?;
        draft.material = Some(found);
    }
    let written = io::write_document(output, &draft)?;
    io::report(&[written], context)
}

/// How a draft written at `draft` names `picture`: from the draft's own
/// folder where the two share a root, with forward slashes, so that a draft
/// and its picture can be moved together; otherwise in full.
fn relative_to(draft: &Path, picture: &Path) -> String {
    use std::path::Component;
    let full = |path: &Path| std::path::absolute(path).ok();
    let (Some(folder), Some(target)) = (
        full(draft).and_then(|d| d.parent().map(Path::to_path_buf)),
        full(picture),
    ) else {
        return picture.display().to_string();
    };
    let from: Vec<Component<'_>> = folder.components().collect();
    let to: Vec<Component<'_>> = target.components().collect();
    if from.first() != to.first() {
        return target.display().to_string();
    }
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_owned(); from.len() - shared];
    parts.extend(
        to[shared..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// A draft's report as text for a person to read.
fn report_text(draft: &Draft, report: &JobReport) -> String {
    let mut text = format!(
        "{}: {}\n",
        if draft.name.trim().is_empty() {
            "(no name)"
        } else {
            draft.name.trim()
        },
        if report.ready {
            "ready to export"
        } else {
            "not ready"
        }
    );
    for problem in &report.problems {
        let _ = writeln!(
            text,
            "  problem  {}: {}",
            if problem.field.is_empty() {
                "job"
            } else {
                &problem.field
            },
            problem.message
        );
    }
    for warning in &report.warnings {
        let _ = writeln!(text, "  warning  {}", warning.text);
    }
    if let Some(module) = &report.module {
        let _ = writeln!(
            text,
            "  Module   {}{}",
            module.name,
            if module.automatic {
                " (chosen for you)"
            } else {
                ""
            }
        );
    }
    if let Some(size) = report.design_size_mm {
        let _ = writeln!(text, "  Design   {size:.2}");
    }
    match &report.geometry {
        Some(GeometryReport::Flat(flat)) => {
            let _ = writeln!(
                text,
                "  Bed      top-left at {:.1}, {:.1} mm; {}",
                flat.position_mm.x,
                flat.position_mm.y,
                if flat.inside {
                    "inside the working area"
                } else {
                    "outside the working area"
                }
            );
        }
        Some(GeometryReport::Round(round)) => {
            let _ = writeln!(
                text,
                "  Rotary   {}; goes {:.1}% of the way round",
                round
                    .mode
                    .map_or_else(|| "no mode".to_owned(), |m| format!("{m} mode")),
                round.wrap.percent
            );
            let _ = writeln!(text, "  Fit      {}", round.fit.text);
        }
        None => {}
    }
    let _ = writeln!(text, "  Layers");
    for layer in &report.layers {
        let mut detail = layer.operation.label().to_owned();
        if let Some(interval) = layer.line_interval {
            let _ = write!(
                detail,
                ", {} lines/cm{}",
                interval.lines_per_cm,
                if interval.automatic {
                    " (chosen for you)"
                } else {
                    ""
                }
            );
        }
        if let (Some(grid), Some(size)) = (layer.grid_px, layer.engraved_size_mm) {
            let _ = write!(detail, ", {grid}, engraves at {size:.2}");
        }
        let state = match layer.settings_state {
            DraftSettings::Empty => "no settings yet",
            DraftSettings::Incomplete => "settings incomplete",
            DraftSettings::Untested => "settings complete but untested",
            DraftSettings::Proven => "settings proven in the logbook",
        };
        let _ = writeln!(text, "    {}: {detail}; {state}", layer.name);
    }
    text
}

/// How far a layer's settings have got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum SettingsState {
    /// No power, speed or passes yet.
    Empty,
    /// Some but not all of them.
    Incomplete,
    /// All present, at least one not proven in the logbook.
    Untested,
    /// All present and proven in the logbook.
    Proven,
}

impl SettingsState {
    fn of(settings: &LaserSettings) -> Self {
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

    fn label(self) -> &'static str {
        match self {
            SettingsState::Empty => "no settings yet",
            SettingsState::Incomplete => "settings incomplete",
            SettingsState::Untested => "settings complete but untested",
            SettingsState::Proven => "settings proven in the logbook",
        }
    }
}

/// What `job check` reports about one layer.
#[derive(Debug, Serialize)]
struct LayerReport {
    name: String,
    operation: Operation,
    /// The pixel grid of a raster layer.
    grid_px: Option<PixelSize>,
    /// The size a raster layer engraves at, once snapped to that grid.
    engraved_size_mm: Option<Size>,
    settings: SettingsState,
}

impl LayerReport {
    fn new(layer: &JobLayer, design_size: Size) -> Result<Self> {
        let grid = match layer.line_interval_mm {
            Some(interval) if layer.operation.is_raster() => {
                let grid = interval.grid_size(design_size)?;
                Some((grid, interval.physical_size(grid)))
            }
            _ => None,
        };
        Ok(Self {
            name: layer.name.clone(),
            operation: layer.operation,
            grid_px: grid.map(|(pixels, _)| pixels),
            engraved_size_mm: grid.map(|(_, size)| size),
            settings: SettingsState::of(&layer.settings),
        })
    }
}

/// What `job check` reports about a valid job.
#[derive(Debug, Serialize)]
struct Report {
    valid: bool,
    name: String,
    module: String,
    /// Whether a photo is inverted for this material before it is burned.
    inverts_photo: bool,
    /// The keys of the entries of the do-not-laser list that the material's
    /// name matches. A job with any is one not to run.
    do_not_laser: Vec<&'static str>,
    layers: Vec<LayerReport>,
}

impl Report {
    fn new(job: &Job, profile: &MachineProfile) -> Result<Self> {
        let module = job.module_in(profile)?;
        let layers = job
            .layers
            .iter()
            .map(|layer| LayerReport::new(layer, job.design_size_mm))
            .collect::<Result<_>>()?;
        Ok(Self {
            valid: true,
            name: job.name.clone(),
            module: module.name.clone(),
            inverts_photo: job.material.burn_result.inverts_photo(),
            do_not_laser: job
                .material
                .do_not_laser()
                .iter()
                .map(|entry| entry.id)
                .collect(),
            layers,
        })
    }

    /// The report as text for a person to read.
    fn text(&self, job: &Job) -> String {
        const LABEL: usize = 10;
        let mut text = format!("{}: valid\n", self.name);
        let mut line = |label: &str, value: String| {
            let _ = writeln!(text, "  {label:<LABEL$}{value}");
        };
        line("Source", job.source.label().to_owned());
        line(
            "Material",
            format!(
                "{} ({}), burns {}; a photo is {}",
                job.material.name,
                job.material.id,
                job.material.burn_result,
                if self.inverts_photo {
                    "inverted"
                } else {
                    "not inverted"
                }
            ),
        );
        for entry in job.material.do_not_laser() {
            line(
                "DO NOT",
                format!(
                    "laser this: its name is on the do-not-laser list ({})",
                    entry.name
                ),
            );
        }
        line("Module", format!("{} ({})", self.module, job.module));
        let object = match job.rotary_mode {
            Some(mode) => format!("{}, on the rotary in {mode} mode", job.object.label()),
            None => job.object.label().to_owned(),
        };
        line("Object", object);
        line("Design", job.design_size_mm.to_string());

        let _ = writeln!(text, "  Layers");
        for (layer, report) in job.layers.iter().zip(&self.layers) {
            let mut detail = report.operation.label().to_owned();
            if let Some(interval) = layer.line_interval_mm {
                let _ = write!(detail, ", {interval}");
            }
            if let (Some(grid), Some(size)) = (report.grid_px, report.engraved_size_mm) {
                let _ = write!(detail, ", {grid}, engraves at {size:.2}");
            }
            let _ = writeln!(
                text,
                "    {}: {detail}; {}",
                report.name,
                report.settings.label()
            );
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::settings::Setting;

    #[test]
    fn the_example_job_reads_back_as_a_plain_summary() {
        let job = Job::example();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        let expected = "\
Photo on a wooden coaster: valid
  Source    photo
  Material  Wood (wood), burns dark; a photo is not inverted
  Module    20 W blue diode (blue-20w)
  Object    flat
  Design    90 x 90 mm
  Layers
    Photo: dithered engrave, 0.08 mm (125 lines/cm), 1125 x 1125 px, engraves at 90.00 x 90.00 mm; no settings yet
";
        assert_eq!(report.text(&job), expected);
    }

    #[test]
    fn a_design_that_is_not_a_whole_number_of_lines_shows_its_engraved_size() {
        let mut job = Job::example();
        job.design_size_mm = Size::new(100.0, 62.5);
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.layers[0].grid_px, Some(PixelSize::new(1250, 781)));
        let text = report.text(&job);
        assert!(
            text.contains("1250 x 781 px, engraves at 100.00 x 62.48 mm"),
            "{text}"
        );
    }

    #[test]
    fn vector_layers_have_no_grid() {
        let mut job = Job::example();
        job.layers[0].operation = Operation::FillEngrave;
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.layers[0].grid_px, None);
        assert_eq!(report.layers[0].engraved_size_mm, None);
        let text = report.text(&job);
        assert!(
            text.contains("Photo: filled engrave, 0.08 mm (125 lines/cm); no settings yet"),
            "{text}"
        );
    }

    #[test]
    fn a_material_on_the_do_not_laser_list_is_called_out() {
        let mut job = Job::example();
        job.material.name = "White vinyl".to_owned();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        assert_eq!(report.do_not_laser, ["pvc"]);
        let text = report.text(&job);
        assert!(
            text.contains(
                "  DO NOT    laser this: its name is on the do-not-laser list (PVC and vinyl)\n"
            ),
            "{text}"
        );
        // The example job's wood is not on the list.
        let report = Report::new(&Job::example(), &MachineProfile::default()).unwrap();
        assert!(report.do_not_laser.is_empty());
        assert!(!report.text(&Job::example()).contains("DO NOT"));
    }

    #[test]
    fn settings_state_follows_the_settings() {
        let mut settings = LaserSettings::empty();
        assert_eq!(SettingsState::of(&settings), SettingsState::Empty);
        settings.power_percent = Some(Setting::proven(60.0));
        assert_eq!(SettingsState::of(&settings), SettingsState::Incomplete);
        settings.speed_mm_per_s = Some(Setting::proven(150.0));
        settings.passes = Some(Setting::manual(1));
        assert_eq!(SettingsState::of(&settings), SettingsState::Untested);
        settings.passes = Some(Setting::proven(1));
        assert_eq!(SettingsState::of(&settings), SettingsState::Proven);
    }

    #[test]
    fn the_report_serializes_for_scripts() {
        let job = Job::example();
        let report = Report::new(&job, &MachineProfile::default()).unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "valid": true,
                "name": "Photo on a wooden coaster",
                "module": "20 W blue diode",
                "inverts_photo": false,
                "do_not_laser": [],
                "layers": [{
                    "name": "Photo",
                    "operation": "dither_engrave",
                    "grid_px": { "width": 1125, "height": 1125 },
                    "engraved_size_mm": { "width": 90.0, "height": 90.0 },
                    "settings": "empty"
                }]
            })
        );
    }
}
