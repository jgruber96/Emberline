//! `emberline-cli photo`: continuous tone to laser dots (brief section 4.2).
//!
//! The whole of `ember-photo` from the command line:
//!
//! - `photo convert` makes the raster the laser engraves: the picture
//!   framed, put on the machine grid, adjusted, turned into burn for the
//!   material and dithered, or turned into power by pixel.
//! - `photo preview` writes the adjusted picture at screen size, before it
//!   is turned into burn, for choosing the settings by eye.
//! - `photo methods` lists the dither methods.
//! - `photo settings` writes the settings document that `--settings` reads.
//!
//! What a job decides (size, line interval, operation, material, tone
//! curve) comes from `--job`, or from options that stand in for one.
//!
//! `--isolate` on `convert` and `preview` engraves the subject of the photo
//! alone (`ember_photo::subject`): it is found in the box `--isolate-box`
//! gives, or in one that is guessed, and `--isolate-mask` writes what was
//! found as a picture that `--mask` reads, to look at or to correct.
//!
//! **Not here yet:** a photo for an object that is not flat. The pipeline
//! takes any warp, but the warp for a tumbler is made by `ember-geom`, which
//! is built beside this in Phase 1; the two are joined in Phase 2. Until
//! then a job for a cylinder or a tapered tumbler exits with status 3.
//! `PLAN.md` lists it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::{Job, Operation};
use ember_core::machine::LaserKind;
use ember_core::material::{BurnResult, Material};
use ember_core::raster::{BurnPixels, BurnRaster, Picture};
use ember_core::units::{LineInterval, Mm};
use ember_core::warp::Identity;
use ember_photo::burn::dot_gain_curve;
use ember_photo::dither::Method;
use ember_photo::subject::{Hints, Region, isolate};
use ember_photo::{Crop, Fit, Frame, Inversion, Settings, Source, Target, mask_of};

use crate::context::{Context, print_json};
use crate::io::{self, Written};

