//! Reading and writing files: the one place the command line does either.
//!
//! **Every subcommand reads its inputs and writes its outputs through the
//! functions here**, and none has a reader or a writer of its own. That is
//! what keeps six subcommands, built by six sessions, agreeing about what a
//! file means: a photo is upright and its colour profile is noticed whoever
//! reads it; an SVG has millimetres on its root and one colour per layer
//! whoever writes it; a PNG for the laser carries its resolution; a file is
//! written whole or not at all.
//!
//! | To read | Call | From |
//! |---|---|---|
//! | a photo, drawing or logo (PNG, JPEG, HEIC) | [`read_picture`] | `ember-import` |
//! | vector artwork that Emberline wrote (SVG) | [`read_art`] | `ember-export` |
//! | a raster for the laser that Emberline wrote (PNG) | [`read_burn`] | `ember-export` |
//! | either of those two, whichever the file is | [`read_export`] | `ember-export` |
//! | a job sheet that Emberline wrote (PDF) | [`read_sheet`] | `ember-export` |
//! | any of those three, whichever the file is | [`read_made`] | `ember-export` |
//! | a job, a profile, or any other document (JSON) | [`read_document`] | `ember-core` |
//!
//! | To write | Call |
//! |---|---|
//! | vector artwork, as SVG | [`write_art`] |
//! | a raster for the laser, as PNG | [`write_burn`] |
//! | a preview or any other picture, as PNG | [`write_picture`] |
//! | a document, as JSON | [`write_document`] |
//! | a job sheet, as PDF | [`write_sheet`] |
//!
//! | a list of names, or any other plain text | [`read_text`] | |
//! | the names of the files of one kind in a folder | [`list_folder`] | |
//!
//! Each writer returns a [`Written`]; a command collects them and hands them
//! to [`report`], which prints one line a file, or JSON under `--json`.
//!
//! # What is looked after for every subcommand
//!
//! - **No input is ever overwritten.** Every file read through this module,
//!   the `--profile` file included, is remembered, and every writer refuses
//!   to write onto one of them. A command that reads one file and writes
//!   another should still call [`keep_apart`] first, so that the slip is
//!   reported before the work is done and not after.
//! - **A failure part of the way says what was already written.** Every
//!   file written is remembered too; if the command then fails, the person
//!   is told which files exist ([`written_so_far`], used by `main`). So a
//!   command that writes many files, one per name in a list, simply writes
//!   them one after another with `?`.
//! - **A folder given where a file was meant** is refused by name, for
//!   reading and for writing.
//!
//! If something is missing here, it is missing for every subcommand: say so
//! instead of working round it (`CLAUDE.md`, "Working in parallel").

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::json::{self, Document};
use ember_core::raster::{BurnRaster, Picture};
use ember_core::vector::VectorArt;
use ember_export::{png, sheet, svg};
use ember_import::Image;

use crate::context::{Context, print_json};

/// The files this run has read, each under its resolved name.
static INPUTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// The files this run has written, as they were named.
static WRITTEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn locked<T>(list: &Mutex<T>) -> MutexGuard<'_, T> {
    // The lists are only ever pushed to, so one left by a panic is whole.
    list.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes that `path` is about to be read, so that nothing is written over
/// it later, and refuses a folder. Every reader here begins with this; call
/// it yourself only for a file that is read by other means.
pub fn input(path: &Path) -> Result<()> {
    if path.is_dir() {
        return Err(Error::format(
            path.display().to_string(),
            "it is a folder, not a file",
        ));
    }
    // A file that is not there has no resolved name; reading it reports
    // that.
    if let Ok(resolved) = std::fs::canonicalize(path) {
        locked(&INPUTS).push(resolved);
    }
    Ok(())
}

fn is_the_input(output: &Path) -> Error {
    Error::invalid(
        "arguments",
        "output",
        format!(
            "{} is the input; writing the result there would replace it",
            output.display()
        ),
    )
}

