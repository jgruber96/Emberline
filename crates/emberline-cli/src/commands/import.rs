//! `emberline-cli import`: read a picture file and say what it is.
//!
//! This is the reader crate from the command line: what Emberline makes of
//! a photo, a drawing or a logo before any workstream touches it. With
//! `--output` it also writes the picture out as a PNG, upright, the way
//! every other subcommand will see it.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::Serialize;

use ember_core::error::Result;
use ember_core::geometry::PixelSize;
use ember_import::{ColorProfile, ImageFormat, Orientation};

use crate::context::{Context, print_json};
use crate::io::{self, Written};

/// The arguments of `import`.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// The picture to read: a PNG, a JPEG or a HEIC, whatever its name says
    file: PathBuf,

    /// Also write the picture as a PNG, upright, as Emberline sees it
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,
}

/// What `import` reports about a picture.
#[derive(Debug, Serialize)]
struct Report {
    file: String,
    format: ImageFormat,
    size_px: PixelSize,
    megapixels: f64,
    /// The layout in words, such as `8-bit RGB`.
    layout: &'static str,
    bit_depth: u8,
    color: bool,
    alpha: bool,
    /// Whether the picture has an alpha channel that is opaque everywhere.
    opaque: bool,
    /// What was done to the stored picture to stand it upright.
    orientation: Orientation,
    color_profile: ColorProfile,
    /// The file written with `--output`, if any.
    wrote: Vec<Written>,
}

impl Report {
    /// The report as text for a person to read.
    fn text(&self) -> String {
        const LABEL: usize = 16;
        let mut text = format!(
            "{}: {}, {} ({:.1} megapixels), {}\n",
            self.file,
            self.format.label(),
            self.size_px,
            self.megapixels,
            self.layout
        );
        let mut line = |label: &str, value: &str| {
            let _ = writeln!(text, "  {label:<LABEL$}{value}");
        };
        if self.alpha {
            line(
                "Transparency",
                if self.opaque {
                    "has an alpha channel, opaque everywhere"
                } else {
                    "partly transparent"
                },
            );
        }
        line(
            "Orientation",
            &match self.orientation {
                Orientation::Upright => "stored upright".to_owned(),
                // A HEIC says how to turn its picture in properties of its
                // own, not in the Exif tag that a JPEG uses.
                turned if self.format == ImageFormat::Heic => {
                    format!("{}, as the file asks", turned.label())
                }
                turned => format!("{}, as the file's orientation tag asks", turned.label()),
            },
        );
        line(
            "Colour profile",
            &match &self.color_profile {
                ColorProfile::None => "none declared; read as sRGB".to_owned(),
                ColorProfile::Srgb => "sRGB".to_owned(),
                ColorProfile::Other { name } => format!("{name}; read as sRGB, not converted"),
            },
        );
        for file in &self.wrote {
            let _ = writeln!(text, "{}", file.line());
        }
        text
    }
}

/// Runs `import`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    if let Some(output) = &args.output {
        io::keep_apart(&args.file, output)?;
    }
    let image = io::read_picture(&args.file, context)?;
    let size = image.picture.size();
    let mut report = Report {
        file: args.file.display().to_string(),
        format: image.info.format,
        size_px: size,
        megapixels: size.pixel_count() as f64 / 1e6,
        layout: image.picture.label(),
        bit_depth: image.picture.bit_depth(),
        color: image.picture.is_color(),
        alpha: image.picture.has_alpha(),
        opaque: image.picture.is_opaque(),
        orientation: image.info.orientation,
        color_profile: image.info.color_profile,
        wrote: Vec::new(),
    };
    if let Some(output) = &args.output {
        report
            .wrote
            .push(io::write_picture(output, &image.picture)?);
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
            file: "photo.jpg".to_owned(),
            format: ImageFormat::Jpeg,
            size_px: PixelSize::new(3000, 4000),
            megapixels: 12.0,
            layout: "8-bit RGB",
            bit_depth: 8,
            color: true,
            alpha: false,
            opaque: true,
            orientation: Orientation::QuarterTurnRight,
            color_profile: ColorProfile::Other {
                name: "Display P3".to_owned(),
            },
            wrote: Vec::new(),
        }
    }

    #[test]
    fn a_phone_photo_reads_as_a_plain_summary() {
        let expected = "\
photo.jpg: JPEG, 3000 x 4000 px (12.0 megapixels), 8-bit RGB
  Orientation     turned a quarter turn clockwise, as the file's orientation tag asks
  Colour profile  Display P3; read as sRGB, not converted
";
        assert_eq!(report().text(), expected);
    }

    #[test]
    fn a_plain_png_with_transparency_and_a_written_copy() {
        let report = Report {
            file: "logo.png".to_owned(),
            format: ImageFormat::Png,
            size_px: PixelSize::new(640, 480),
            megapixels: 0.3072,
            layout: "8-bit RGB with alpha",
            alpha: true,
            opaque: false,
            orientation: Orientation::Upright,
            color_profile: ColorProfile::None,
            wrote: vec![Written {
                path: "copy.png".to_owned(),
                what: What::Picture {
                    size_px: PixelSize::new(640, 480),
                    layout: "8-bit RGB with alpha",
                },
            }],
            ..report()
        };
        let expected = "\
logo.png: PNG, 640 x 480 px (0.3 megapixels), 8-bit RGB with alpha
  Transparency    partly transparent
  Orientation     stored upright
  Colour profile  none declared; read as sRGB
wrote copy.png: 640 x 480 px, 8-bit RGB with alpha
";
        assert_eq!(report.text(), expected);

        let opaque = Report {
            opaque: true,
            color_profile: ColorProfile::Srgb,
            ..report
        };
        let text = opaque.text();
        assert!(
            text.contains("  Transparency    has an alpha channel, opaque everywhere\n"),
            "{text}"
        );
        assert!(text.contains("  Colour profile  sRGB\n"), "{text}");
    }

    #[test]
    fn the_report_serializes_for_scripts() {
        assert_eq!(
            serde_json::to_value(report()).unwrap(),
            serde_json::json!({
                "file": "photo.jpg",
                "format": "jpeg",
                "size_px": { "width": 3000, "height": 4000 },
                "megapixels": 12.0,
                "layout": "8-bit RGB",
                "bit_depth": 8,
                "color": true,
                "alpha": false,
                "opaque": true,
                "orientation": "quarter_turn_right",
                "color_profile": { "profile": "other", "name": "Display P3" },
                "wrote": []
            })
        );
    }
}
