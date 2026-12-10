//! `emberline-cli export`: check a file Emberline made, or write the
//! calibration files (brief section 4.7).
//!
//! Every subcommand that produces artwork writes its own files with the
//! writers of `ember-export`, through [`crate::io`]; `job export` writes a
//! whole job, job sheet and all, in one step. What this subcommand adds:
//!
//! - `export check` holds a file to the export contract of brief section 7
//!   and says what is in it; a job sheet is read back and its pages and
//!   text shown.
//! - `export calibration` writes the test files that settle, on the owner's
//!   own copy of Studio, what its documentation leaves open.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;

use ember_core::error::Result;
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::units::{LineInterval, Mm};
use ember_export::calibration;
use ember_export::svg::SvgLayer;

use crate::context::{Context, print_json};
use crate::io::{self, Export, Made};

/// The arguments of `export`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Check that a file is one xTool Studio should be given
    ///
    /// Reads an SVG or a PNG that Emberline wrote, holds it to the export
    /// contract (an SVG in millimetres with only paths; a PNG for the laser
    /// with its resolution recorded) and says what is in it. A job sheet
    /// (PDF) is read back, and its pages and text shown.
    Check {
        /// The file to check
        file: PathBuf,
    },
    /// Write the files that show how xTool Studio imports
    ///
    /// A square of known size as an SVG and as a PNG, and a swatch in each
    /// of the eight layer colours, to import into Studio once and compare
    /// with what it shows.
    Calibration {
        /// The folder to write the files into
        #[arg(short, long, value_name = "FOLDER")]
        output: PathBuf,

        /// The side of the squares, in millimetres, up to 1000
        #[arg(long, value_name = "MM", default_value_t = 100.0)]
        size_mm: f64,

        /// The line interval of the PNG: a whole number of lines per cm,
        /// from 10 to 300
        #[arg(long, value_name = "N", default_value_t = 125)]
        lines_per_cm: u32,
    },
}

/// What `export check` reports.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Checked {
    /// Vector artwork.
    Svg {
        file: String,
        size_mm: Size,
        layers: Vec<SvgLayer>,
    },
    /// A raster for the laser.
    BurnPng {
        file: String,
        size_px: PixelSize,
        operation: Operation,
        line_interval_mm: LineInterval,
        lines_per_cm: f64,
        /// Whether the interval is one Emberline offers.
        offered: bool,
        size_mm: Size,
    },
    /// A job sheet.
    JobSheet {
        file: String,
        pages: usize,
        thumbnail: bool,
        /// Its text, a piece at a time, in the order written.
        text: Vec<String>,
    },
}

impl Checked {
    /// The report as text for a person to read.
    fn text(&self) -> String {
        match self {
            Checked::Svg {
                file,
                size_mm,
                layers,
            } => {
                let mut text = format!("{file}: vector artwork for xTool Studio, {size_mm}\n");
                let width = layers
                    .iter()
                    .map(|layer| layer.name.chars().count())
                    .max()
                    .unwrap_or(0);
                for layer in layers {
                    let color = match layer.color_name {
                        Some(name) => format!("{name} ({})", layer.color),
                        None => layer.color.clone(),
                    };
                    let _ = writeln!(
                        text,
                        "  {:<width$}  {}, {} path{}, {color}",
                        layer.name,
                        layer.operation,
                        layer.paths,
                        if layer.paths == 1 { "" } else { "s" }
                    );
                }
                if layers.is_empty() {
                    text.push_str("  nothing is drawn in it\n");
                }
                text
            }
            Checked::JobSheet {
                file,
                pages,
                thumbnail,
                text,
            } => {
                let mut out = format!(
                    "{file}: a job sheet, {pages} page{}{}
",
                    if *pages == 1 { "" } else { "s" },
                    if *thumbnail { ", with a thumbnail" } else { "" }
                );
                for piece in text {
                    let _ = writeln!(out, "  {piece}");
                }
                out
            }
            Checked::BurnPng {
                file,
                size_px,
                operation,
                line_interval_mm,
                size_mm,
                ..
            } => {
                let depth = match operation {
                    Operation::DitherEngrave => "dithered, 1 bit a pixel",
                    _ => "power by pixel, 8 bits a pixel",
                };
                format!(
                    "{file}: a raster for xTool Studio, {size_px}, {depth}\n  Line interval  \
                     {line_interval_mm}\n  Engraves at    {size_mm:.2}\n"
                )
            }
        }
    }
}