/// Refuses to write to `path` if it is a folder or one of this run's
/// inputs. Every writer here begins with this.
fn output(path: &Path) -> Result<()> {
    if path.is_dir() {
        return Err(Error::invalid(
            "arguments",
            "output",
            format!(
                "{} is a folder; give the name of the file to write",
                path.display()
            ),
        ));
    }
    match std::fs::canonicalize(path) {
        Ok(resolved) if locked(&INPUTS).contains(&resolved) => Err(is_the_input(path)),
        _ => Ok(()),
    }
}

/// The files this run has written so far, as they were named. `main` tells
/// the person about them when a command fails after writing some.
pub fn written_so_far() -> Vec<String> {
    locked(&WRITTEN).clone()
}

/// Reads a photo, a drawing or a logo: a PNG, a JPEG or a HEIC, whatever its
/// name says. The picture comes back upright. If the person should know
/// something about the file (its colour profile is not sRGB), they are told
/// on standard error.
pub fn read_picture(path: &Path, context: &Context) -> Result<Image> {
    input(path)?;
    let image = ember_import::read(path)?;
    if let Some(warning) = image.info.color_profile.warning() {
        context.note(&format!("{}: {warning}", path.display()));
    }
    Ok(image)
}

/// Reads vector artwork from an SVG file that Emberline wrote.
pub fn read_art(path: &Path) -> Result<VectorArt> {
    input(path)?;
    svg::read_file(path)
}

/// Reads a raster for the laser from a PNG file that Emberline wrote.
pub fn read_burn(path: &Path) -> Result<BurnRaster> {
    input(path)?;
    png::read_burn_file(path)
}

/// A file that Emberline wrote for xTool Studio, read back.
#[derive(Debug, Clone, PartialEq)]
pub enum Export {
    /// Vector artwork, from an SVG.
    Art(VectorArt),
    /// A raster for the laser, from a PNG.
    Burn(BurnRaster),
}

/// Reads a file that Emberline wrote for xTool Studio, whichever of the two
/// kinds it is, told from how the file begins and not from its name: a PNG
/// is read as a raster for the laser, and a file that begins as XML does as
/// an SVG. Anything else is refused as neither. This is what "the actual
/// output file" of brief section 4.5 is read with.
pub fn read_export(path: &Path) -> Result<Export> {
    const PNG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    input(path)?;
    let start = start_of(path)?;
    let text = start.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&start);
    let first = text.iter().find(|byte| !byte.is_ascii_whitespace());
    if start.starts_with(PNG) {
        read_burn(path).map(Export::Burn)
    } else if first == Some(&b'<') {
        read_art(path).map(Export::Art)
    } else {
        Err(Error::format(
            path.display().to_string(),
            if first.is_none() {
                "the file is empty"
            } else {
                "it is neither an SVG nor a PNG"
            },
        ))
    }
}

/// What is in a job sheet that Emberline wrote: its pages and its text.
pub fn read_sheet(path: &Path) -> Result<sheet::SheetInfo> {
    input(path)?;
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    sheet::inspect(&bytes).map_err(|error| match error {
        Error::Format { detail, .. } => Error::format(path.display().to_string(), detail),
        other => other,
    })
}

/// A file that Emberline made for the person, read back.
#[derive(Debug, Clone, PartialEq)]
pub enum Made {
    /// A file for xTool Studio.
    Export(Export),
    /// A job sheet, for the person at the laser.
    Sheet(sheet::SheetInfo),
}

/// Reads any file that Emberline writes for the person: a job sheet, told
/// by the PDF it begins as, or else a file for xTool Studio, read by
/// [`read_export`].
pub fn read_made(path: &Path) -> Result<Made> {
    input(path)?;
    if start_of(path)?.starts_with(b"%PDF-") {
        read_sheet(path).map(Made::Sheet)
    } else {
        read_export(path).map(Made::Export)
    }
}

/// What is in an SVG file that Emberline wrote: its size, and its layers
/// with their colours.
pub fn inspect_art(path: &Path) -> Result<svg::SvgInfo> {
    input(path)?;
    svg::inspect_file(path)
}