/// The arguments of `photo`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Turn a photo into the raster the laser engraves
    ///
    /// Reads a PNG, a JPEG or a HEIC and writes a PNG for xTool Studio: one
    /// pixel to each line of the laser, one bit a pixel where it is dithered,
    /// black where the laser fires, with its resolution recorded. Give the
    /// job with --job, or the size (--width or --height) and the material
    /// (--material or --burns).
    Convert(Box<Convert>),
    /// Write a photo as it will be engraved, before it becomes dots
    ///
    /// The picture framed and adjusted as the options say, at screen size:
    /// for choosing the settings by eye.
    Preview(Box<Preview>),
    /// List the dither methods
    Methods,
    /// Print the settings document that --settings reads, with its defaults
    Settings {
        /// Write the document to this file instead of printing it
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

/// How the picture is framed and adjusted: shared by `convert` and
/// `preview`.
#[derive(Debug, clap::Args)]
struct Look {
    /// A settings document to start from (`photo settings` writes one); the
    /// options below then change single settings of it
    #[arg(long, value_name = "FILE")]
    settings: Option<PathBuf>,

    /// Turn the picture clockwise by this many degrees
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    rotate: Option<f64>,

    /// Keep only this part of the turned picture: left, top, width and
    /// height, in its pixels
    #[arg(long, value_name = "X,Y,W,H", value_parser = parse_crop, allow_hyphen_values = true)]
    crop: Option<Crop>,

    /// How the picture is laid on a page of another shape: contain, cover
    /// or stretch
    #[arg(long, value_name = "HOW", value_parser = parse_fit)]
    fit: Option<Fit>,

    /// A picture that says what to keep of the photo: white keeps, black
    /// drops, and what is dropped is not engraved
    #[arg(long, value_name = "FILE")]
    mask: Option<PathBuf>,

    /// Engrave only the subject of the photo, a person, a pet or an object:
    /// it is told from what is behind it, which is left out
    ///
    /// It is told by colour and by where the picture changes; nothing is
    /// downloaded and nothing leaves the computer. Without --isolate-box
    /// the subject is looked for wherever it stands out, which finds a
    /// subject against a plain background; in front of a busy background,
    /// or one of its own colour, give the box. Look at what was found with
    /// --isolate-mask.
    #[arg(long, conflicts_with = "mask")]
    isolate: bool,

    /// A box round the subject for --isolate: left, top, width and height,
    /// in the photo's own pixels, before it is turned or cropped
    #[arg(long, value_name = "X,Y,W,H", value_parser = parse_box, requires = "isolate", allow_hyphen_values = true)]
    isolate_box: Option<[f64; 4]>,

    /// Write what --isolate found as a picture, white for the subject and
    /// black for what is left out: --mask reads it
    #[arg(long, value_name = "FILE", requires = "isolate")]
    isolate_mask: Option<PathBuf>,

    /// Exposure, in stops: 1 doubles the light, -1 halves it
    #[arg(long, value_name = "STOPS", allow_negative_numbers = true)]
    exposure: Option<f64>,

    /// Contrast about middle grey, from -2 to 2; 0 is none
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    contrast: Option<f64>,

    /// Local contrast, from -1 to 2; 0 is none
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    local_contrast: Option<f64>,

    /// How far local contrast looks round each point, in millimetres on the
    /// piece
    #[arg(long, value_name = "MM")]
    local_contrast_radius: Option<f64>,

    /// Sharpening, from 0 to 5; 0 is none
    #[arg(long, value_name = "N")]
    sharpen: Option<f64>,

    /// The radius of the sharpening, in millimetres on the piece; left out,
    /// it is a tenth of a millimetre, or one line where lines are coarser
    #[arg(long, value_name = "MM")]
    sharpen_radius: Option<f64>,

    /// The width to engrave at, in millimetres; the height follows from the
    /// picture's shape unless it is given too
    #[arg(long, value_name = "MM")]
    width: Option<f64>,

    /// The height to engrave at, in millimetres
    #[arg(long, value_name = "MM")]
    height: Option<f64>,
}

/// The arguments of `photo convert`.
#[derive(Debug, clap::Args)]
struct Convert {
    /// The photo: a PNG, a JPEG or a HEIC
    file: PathBuf,

    /// The PNG to write for xTool Studio
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    #[command(flatten)]
    look: Look,

    /// A job document: the size, the line interval, dithered or grayscale,
    /// the material and its tone curve are taken from it
    #[arg(
        long,
        value_name = "FILE",
        conflicts_with_all = [
            "width", "height", "lines_per_cm", "material", "burns", "grayscale", "dot_gain"
        ]
    )]
    job: Option<PathBuf>,

    /// The material, by the id `materials` lists for it, such as wood or
    /// slate: it says whether the photo is inverted
    #[arg(long, value_name = "ID", conflicts_with = "burns")]
    material: Option<String>,

    /// For a material that is not built in: whether a burn comes out light
    /// or dark on it
    #[arg(long, value_name = "HOW", value_parser = parse_burns)]
    burns: Option<BurnResult>,

    /// The line interval, as xTool Studio states it: a whole number of
    /// lines per cm from 10 to 300. Left out, it is the one that matches
    /// the laser's spot
    #[arg(long, value_name = "N")]
    lines_per_cm: Option<u32>,

    /// Write power by pixel instead of dots, for a material on which power
    /// gives real tone (mainly wood)
    #[arg(long)]
    grayscale: bool,

    /// How much stronger than asked a half-tone comes out on the material,
    /// from -0.25 to 0.25, to be made up for. A tone curve in a job, read
    /// from a calibration card, is better
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    dot_gain: Option<f64>,

    /// Whether the photo is inverted: auto (as the material needs), on or
    /// off
    #[arg(long, value_name = "WHEN", value_parser = parse_inversion)]
    invert: Option<Inversion>,

    /// The dither method; `photo methods` lists them
    #[arg(long, value_name = "METHOD", value_parser = parse_method)]
    dither: Option<Method>,

    /// Bayer: the side of the matrix, 2, 4, 8 or 16
    #[arg(long, value_name = "N")]
    bayer_size: Option<u32>,

    /// Halftone: the angle of the screen in degrees, anticlockwise from the
    /// scan lines
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    halftone_angle: Option<f64>,

    /// Halftone: rows of dots, or lines, per cm of the piece
    #[arg(long, value_name = "N")]
    halftone_per_cm: Option<f64>,

    /// Threshold: the burn above which a pixel is burned, above 0 and
    /// below 1
    #[arg(long, value_name = "N")]
    threshold: Option<f64>,

    /// Error diffusion and blue noise: which arrangement of dots to make
    #[arg(long, value_name = "N")]
    seed: Option<u64>,
}

/// The arguments of `photo preview`.
#[derive(Debug, clap::Args)]
struct Preview {
    /// The photo: a PNG, a JPEG or a HEIC
    file: PathBuf,

    /// The PNG to write
    #[arg(short, long, value_name = "FILE")]
    output: PathBuf,

    #[command(flatten)]
    look: Look,

    /// The longer side of the preview, in pixels
    #[arg(long, value_name = "PX", default_value_t = 1024)]
    size: u32,
}

/// A name as it may be typed: lower case, with `-` for `_`.
fn typed(text: &str) -> String {
    text.trim().to_lowercase().replace('-', "_")
}