/// Runs `export`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        Action::Check { file } => {
            let name = file.display().to_string();
            let checked = match io::read_made(file)? {
                Made::Sheet(info) => Checked::JobSheet {
                    file: name,
                    pages: info.pages,
                    thumbnail: info.thumbnail,
                    text: info.text,
                },
                Made::Export(Export::Art(_)) => {
                    let info = io::inspect_art(file)?;
                    Checked::Svg {
                        file: name,
                        size_mm: info.size_mm,
                        layers: info.layers,
                    }
                }
                Made::Export(Export::Burn(raster)) => {
                    let offered = raster.pitch.offered_lines_per_cm();
                    if offered.is_none() {
                        context.note(&format!(
                            "{name}: its interval of {} is not a whole number of lines per cm \
                             from 10 to 300, which is all {} offers; xTool Studio may resample \
                             it",
                            raster.pitch,
                            ember_core::APP_NAME
                        ));
                    }
                    Checked::BurnPng {
                        file: name,
                        size_px: raster.size(),
                        operation: raster.operation(),
                        line_interval_mm: raster.pitch,
                        lines_per_cm: offered
                            .map_or_else(|| raster.pitch.lines_per_cm(), f64::from),
                        offered: offered.is_some(),
                        size_mm: raster.physical_size(),
                    }
                }
            };
            if context.json {
                print_json(&checked)
            } else {
                crate::context::print_text(&checked.text());
                Ok(())
            }
        }
        Action::Calibration {
            output,
            size_mm,
            lines_per_cm,
        } => {
            // Twice the machine's bed, and a raster of that side at the
            // finest interval is still one that fits in memory.
            if *size_mm > MAX_SIZE_MM {
                return Err(ember_core::error::Error::invalid(
                    "arguments",
                    "size-mm",
                    format!("{size_mm} is more than the {MAX_SIZE_MM} mm that can be asked for"),
                ));
            }
            let side = Mm::new(*size_mm);
            let pitch = LineInterval::offered(*lines_per_cm)?;
            // Everything is made before anything is written, so that a bad
            // argument leaves no files behind.
            let square = calibration::square(side)?;
            let filled = calibration::layer_swatches(Operation::FillEngrave)?;
            let scored = calibration::layer_swatches(Operation::Score)?;
            let raster = calibration::raster_square(side, pitch)?;

            let names = Names::new(*size_mm);
            let written = [
                io::write_art(&output.join(&names.square_svg), &square)?,
                io::write_art(&output.join(FILLED), &filled)?,
                io::write_art(&output.join(SCORED), &scored)?,
                io::write_burn(&output.join(&names.square_png), &raster)?,
            ];
            io::report(&written, context)?;
            if !context.json {
                crate::context::print_text(&what_to_look_for(
                    &names,
                    *size_mm,
                    raster.physical_size(),
                ));
            }
            Ok(())
        }
    }
}

/// The largest square `export calibration` makes, in millimetres.
const MAX_SIZE_MM: f64 = 1000.0;

const FILLED: &str = "layers-filled.svg";
const SCORED: &str = "layers-scored.svg";

/// The names of the two files whose names carry the size.
struct Names {
    square_svg: String,
    square_png: String,
}

impl Names {
    fn new(size_mm: f64) -> Self {
        Self {
            square_svg: format!("square-{size_mm}mm.svg"),
            square_png: format!("square-{size_mm}mm.png"),
        }
    }
}