/// The first bytes of the file at `path`: enough to tell what kind it is.
fn start_of(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let failed = |error| Error::io(path, error);
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut start = Vec::new();
    file.take(64).read_to_end(&mut start).map_err(failed)?;
    Ok(start)
}

/// The files directly in `folder` whose names end in `.extension` (in any
/// case), in the order of their names. Folders inside it, and files whose
/// names begin with a full stop (a save in progress, or a file the system
/// keeps), are left out.
///
/// Fails if `folder` is not there or is a file. Listing reads nothing, so
/// nothing is noted as an input; each file listed is read through the
/// readers here, which note it.
pub fn list_folder(folder: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    if folder.is_file() {
        return Err(Error::format(
            folder.display().to_string(),
            "it is a file, not a folder",
        ));
    }
    let failed = |error| Error::io(folder, error);
    let suffix = format!(".{}", extension.to_lowercase());
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with('.') || !name.ends_with(&suffix) {
            continue;
        }
        if entry.file_type().map_err(failed)?.is_file() {
            found.push(entry.path());
        }
    }
    found.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    Ok(found)
}

/// Reads a file of plain text, such as a list of names: UTF-8, with or
/// without a byte-order mark. A file that is not text is refused as such.
pub fn read_text(path: &Path) -> Result<String> {
    input(path)?;
    let bytes = std::fs::read(path).map_err(|error| Error::io(path, error))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Error::format(
            path.display().to_string(),
            "it is not text; it may be a picture or another kind of file",
        )
    })?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// Reads a document: a job, a machine profile, or any other type that is
/// stored as JSON.
pub fn read_document<T: Document>(path: &Path) -> Result<T> {
    let text = read_text(path)?;
    if text.trim().is_empty() {
        return Err(Error::format(
            path.display().to_string(),
            "the file is empty",
        ));
    }
    // Say which file the trouble is in, as `json::read_file` does.
    json::from_json(&text).map_err(|error| match error {
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        Error::Invalid { what, problems } => Error::Invalid {
            what: format!("{what} in {}", path.display()),
            problems,
        },
        other => other,
    })
}

/// One file that a command wrote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Written {
    /// Where it was written.
    pub path: String,
    /// What it is.
    #[serde(flatten)]
    pub what: What,
}

/// What a written file is, with the facts a person checks first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum What {
    /// Vector artwork.
    Svg {
        /// The size the file states.
        size_mm: Size,
        /// How many layers have artwork.
        layers: usize,
        /// How many paths there are in all.
        paths: usize,
    },
    /// A raster for the laser.
    BurnPng {
        /// Its size in pixels: the machine grid.
        size_px: PixelSize,
        /// The size it engraves at.
        size_mm: Size,
        /// The line interval, as xTool Studio states it.
        lines_per_cm: f64,
        /// Dithered or power-modulated.
        operation: Operation,
    },
    /// A picture to look at.
    Picture {
        /// Its size in pixels.
        size_px: PixelSize,
        /// Its layout, such as `8-bit RGB`.
        layout: &'static str,
    },
    /// A job sheet.
    JobSheet {
        /// How many pages it has.
        pages: usize,
    },
    /// A JSON document.
    Document {
        /// The kind of document, such as `emberline.job`.
        format: &'static str,
    },
}

impl Written {
    fn new(path: &Path, what: What) -> Self {
        let path = path.display().to_string();
        locked(&WRITTEN).push(path.clone());
        Self { path, what }
    }