fn parse_crop(text: &str) -> std::result::Result<Crop, String> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|part| part.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| format!("{text:?} is not four numbers: left,top,width,height"))?;
    match numbers[..] {
        [x, y, width, height] => Ok(Crop {
            x,
            y,
            width,
            height,
        }),
        _ => Err(format!(
            "{text:?} is {} numbers; four are needed: left,top,width,height",
            numbers.len()
        )),
    }
}

fn parse_box(text: &str) -> std::result::Result<[f64; 4], String> {
    let numbers: Vec<f64> = text
        .split(',')
        .map(|part| part.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| format!("{text:?} is not four numbers: left,top,width,height"))?;
    match numbers[..] {
        [x, y, width, height] if [x, y, width, height].iter().all(|n| n.is_finite()) => {
            if width > 0.0 && height > 0.0 {
                Ok([x, y, width, height])
            } else {
                Err(format!("{text:?} is a box with no width or no height"))
            }
        }
        _ => Err(format!(
            "{text:?} is not four numbers: left,top,width,height"
        )),
    }
}

fn parse_fit(text: &str) -> std::result::Result<Fit, String> {
    Fit::ALL
        .into_iter()
        .find(|fit| fit.label() == typed(text))
        .ok_or_else(|| format!("{text:?} is not one of contain, cover and stretch"))
}

fn parse_burns(text: &str) -> std::result::Result<BurnResult, String> {
    BurnResult::ALL
        .into_iter()
        .find(|burn| burn.label() == typed(text))
        .ok_or_else(|| format!("{text:?} is neither light nor dark"))
}

