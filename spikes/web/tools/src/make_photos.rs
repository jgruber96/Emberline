//! Writes the spike's test photos with `ember-fixtures`: the synthetic photo
//! at 12 and 45 megapixels, each as PNG, JPEG and HEIC.
//!
//! `cargo run --release -p tools --bin make-photos -- <folder>`
//!
//! The scene is `ember_fixtures::ramps::synthetic_photo`, given a warm tint
//! so that the files are colour photos as a camera writes them. 12 MP is an
//! iPhone's 4032 x 3024; 45 MP is 8192 x 5464, the brief's largest camera
//! file and the size of decision 18's budget. The JPEGs are quality 90 with
//! colour halved both ways, as a camera or phone writes them. The 12 MP HEIC
//! is laid out as an iPhone held upright saves one (tiles of 512, stored on
//! its side, Display P3, Exif, thumbnail, depth and gain maps); the 45 MP one
//! is plain tiles. Their pictures are in HEVC's PCM mode, which is all the
//! fixtures write: the decoding a camera's file needs is not in them.

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::PathBuf;
use std::process::ExitCode;

use ember_core::raster::RgbImage;
use ember_fixtures::Pixels;
use ember_fixtures::{heic, jpeg, png_io, ramps};

fn tinted(width: u32, height: u32, seed: u64) -> ember_core::Result<Pixels> {
    let grey = ramps::synthetic_photo(width, height, seed)?;
    let rgb = RgbImage::from_fn(width, height, |x, y| {
        let g = u32::from(grey.as_slice()[(y as usize) * (width as usize) + x as usize]);
        // Integer arithmetic only, so every platform makes the same bytes.
        let red = (g * 106 / 100 + 4).min(255) as u8;
        let blue = (g * 86 / 100) as u8;
        [red, g as u8, blue]
    })?;
    Ok(Pixels::Rgb(rgb))
}

fn run() -> ember_core::Result<()> {
    let folder = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "photos".to_owned()),
    );
    std::fs::create_dir_all(&folder).map_err(|e| ember_core::Error::io(&folder, e))?;
    for (name, width, height) in [("photo-12mp", 4032, 3024), ("photo-45mp", 8192, 5464)] {
        let pixels = tinted(width, height, 2026)?;
        let heic_options = if width == 4032 {
            heic::Options {
                tile_size: Some(512),
                ..heic::Options::iphone()
            }
        } else {
            heic::Options {
                tile_size: Some(512),
                ..heic::Options::default()
            }
        };
        let files = [
            ("png", png_io::encode(&pixels)?),
            ("jpg", jpeg::encode(&pixels, &jpeg::Options::default())?),
            ("heic", heic::encode(&pixels, &heic_options)?),
        ];
        for (extension, bytes) in files {
            let path = folder.join(format!("{name}.{extension}"));
            std::fs::write(&path, &bytes).map_err(|e| ember_core::Error::io(&path, e))?;
            println!("{}  {:.1} MB", path.display(), bytes.len() as f64 / 1e6);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