    /// The file in one line: `wrote name.svg: 100 x 62.5 mm, 2 layers, 3
    /// paths`.
    pub fn line(&self) -> String {
        let plural = |count: usize, word: &str| {
            format!("{count} {word}{}", if count == 1 { "" } else { "s" })
        };
        let detail = match &self.what {
            What::Svg {
                size_mm,
                layers,
                paths,
            } => format!(
                "{size_mm}, {}, {}",
                plural(*layers, "layer"),
                plural(*paths, "path")
            ),
            What::BurnPng {
                size_px,
                size_mm,
                lines_per_cm,
                operation,
            } => {
                format!("{size_px}, {operation}, {lines_per_cm} lines/cm, engraves at {size_mm:.2}")
            }
            What::Picture { size_px, layout } => format!("{size_px}, {layout}"),
            What::JobSheet { pages } => format!("job sheet, {}", plural(*pages, "page")),
            What::Document { format } => (*format).to_owned(),
        };
        format!("wrote {}: {detail}", self.path)
    }
}

/// Writes vector artwork as an SVG file for xTool Studio.
pub fn write_art(path: &Path, art: &VectorArt) -> Result<Written> {
    let text = svg::write(art)?;
    // What is reported is what the file holds, which leaves out layers and
    // paths with nothing to draw.
    let info = svg::inspect(&text)?;
    output(path)?;
    ember_export::save(path, text.as_bytes())?;
    Ok(Written::new(
        path,
        What::Svg {
            size_mm: info.size_mm,
            layers: info.layers.len(),
            paths: info.layers.iter().map(|layer| layer.paths).sum(),
        },
    ))
}

/// Writes a raster for the laser as a PNG file for xTool Studio.
pub fn write_burn(path: &Path, raster: &BurnRaster) -> Result<Written> {
    output(path)?;
    png::write_burn_file(path, raster)?;
    Ok(Written::new(
        path,
        What::BurnPng {
            size_px: raster.size(),
            size_mm: raster.physical_size(),
            lines_per_cm: raster
                .pitch
                .offered_lines_per_cm()
                .map_or_else(|| raster.pitch.lines_per_cm(), f64::from),
            operation: raster.operation(),
        },
    ))
}

/// Writes a picture as an ordinary PNG: a preview, or anything else meant
/// to be looked at.
pub fn write_picture(path: &Path, picture: &Picture) -> Result<Written> {
    output(path)?;
    png::write_picture_file(path, picture)?;
    Ok(Written::new(
        path,
        What::Picture {
            size_px: picture.size(),
            layout: picture.label(),
        },
    ))
}

/// Writes a job sheet as a PDF.
pub fn write_sheet(path: &Path, job_sheet: &sheet::JobSheet) -> Result<Written> {
    let bytes = sheet::write(job_sheet)?;
    let info = sheet::inspect(&bytes)?;
    output(path)?;
    ember_export::save(path, &bytes)?;
    Ok(Written::new(path, What::JobSheet { pages: info.pages }))
}

/// Writes a document as JSON, in the wrapper every Emberline file has.
pub fn write_document<T: Document>(path: &Path, value: &T) -> Result<Written> {
    output(path)?;
    ember_export::save(path, json::to_json(value)?.as_bytes())?;
    Ok(Written::new(path, What::Document { format: T::FORMAT }))
}

/// Refuses to write `output` over `input`. The writers refuse this
/// themselves; calling it first, for each input a command has, reports the
/// slip before the work is done.
///
/// Two names for one file are told by resolving both. Two hard links to one
/// file are not told apart from two files; no harm follows, because a file
/// is written beside its destination and renamed onto it, never written in
/// place.
pub fn keep_apart(input: &Path, output: &Path) -> Result<()> {
    // An output that does not exist yet cannot be an input.
    let same = match (std::fs::canonicalize(input), std::fs::canonicalize(output)) {
        (Ok(input), Ok(output)) => input == output,
        _ => false,
    };
    if same {
        Err(is_the_input(output))
    } else {
        Ok(())
    }
}