fn parse_inversion(text: &str) -> std::result::Result<Inversion, String> {
    Inversion::ALL
        .into_iter()
        .find(|inversion| inversion.label() == typed(text))
        .ok_or_else(|| format!("{text:?} is not one of auto, on and off"))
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

impl Look {
    /// The settings to work with: the document given, or the defaults, with
    /// each option that was given put over it.
    fn settings(&self) -> Result<Settings> {
        let mut settings: Settings = match &self.settings {
            Some(path) => io::read_document(path)?,
            None => Settings::default(),
        };
        let frame = &mut settings.frame;
        frame.rotate_deg = self.rotate.unwrap_or(frame.rotate_deg);
        frame.crop_px = self.crop.or(frame.crop_px);
        frame.fit = self.fit.unwrap_or(frame.fit);
        let tone = &mut settings.tone;
        tone.exposure_stops = self.exposure.unwrap_or(tone.exposure_stops);
        tone.contrast = self.contrast.unwrap_or(tone.contrast);
        tone.local_contrast = self.local_contrast.unwrap_or(tone.local_contrast);
        tone.local_contrast_radius_mm = self
            .local_contrast_radius
            .unwrap_or(tone.local_contrast_radius_mm);
        tone.sharpen = self.sharpen.unwrap_or(tone.sharpen);
        tone.sharpen_radius_mm = self.sharpen_radius.or(tone.sharpen_radius_mm);
        Ok(settings)
    }

    /// Reads the photo into a source, with the mask if there is one, or
    /// with its subject found if that was asked for.
    fn source(&self, file: &Path, context: &Context) -> Result<(Source, Option<Isolated>)> {
        let image = io::read_picture(file, context)?;
        let source = Source::new(&image.picture);
        if self.isolate {
            let (source, isolated) = self.isolated(file, &image.picture, source, context)?;
            return Ok((source, Some(isolated)));
        }
        // The file's own pixels are not needed again, and may be large.
        drop(image);
        Ok(match &self.mask {
            Some(path) => {
                let mask = io::read_picture(path, context)?;
                (source.with_mask(&mask_of(&mask.picture)), None)
            }
            None => (source, None),
        })
    }

    /// Finds the subject of `picture` and lays it over `source` as its
    /// mask, and writes the mask where that was asked for.
    fn isolated(
        &self,
        file: &Path,
        picture: &Picture,
        source: Source,
        context: &Context,
    ) -> Result<(Source, Isolated)> {
        let size = picture.size();
        let (width, height) = (f64::from(size.width), f64::from(size.height));
        let hints = Hints {
            region: self.isolate_box.map(|[x, y, w, h]| Region {
                x: x / width,
                y: y / height,
                width: w / width,
                height: h / height,
            }),
            marks: None,
        };
        let found = isolate(picture, &hints).map_err(|error| match error {
            // The engine speaks of a region in fractions; the person gave
            // a box in pixels.
            Error::Invalid { .. } => Error::invalid(
                "arguments",
                "isolate-box",
                format!("the box lies outside the photo, which is {size}"),
            ),
            other => other,
        })?;
        if found.is_empty() {
            return Err(Error::invalid(
                "photo",
                "isolate",
                format!(
                    "no subject was found in {}{}",
                    file.display(),
                    if found.guessed {
                        ": nothing stands out from what is round it. Say where the subject is \
                         with --isolate-box left,top,width,height"
                    } else {
                        " inside the box: it is all of one kind with what is outside it. Try a \
                         box that leaves a little room round the subject"
                    }
                ),
            ));
        }
        let box_px = [
            found.region.x * width,
            found.region.y * height,
            found.region.width * width,
            found.region.height * height,
        ]
        .map(f64::round);
        if found.guessed {
            context.note(&format!(
                "no box was given, so the subject was looked for wherever it stands out: it \
                 was found in the box {},{},{},{}, and is {:.0}% of the photo. If that is not \
                 the subject, give its box with --isolate-box",
                box_px[0],
                box_px[1],
                box_px[2],
                box_px[3],
                found.share * 100.0
            ));
        }
        let wrote = match &self.isolate_mask {
            Some(path) => Some(io::write_picture(
                path,
                &Picture::Gray8(found.mask.clone()),
            )?),
            None => None,
        };
        Ok((
            source.with_mask(&found.coverage()),
            Isolated {
                subject: Subject {
                    box_px,
                    guessed: found.guessed,
                    share: found.share,
                },
                wrote,
            },
        ))
    }

    /// The size to engrave at for a picture of `source` pixels framed as
    /// `frame` says: as given, with the side that was not given following
    /// from the picture's shape. `None` if neither side was given.
    fn design_size(&self, frame: &Frame, source: PixelSize) -> Result<Option<Size>> {
        Ok(match (self.width, self.height) {
            (Some(width), Some(height)) => Some(Size::new(width, height)),
            (Some(width), None) => Some(frame.design_size_for_width(source, Mm::new(width))?),
            (None, Some(height)) => Some(frame.design_size_for_height(source, Mm::new(height))?),
            (None, None) => None,
        })
    }

    /// Refuses to write the result over the photo or the mask, or the
    /// subject's mask over either of them or over the result.
    fn keep_apart(&self, file: &Path, output: &Path) -> Result<()> {
        io::keep_apart(file, output)?;
        if let Some(mask) = &self.mask {
            io::keep_apart(mask, output)?;
        }
        if let Some(found) = &self.isolate_mask {
            io::keep_apart(file, found)?;
            // Neither need exist yet, so they are told apart by name.
            let named = |path: &Path| std::path::absolute(path).unwrap_or(path.to_path_buf());
            if named(found) == named(output) {
                return Err(Error::invalid(
                    "arguments",
                    "isolate-mask",
                    format!(
                        "the subject's mask and the result would both be written to {}: give                          them different names",
                        output.display()
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// The subject `--isolate` found, as it is reported.
#[derive(Debug, Clone, Serialize)]
struct Subject {
    /// The box it was looked for in: left, top, width and height, in the
    /// photo's pixels.
    box_px: [f64; 4],
    /// Whether the box was guessed, rather than given.
    guessed: bool,
    /// How much of the photo is subject, from 0 to 1.
    share: f64,
}

impl Subject {
    fn text(&self) -> String {
        let [x, y, width, height] = self.box_px;
        format!(
            "{:.0}% of the photo, found in the box {x},{y},{width},{height}{}",
            self.share * 100.0,
            if self.guessed {
                ", which was guessed"
            } else {
                ""
            }
        )
    }
}

/// What `--isolate` did.
struct Isolated {
    subject: Subject,
    /// The mask, where it was written.
    wrote: Option<Written>,
}

/// What a job, or the options that stand in for one, decide.
struct Decided {
    target: Target,
    /// The design size, where a job gives it. Otherwise it follows from the
    /// picture.
    design: Option<Size>,
    /// The material's name, where one was named.
    material: Option<String>,
    tone_curve: ToneCurveFrom,
}

/// Where the tone curve in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ToneCurveFrom {
    /// There is none: the mark wanted is the burn asked for.
    None,
    /// From the job's layer.
    Job,
    /// Made from `--dot-gain`.
    DotGain,
}

impl Convert {
    fn decided(&self, context: &Context) -> Result<Decided> {
        match &self.job {
            Some(path) => {
                let job: Job = io::read_document(path)?;
                job.validate(&context.profile)?;
                if !job.object.is_flat() {
                    return Err(Error::unsupported(format!(
                        "a photo for a {}: the pipeline takes the warp for it, but the warp is \
                         made by ember-geom, and `photo convert` is joined to it in Phase 2",
                        job.object.label()
                    )));
                }
                for entry in job.material.do_not_laser() {
                    context.note(&format!(
                        "{} is on the do-not-laser list ({}): {}",
                        job.material.name, entry.name, entry.danger
                    ));
                }
                let target = Target::from_job(&job)?;
                Ok(Decided {
                    tone_curve: if target.tone_curve.is_some() {
                        ToneCurveFrom::Job
                    } else {
                        ToneCurveFrom::None
                    },
                    target,
                    design: Some(job.design_size_mm),
                    material: Some(job.material.name),
                })
            }
            None => self.decided_by_options(context),
        }
    }

    fn decided_by_options(&self, context: &Context) -> Result<Decided> {
        let (burn_result, material, lasers) = match (&self.material, self.burns) {
            (Some(id), _) => {
                let builtin = Material::builtin();
                let wanted = typed(id).replace('_', "-");
                let material = builtin
                    .iter()
                    .find(|material| material.id.as_str() == wanted)
                    .ok_or_else(|| {
                        let ids: Vec<&str> = builtin.iter().map(|m| m.id.as_str()).collect();
                        Error::invalid(
                            "arguments",
                            "material",
                            format!(
                                "{id:?} is not a built-in material; they are: {}. For any other, \
                                 say how it burns with --burns light or --burns dark",
                                ids.join(", ")
                            ),
                        )
                    })?;
                (
                    material.burn_result,
                    Some(material.name.clone()),
                    material.lasers.clone(),
                )
            }
            (None, Some(burns)) => (burns, None, Vec::new()),
            (None, None) => {
                return Err(Error::invalid(
                    "arguments",
                    "material",
                    "say what the photo is for: --material with a built-in material's id, \
                     --burns light or --burns dark, or --job with a job document",
                ));
            }
        };
        let interval = match self.lines_per_cm {
            Some(lines) => LineInterval::offered(lines)?,
            None => spot_matched(context, &lasers)?,
        };
        let (tone_curve, from) = match self.dot_gain {
            Some(gain) => (Some(dot_gain_curve(gain)?), ToneCurveFrom::DotGain),
            None => (None, ToneCurveFrom::None),
        };
        Ok(Decided {
            target: Target {
                interval,
                operation: if self.grayscale {
                    Operation::GrayscaleEngrave
                } else {
                    Operation::DitherEngrave
                },
                burn_result,
                tone_curve,
            },
            design: None,
            material,
            tone_curve: from,
        })
    }

    /// The settings: the document and the look, with the options of
    /// `convert` put over them.
    fn settings(&self) -> Result<Settings> {
        let mut settings = self.look.settings()?;
        settings.inversion = self.invert.unwrap_or(settings.inversion);
        let dither = &mut settings.dither;
        dither.method = self.dither.unwrap_or(dither.method);
        dither.bayer_size = self.bayer_size.unwrap_or(dither.bayer_size);
        dither.halftone_angle_deg = self.halftone_angle.unwrap_or(dither.halftone_angle_deg);
        dither.halftone_per_cm = self.halftone_per_cm.unwrap_or(dither.halftone_per_cm);
        dither.threshold = self.threshold.unwrap_or(dither.threshold);
        dither.seed = self.seed.unwrap_or(dither.seed);
        Ok(settings)
    }
}

/// The line interval that matches the spot of the module a material is
/// engraved with: the machine's first module of a kind the material takes,
/// or its first module where no material was named.
fn spot_matched(context: &Context, lasers: &[LaserKind]) -> Result<LineInterval> {
    let profile = &context.profile;
    let module = lasers
        .iter()
        .find_map(|&kind| profile.module_of_kind(kind))
        .or(profile.modules.first())
        .ok_or_else(|| Error::invalid("machine profile", "modules", "has no laser module"))?;
    module.spot_matched_interval()
}

/// What `photo convert` reports.
#[derive(Debug, Serialize)]
struct Report {
    file: String,
    /// The size of the photo, in its own pixels.
    source_px: PixelSize,
    /// The size it engraves at.
    engraved_size_mm: Size,
    /// The machine grid: one pixel to a line of the laser.
    grid_px: PixelSize,
    line_interval_mm: LineInterval,
    lines_per_cm: f64,
    operation: Operation,
    /// The material's name, where one was named.
    material: Option<String>,
    burn_result: BurnResult,
    /// Whether the photo was inverted, so that its bright parts are burned.
    inverted: bool,
    /// The dither method, where the output is dithered.
    dither: Option<Method>,
    tone_curve: ToneCurveFrom,
    /// How much of full burn the raster asks for, all in all: the share of
    /// its pixels that are burned, or its mean power.
    burn_share: f64,
    /// The subject that was engraved alone, where --isolate asked for it.
    subject: Option<Subject>,
    wrote: Vec<Written>,
}

/// How much of full burn a raster asks for, from 0 to 1.
fn burn_share(raster: &BurnRaster) -> f64 {
    let (sum, count) = match &raster.pixels {
        BurnPixels::Dithered(dots) => (
            dots.as_slice().iter().filter(|&&on| on).count() as f64,
            dots.as_slice().len(),
        ),
        BurnPixels::Grayscale(power) => (
            power.as_slice().iter().map(|&p| f64::from(p)).sum::<f64>() / 255.0,
            power.as_slice().len(),
        ),
    };
    sum / count as f64
}

impl Report {
    /// The report as text for a person to read.
    fn text(&self) -> String {
        const LABEL: usize = 12;
        let mut text = format!(
            "{}: {}, engraved at {:.2}\n",
            self.file, self.source_px, self.engraved_size_mm
        );
        let mut line = |label: &str, value: String| {
            let _ = writeln!(text, "  {label:<LABEL$}{value}");
        };
        line(
            "Grid",
            format!(
                "{}, one pixel to a line of {}",
                self.grid_px, self.line_interval_mm
            ),
        );
        line(
            "Material",
            format!(
                "{}burns {}; the photo is {}",
                match &self.material {
                    Some(name) => format!("{name}, "),
                    None => String::new(),
                },
                self.burn_result,
                if self.inverted {
                    "inverted"
                } else {
                    "not inverted"
                }
            ),
        );
        line(
            "Output",
            match self.dither {
                Some(method) => format!("dots, dithered by {method}"),
                None => "power by pixel (grayscale)".to_owned(),
            },
        );
        line(
            "Tone curve",
            match self.tone_curve {
                ToneCurveFrom::None => "none: the burn asked for is the mark wanted".to_owned(),
                ToneCurveFrom::Job => "the job's, from the logbook".to_owned(),
                ToneCurveFrom::DotGain => "made from the dot gain given".to_owned(),
            },
        );
        if let Some(subject) = &self.subject {
            line("Subject", subject.text());
        }
        line(
            "Burn",
            format!("{:.1}% of full burn, all in all", self.burn_share * 100.0),
        );
        for file in &self.wrote {
            let _ = writeln!(text, "{}", file.line());
        }
        text
    }
}

fn convert(args: &Convert, context: &Context) -> Result<()> {
    args.look.keep_apart(&args.file, &args.output)?;
    // Everything that can be wrong without the photo is found before the
    // photo is read.
    let settings = args.settings()?;
    let decided = args.decided(context)?;
    let (source, isolated) = args.look.source(&args.file, context)?;
    settings.validate(source.size())?;

    let interval = decided.target.interval;
    let design = match decided.design {
        Some(design) => design,
        None => {
            let asked = args
                .look
                .design_size(&settings.frame, source.size())?
                .ok_or_else(|| {
                    Error::invalid(
                        "arguments",
                        "width",
                        "say how large to engrave: --width or --height in millimetres, or both, \
                         or --job with a job document",
                    )
                })?;
            // A size that is not a whole number of lines is engraved at the
            // nearest that is; the picture is laid on that, edge to edge.
            interval.physical_size(interval.grid_size(asked)?)
        }
    };
    let raster = ember_photo::process(&source, &settings, &Identity::new(design), &decided.target)?;
    let written = io::write_burn(&args.output, &raster)?;
    let (subject, mask_written) = match isolated {
        Some(isolated) => (Some(isolated.subject), isolated.wrote),
        None => (None, None),
    };
    let report = Report {
        file: args.file.display().to_string(),
        source_px: source.size(),
        engraved_size_mm: raster.physical_size(),
        grid_px: raster.size(),
        line_interval_mm: interval,
        lines_per_cm: interval
            .offered_lines_per_cm()
            .map_or_else(|| interval.lines_per_cm(), f64::from),
        operation: raster.operation(),
        material: decided.material,
        burn_result: decided.target.burn_result,
        inverted: settings.inversion.inverts(decided.target.burn_result),
        dither: (raster.operation() == Operation::DitherEngrave).then_some(settings.dither.method),
        tone_curve: decided.tone_curve,
        burn_share: burn_share(&raster),
        subject,
        wrote: std::iter::once(written).chain(mask_written).collect(),
    };
    if context.json {
        print_json(&report)
    } else {
        crate::context::print_text(&report.text());
        Ok(())
    }
}

/// The width a preview is taken to be engraved at when none is given, in
/// millimetres: the sizes of sharpening and local contrast are measured on
/// the piece, so a preview has to be of some size.
const PREVIEW_WIDTH_MM: f64 = 100.0;

fn preview(args: &Preview, context: &Context) -> Result<()> {
    args.look.keep_apart(&args.file, &args.output)?;
    let settings = args.look.settings()?;
    let (source, isolated) = args.look.source(&args.file, context)?;
    settings.validate(source.size())?;
    let design = match args.look.design_size(&settings.frame, source.size())? {
        Some(design) => design,
        None => {
            context.note(&format!(
                "no size was given, so the preview is of the photo engraved {PREVIEW_WIDTH_MM} \
                 mm wide; sharpening and local contrast are sized on the piece"
            ));
            settings
                .frame
                .design_size_for_width(source.size(), Mm::new(PREVIEW_WIDTH_MM))?
        }
    };
    let picture = ember_photo::preview(&source, &settings, &Identity::new(design), args.size)?;
    let written = io::write_picture(&args.output, &picture)?;
    let wrote: Vec<Written> = std::iter::once(written)
        .chain(isolated.and_then(|isolated| isolated.wrote))
        .collect();
    io::report(&wrote, context)
}

/// What `photo methods` reports about one method.
#[derive(Debug, Serialize)]
struct MethodReport {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    /// The settings the method reads, by their names in a settings
    /// document.
    uses: &'static [&'static str],
}

fn methods_text() -> String {
    let width = Method::ALL
        .iter()
        .map(|method| method.id().len())
        .max()
        .unwrap_or(0);
    let mut text = String::new();
    for method in Method::ALL {
        let _ = writeln!(
            text,
            "{:<width$}  {}",
            method.id().replace('_', "-"),
            method.description()
        );
    }
    text
}

/// Runs `photo`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Convert(convert_args) => convert(convert_args, context),
        Action::Preview(preview_args) => preview(preview_args, context),
        Action::Methods => {
            if context.json {
                let methods: Vec<MethodReport> = Method::ALL
                    .into_iter()
                    .map(|method| MethodReport {
                        id: method.id(),
                        name: method.label(),
                        description: method.description(),
                        uses: method.uses(),
                    })
                    .collect();
                print_json(&methods)
            } else {
                crate::context::print_text(&methods_text());
                Ok(())
            }
        }
        Action::Settings { output: None } => {
            // A document, whether or not --json was given: it is meant to
            // be saved to a file.
            print!("{}", ember_core::json::to_json(&Settings::default())?);
            Ok(())
        }
        Action::Settings {
            output: Some(output),
        } => {
            let written = io::write_document(output, &Settings::default())?;
            io::report(&[written], context)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::What;

    #[test]
    fn names_are_read_however_they_are_typed() {
        assert_eq!(parse_method("floyd-steinberg"), Ok(Method::FloydSteinberg));
        assert_eq!(parse_method("Blue_Noise"), Ok(Method::BlueNoise));
        assert_eq!(parse_method(" halftone-dot "), Ok(Method::HalftoneDot));
        let error = parse_method("floyd").unwrap_err();
        assert!(
            error.contains("they are: floyd-steinberg, jarvis-judice-ninke"),
            "{error}"
        );
        for method in Method::ALL {
            assert_eq!(parse_method(method.id()), Ok(method));
        }
        assert_eq!(parse_fit("Cover"), Ok(Fit::Cover));
        assert!(parse_fit("fill").is_err());
        assert_eq!(parse_burns("light"), Ok(BurnResult::Light));
        assert!(parse_burns("lighter").is_err());
        assert_eq!(parse_inversion("OFF"), Ok(Inversion::Off));
        assert!(parse_inversion("never").is_err());
    }

    #[test]
    fn a_crop_is_four_numbers() {
        assert_eq!(
            parse_crop("10, 20.5,300,200"),
            Ok(Crop {
                x: 10.0,
                y: 20.5,
                width: 300.0,
                height: 200.0
            })
        );
        assert_eq!(parse_crop("-5,0,10,10").unwrap().x, -5.0);
        assert!(parse_crop("1,2,3").unwrap_err().contains("3 numbers"));
        assert!(
            parse_crop("1,2,three,4")
                .unwrap_err()
                .contains("not four numbers")
        );
    }

    fn report() -> Report {
        Report {
            file: "photo.jpg".to_owned(),
            source_px: PixelSize::new(6000, 4000),
            engraved_size_mm: Size::new(150.0, 100.0),
            grid_px: PixelSize::new(1875, 1250),
            line_interval_mm: LineInterval::offered(125).unwrap(),
            lines_per_cm: 125.0,
            operation: Operation::DitherEngrave,
            material: Some("Slate".to_owned()),
            burn_result: BurnResult::Light,
            inverted: true,
            dither: Some(Method::JarvisJudiceNinke),
            tone_curve: ToneCurveFrom::None,
            burn_share: 0.3721,
            subject: None,
            wrote: vec![Written {
                path: "out.png".to_owned(),
                what: What::BurnPng {
                    size_px: PixelSize::new(1875, 1250),
                    size_mm: Size::new(150.0, 100.0),
                    lines_per_cm: 125.0,
                    operation: Operation::DitherEngrave,
                },
            }],
        }
    }

    #[test]
    fn a_converted_photo_reads_as_a_plain_summary() {
        let expected = "\
photo.jpg: 6000 x 4000 px, engraved at 150.00 x 100.00 mm
  Grid        1875 x 1250 px, one pixel to a line of 0.08 mm (125 lines/cm)
  Material    Slate, burns light; the photo is inverted
  Output      dots, dithered by Jarvis-Judice-Ninke
  Tone curve  none: the burn asked for is the mark wanted
  Burn        37.2% of full burn, all in all
wrote out.png: 1875 x 1250 px, dithered engrave, 125 lines/cm, engraves at 150.00 x 100.00 mm
";
        assert_eq!(report().text(), expected);

        let grayscale = Report {
            material: None,
            burn_result: BurnResult::Dark,
            inverted: false,
            dither: None,
            tone_curve: ToneCurveFrom::DotGain,
            ..report()
        };
        let text = grayscale.text();
        assert!(
            text.contains("  Material    burns dark; the photo is not inverted\n"),
            "{text}"
        );
        assert!(
            text.contains("  Output      power by pixel (grayscale)\n"),
            "{text}"
        );
        assert!(
            text.contains("  Tone curve  made from the dot gain given\n"),
            "{text}"
        );

        let mut alone = Report {
            subject: Some(Subject {
                box_px: [1200.0, 300.0, 2400.0, 3600.0],
                guessed: false,
                share: 0.314,
            }),
            ..report()
        };
        let text = alone.text();
        assert!(
            text.contains("  Subject     31% of the photo, found in the box 1200,300,2400,3600\n"),
            "{text}"
        );
        alone.subject.as_mut().unwrap().guessed = true;
        assert!(
            alone
                .text()
                .contains("found in the box 1200,300,2400,3600, which was guessed\n"),
            "{}",
            alone.text()
        );
    }

    #[test]
    fn a_box_for_the_subject_is_four_numbers_with_a_width_and_a_height() {
        assert_eq!(
            parse_box("10, 20,300,400.5"),
            Ok([10.0, 20.0, 300.0, 400.5])
        );
        assert_eq!(
            parse_box("-10,-20,300,400"),
            Ok([-10.0, -20.0, 300.0, 400.0])
        );
        for (text, says) in [
            ("1,2,3", "not four numbers"),
            ("1,2,3,4,5", "not four numbers"),
            ("a,2,3,4", "not four numbers"),
            ("1,2,inf,4", "not four numbers"),
            ("1,2,0,4", "no width or no height"),
            ("1,2,3,-4", "no width or no height"),
        ] {
            assert!(parse_box(text).unwrap_err().contains(says), "{text}");
        }
    }

    #[test]
    fn the_report_serializes_for_scripts() {
        let value = serde_json::to_value(report()).unwrap();
        assert_eq!(value["source_px"]["width"], 6000);
        assert_eq!(value["engraved_size_mm"]["height"], 100.0);
        assert_eq!(value["grid_px"]["width"], 1875);
        assert_eq!(value["line_interval_mm"], 0.08);
        assert_eq!(value["lines_per_cm"], 125.0);
        assert_eq!(value["operation"], "dither_engrave");
        assert_eq!(value["material"], "Slate");
        assert_eq!(value["burn_result"], "light");
        assert_eq!(value["inverted"], true);
        assert_eq!(value["dither"], "jarvis_judice_ninke");
        assert_eq!(value["tone_curve"], "none");
        assert_eq!(value["burn_share"], 0.3721);
        assert_eq!(value["wrote"][0]["kind"], "burn_png");
    }

    #[test]
    fn every_method_is_listed_in_a_line() {
        let text = methods_text();
        assert_eq!(text.lines().count(), Method::ALL.len());
        assert!(
            text.starts_with("floyd-steinberg      Error diffusion"),
            "{text}"
        );
        assert!(
            text.lines().all(|line| line.chars().count() <= 100),
            "{text}"
        );
    }
}
