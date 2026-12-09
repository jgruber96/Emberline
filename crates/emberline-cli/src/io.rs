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
//! | a photo, drawing or logo (PNG, JPEG) | [`read_picture`] | `ember-import` |
//! | vector artwork that Emberline wrote (SVG) | [`read_art`] | `ember-export` |
//! | a raster for the laser that Emberline wrote (PNG) | [`read_burn`] | `ember-export` |
//! | either of those two, whichever the file is | [`read_export`] | `ember-export` |
//! | a job, a profile, or any other document (JSON) | [`read_document`] | `ember-core` |
//!
//! | To write | Call |
//! |---|---|
//! | vector artwork, as SVG | [`write_art`] |
//! | a raster for the laser, as PNG | [`write_burn`] |
//! | a preview or any other picture, as PNG | [`write_picture`] |
//! | a document, as JSON | [`write_document`] |
//!
//! Each writer returns a [`Written`]; a command collects them and hands them
//! to [`report`], which prints one line a file, or JSON under `--json`. A
//! command that reads one file and writes another calls [`keep_apart`]
//! first, so that a slip of the keyboard cannot write the output over the
//! input.
//!
//! If something is missing here, it is missing for every subcommand: say so
//! instead of working round it (`CLAUDE.md`, "Working in parallel").

use std::path::Path;

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::json::{self, Document};
use ember_core::raster::{BurnRaster, Picture};
use ember_core::vector::VectorArt;
use ember_export::{png, svg};
use ember_import::Image;

use crate::context::{Context, print_json};

/// Reads a photo, a drawing or a logo: a PNG or a JPEG, whatever its name
/// says. The picture comes back upright. If the person should know
/// something about the file (its colour profile is not sRGB), they are told
/// on standard error.
pub fn read_picture(path: &Path, context: &Context) -> Result<Image> {
    let image = ember_import::read(path)?;
    if let Some(warning) = image.info.color_profile.warning() {
        context.note(&format!("{}: {warning}", path.display()));
    }
    Ok(image)
}

/// Reads vector artwork from an SVG file that Emberline wrote.
pub fn read_art(path: &Path) -> Result<VectorArt> {
    svg::read_file(path)
}

/// Reads a raster for the laser from a PNG file that Emberline wrote.
pub fn read_burn(path: &Path) -> Result<BurnRaster> {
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
/// kinds it is: a file that begins as a PNG does is read as a raster for
/// the laser, and anything else as an SVG. This is what "the actual output
/// file" of brief section 4.5 is read with.
pub fn read_export(path: &Path) -> Result<Export> {
    if begins_as_png(path)? {
        read_burn(path).map(Export::Burn)
    } else {
        read_art(path).map(Export::Art)
    }
}

/// What is in an SVG file that Emberline wrote: its size, and its layers
/// with their colours.
pub fn inspect_art(path: &Path) -> Result<svg::SvgInfo> {
    svg::inspect_file(path)
}

/// Whether the file at `path` begins with the eight bytes every PNG begins
/// with.
fn begins_as_png(path: &Path) -> Result<bool> {
    use std::io::Read;
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let failed = |error| Error::io(path, error);
    let mut file = std::fs::File::open(path).map_err(failed)?;
    let mut start = [0u8; 8];
    let mut filled = 0;
    while filled < start.len() {
        match file.read(&mut start[filled..]).map_err(failed)? {
            0 => break,
            count => filled += count,
        }
    }
    Ok(start[..filled] == SIGNATURE[..])
}

/// Reads a document: a job, a machine profile, or any other type that is
/// stored as JSON.
pub fn read_document<T: Document>(path: &Path) -> Result<T> {
    json::read_file(path)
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
    /// A JSON document.
    Document {
        /// The kind of document, such as `emberline.job`.
        format: &'static str,
    },
}

impl Written {
    fn new(path: &Path, what: What) -> Self {
        Self {
            path: path.display().to_string(),
            what,
        }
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
    png::write_picture_file(path, picture)?;
    Ok(Written::new(
        path,
        What::Picture {
            size_px: picture.size(),
            layout: picture.label(),
        },
    ))
}

/// Writes a document as JSON, in the wrapper every Emberline file has.
pub fn write_document<T: Document>(path: &Path, value: &T) -> Result<Written> {
    ember_export::save(path, json::to_json(value)?.as_bytes())?;
    Ok(Written::new(path, What::Document { format: T::FORMAT }))
}

/// Refuses to write `output` over `input`. Call it before doing the work,
/// for each input a command has.
pub fn keep_apart(input: &Path, output: &Path) -> Result<()> {
    // Two names for one file compare equal once both are resolved; an
    // output that does not exist yet cannot be an input.
    let same = match (std::fs::canonicalize(input), std::fs::canonicalize(output)) {
        (Ok(input), Ok(output)) => input == output,
        _ => false,
    };
    if same {
        Err(Error::invalid(
            "arguments",
            "output",
            format!(
                "{} is the input; writing the result there would replace it",
                output.display()
            ),
        ))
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
            println!("{}", file.line());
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
}