/// Reports the files a command wrote: one line each, or under `--json` an
/// object with a `wrote` list.
pub fn report(written: &[Written], context: &Context) -> Result<()> {
    if context.json {
        print_json(&serde_json::json!({ "wrote": written }))
    } else {
        for file in written {
            crate::context::print_text(&format!("{}\n", file.line()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::units::LineInterval;

    fn written(what: What) -> Written {
        Written {
            path: "out/file".to_owned(),
            what,
        }
    }

    #[test]
    fn each_kind_of_file_is_reported_in_one_line() {
        assert_eq!(
            written(What::Svg {
                size_mm: Size::new(100.0, 62.5),
                layers: 2,
                paths: 3
            })
            .line(),
            "wrote out/file: 100 x 62.5 mm, 2 layers, 3 paths"
        );
        assert_eq!(
            written(What::Svg {
                size_mm: Size::new(10.0, 10.0),
                layers: 1,
                paths: 1
            })
            .line(),
            "wrote out/file: 10 x 10 mm, 1 layer, 1 path"
        );
        assert_eq!(
            written(What::BurnPng {
                size_px: PixelSize::new(1250, 781),
                size_mm: Size::new(100.0, 62.48),
                lines_per_cm: 125.0,
                operation: Operation::DitherEngrave,
            })
            .line(),
            "wrote out/file: 1250 x 781 px, dithered engrave, 125 lines/cm, engraves at 100.00 x \
             62.48 mm"
        );
        assert_eq!(
            written(What::Picture {
                size_px: PixelSize::new(640, 480),
                layout: "8-bit RGB"
            })
            .line(),
            "wrote out/file: 640 x 480 px, 8-bit RGB"
        );
        assert_eq!(
            written(What::Document {
                format: "emberline.job"
            })
            .line(),
            "wrote out/file: emberline.job"
        );
    }

    #[test]
    fn a_written_file_serializes_with_its_kind() {
        let file = written(What::BurnPng {
            size_px: PixelSize::new(1250, 781),
            size_mm: Size::new(100.0, 62.48),
            lines_per_cm: 125.0,
            operation: Operation::DitherEngrave,
        });
        assert_eq!(
            serde_json::to_value(&file).unwrap(),
            serde_json::json!({
                "path": "out/file",
                "kind": "burn_png",
                "size_px": { "width": 1250, "height": 781 },
                "size_mm": { "width": 100.0, "height": 62.48 },
                "lines_per_cm": 125.0,
                "operation": "dither_engrave"
            })
        );
        assert_eq!(
            serde_json::to_value(written(What::Document {
                format: "emberline.job"
            }))
            .unwrap(),
            serde_json::json!({ "path": "out/file", "kind": "document", "format": "emberline.job" })
        );
    }

    #[test]
    fn the_lines_per_cm_reported_is_the_whole_number_offered() {
        let folder = std::env::temp_dir().join(format!("emberline-cli-io-{}", std::process::id()));
        let path = folder.join("burn.png");
        // 1/150 cm is not a round number of millimetres, and is still
        // reported as exactly 150.
        let raster = BurnRaster::dithered(
            ember_core::raster::Raster::new(4, 4, true).unwrap(),
            LineInterval::offered(150).unwrap(),
        );
        let result = write_burn(&path, &raster);
        let back = read_burn(&path);
        std::fs::remove_dir_all(&folder).unwrap();
        let What::BurnPng { lines_per_cm, .. } = result.unwrap().what else {
            panic!("a burn raster was written");
        };
        assert_eq!(lines_per_cm, 150.0);
        assert_eq!(back.unwrap(), raster);
    }

    #[test]
    fn an_output_may_not_be_the_input() {
        let folder =
            std::env::temp_dir().join(format!("emberline-cli-apart-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let input = folder.join("photo.jpg");
        std::fs::write(&input, b"x").unwrap();
        // The same file under another spelling of its path.
        let same = folder.join(".").join("photo.jpg");
        let results = (
            keep_apart(&input, &input),
            keep_apart(&input, &same),
            keep_apart(&input, &folder.join("out.png")),
            keep_apart(&folder.join("missing.jpg"), &folder.join("missing.jpg")),
        );
        std::fs::remove_dir_all(&folder).unwrap();
        for refused in [results.0, results.1] {
            let error = refused.unwrap_err();
            assert_eq!(error.kind(), ember_core::error::ErrorKind::Invalid);
            assert!(error.to_string().contains("is the input"), "{error}");
        }
        results.2.unwrap();
        // A file that is not there is reported when it is read, not here.
        results.3.unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("emberline-cli-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_folder_is_listed_by_kind_in_the_order_of_its_names() {
        let folder = scratch("listing");
        for name in [
            "b.json",
            "A.JSON",
            ".partial.json",
            "notes.txt",
            "c.json.png",
        ] {
            std::fs::write(folder.join(name), "{}").unwrap();
        }
        std::fs::create_dir_all(folder.join("inner.json")).unwrap();
        let listed = list_folder(&folder, "json");
        let of_a_file = list_folder(&folder.join("b.json"), "json");
        let missing = list_folder(&folder.join("missing"), "json");
        std::fs::remove_dir_all(&folder).unwrap();

        let names: Vec<String> = listed
            .unwrap()
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["A.JSON", "b.json"]);
        let error = of_a_file.unwrap_err();
        assert!(error.to_string().contains("not a folder"), "{error}");
        let error = missing.unwrap_err();
        assert_eq!(error.kind(), ember_core::error::ErrorKind::Io);
        assert!(error.to_string().contains("missing"), "{error}");
    }

    #[test]
    fn a_writer_refuses_to_replace_anything_that_was_read() {
        let folder = scratch("ledger");
        let list = folder.join("names.txt");
        std::fs::write(&list, "\u{feff}Ada\nGrace\n").unwrap();
        // Read as text, with its byte-order mark taken off.
        let text = read_text(&list);
        // No writer will now write there, under any spelling of the name.
        let picture = Picture::Gray8(ember_core::raster::Raster::new(2, 2, 0u8).unwrap());
        let refused = write_picture(&folder.join(".").join("names.txt"), &picture);
        let kept = std::fs::read_to_string(&list);
        let elsewhere = write_picture(&folder.join("out.png"), &picture);
        let onto_a_folder = write_picture(&folder, &picture);
        let so_far = written_so_far();
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(text.unwrap(), "Ada\nGrace\n");
        let error = refused.unwrap_err();
        assert_eq!(error.kind(), ember_core::error::ErrorKind::Invalid);
        assert!(error.to_string().contains("is the input"), "{error}");
        assert_eq!(kept.unwrap(), "\u{feff}Ada\nGrace\n");
        let written = elsewhere.unwrap();
        assert!(so_far.contains(&written.path), "{so_far:?}");
        assert!(!so_far.iter().any(|path| path.ends_with("names.txt")));
        let error = onto_a_folder.unwrap_err();
        assert!(error.to_string().contains("is a folder"), "{error}");
    }

    #[test]
    fn what_is_not_the_kind_of_file_asked_for_is_named_for_what_it_is() {
        let folder = scratch("kinds");
        let binary = folder.join("photo.json");
        std::fs::write(&binary, [0x89, b'P', b'N', b'G', 0xFF, 0xFE]).unwrap();
        let empty = folder.join("empty.json");
        std::fs::write(&empty, "  \n").unwrap();
        let prose = folder.join("notes.svg");
        std::fs::write(&prose, "not a drawing").unwrap();
        let results = (
            read_text(&folder).map(drop),
            read_document::<ember_core::job::Job>(&binary).map(drop),
            read_document::<ember_core::job::Job>(&empty).map(drop),
            read_export(&prose).map(drop),
            read_export(&empty).map(drop),
        );
        std::fs::remove_dir_all(&folder).unwrap();
        let message = |result: Result<()>| {
            let error = result.unwrap_err();
            assert_eq!(
                error.kind(),
                ember_core::error::ErrorKind::Format,
                "{error}"
            );
            error.to_string()
        };
        assert!(message(results.0).ends_with("it is a folder, not a file"));
        assert!(message(results.1).contains("it is not text"));
        assert!(message(results.2).ends_with("the file is empty"));
        assert!(message(results.3).ends_with("it is neither an SVG nor a PNG"));
        assert!(message(results.4).ends_with("the file is empty"));
    }
}