/// What to do with the calibration files, for the person who has Studio in
/// front of them. The two settings named are xTool's own labels
/// (`docs/xtool-facts.md` has where each was read).
///
/// `raster` is the size the PNG engraves at, which is the size asked for
/// snapped to whole lines: that, and not the size asked for, is what the
/// PNG should measure.
fn what_to_look_for(names: &Names, size_mm: f64, raster: Size) -> String {
    let Names {
        square_svg,
        square_png,
    } = names;
    let hundredths = |mm: Mm| (mm.get() * 100.0).round() / 100.0;
    let (raster_width, raster_height) = (hundredths(raster.width), hundredths(raster.height));
    format!(
        "\n\
         Import each file into xTool Studio and compare:\n\
         \x20 {square_svg}\n\
         \x20     should measure {size_mm} x {size_mm} mm, with its corner mark at the top left.\n\
         \x20     If its size is wrong, change \"DPI value for SVG import\" under Import\n\
         \x20     Setting and import it again.\n\
         \x20 {FILLED}, {SCORED}\n\
         \x20     eight squares, black first. Each should be on a layer of its own. Engraved\n\
         \x20     as a fill, the black one should keep the hole in its middle.\n\
         \x20 {square_png}\n\
         \x20     should measure {raster_width} x {raster_height} mm. Its three fine patches\n\
         \x20     are lines and dots one pixel wide: engraved pixel for pixel (bitmap mode\n\
         \x20     \"Passthrough\") they come out even; resampled, they show bands.\n\
         Write down what you find in docs/xtool-facts.md, which lists each as open.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checked_svg_lists_its_layers() {
        let checked = Checked::Svg {
            file: "name.svg".to_owned(),
            size_mm: Size::new(100.0, 62.5),
            layers: vec![
                SvgLayer {
                    name: "Name".to_owned(),
                    operation: Operation::FillEngrave,
                    color: "#000000".to_owned(),
                    color_name: Some("black"),
                    paths: 2,
                },
                SvgLayer {
                    name: "Outline".to_owned(),
                    operation: Operation::Score,
                    color: "#12AB34".to_owned(),
                    color_name: None,
                    paths: 1,
                },
            ],
        };
        let expected = "\
name.svg: vector artwork for xTool Studio, 100 x 62.5 mm
  Name     filled engrave, 2 paths, black (#000000)
  Outline  score, 1 path, #12AB34
";
        assert_eq!(checked.text(), expected);

        let blank = Checked::Svg {
            file: "blank.svg".to_owned(),
            size_mm: Size::new(10.0, 10.0),
            layers: Vec::new(),
        };
        assert_eq!(
            blank.text(),
            "blank.svg: vector artwork for xTool Studio, 10 x 10 mm\n  nothing is drawn in it\n"
        );
    }

    #[test]
    fn a_checked_raster_gives_its_grid_interval_and_size() {
        let pitch = LineInterval::offered(125).unwrap();
        let checked = Checked::BurnPng {
            file: "photo.png".to_owned(),
            size_px: PixelSize::new(1250, 781),
            operation: Operation::DitherEngrave,
            line_interval_mm: pitch,
            lines_per_cm: 125.0,
            offered: true,
            size_mm: Size::new(100.0, 62.48),
        };
        let expected = "\
photo.png: a raster for xTool Studio, 1250 x 781 px, dithered, 1 bit a pixel
  Line interval  0.08 mm (125 lines/cm)
  Engraves at    100.00 x 62.48 mm
";
        assert_eq!(checked.text(), expected);
        assert_eq!(
            serde_json::to_value(&checked).unwrap(),
            serde_json::json!({
                "kind": "burn_png",
                "file": "photo.png",
                "size_px": { "width": 1250, "height": 781 },
                "operation": "dither_engrave",
                "line_interval_mm": 0.08,
                "lines_per_cm": 125.0,
                "offered": true,
                "size_mm": { "width": 100.0, "height": 62.48 }
            })
        );
    }

    #[test]
    fn the_calibration_guidance_names_every_file() {
        let names = Names::new(100.0);
        assert_eq!(names.square_svg, "square-100mm.svg");
        assert_eq!(names.square_png, "square-100mm.png");
        let text = what_to_look_for(&names, 100.0, Size::new(100.0, 100.0));
        // A size that is not a whole number of lines: the PNG is the size
        // of its grid, and that is the size to measure it against.
        let odd = what_to_look_for(
            &Names::new(33.3),
            33.3,
            Size::new(33.36, 33.360_000_000_000_01),
        );
        assert!(odd.contains("should measure 33.3 x 33.3 mm"), "{odd}");
        assert!(odd.contains("should measure 33.36 x 33.36 mm"), "{odd}");
        for name in ["square-100mm.svg", FILLED, SCORED, "square-100mm.png"] {
            assert!(text.contains(name), "{name} is not mentioned in:\n{text}");
        }
        assert!(text.contains("should measure 100 x 100 mm"), "{text}");
        // It fits a terminal.
        assert!(
            text.lines().all(|line| line.chars().count() <= 84),
            "{text}"
        );
        // A size that is not a whole number keeps its fraction in the names.
        assert_eq!(Names::new(62.5).square_svg, "square-62.5mm.svg");
    }
}
