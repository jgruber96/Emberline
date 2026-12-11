//! Files and pictures as the interface receives them: pictures as PNG in
//! base64, files written as the command line's file layer reports them,
//! and the system's own dialogs.
//!
//! Every file is written through `ember-export`, whole or not at all
//! (decisions 19 and 23); none is written over a picture that is open, and
//! none over a file that is there unless the owner said it may be.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use ember_core::error::{Error, Result};
use ember_core::geometry::{PixelSize, Size};
use ember_core::job::Operation;
use ember_core::json::{Document, to_json};
use ember_core::raster::{BurnRaster, Picture};
use ember_core::vector::VectorArt;
use ember_export::sheet::JobSheet;
use ember_export::{png, sheet, svg};

use crate::kept::AppState;

/// A picture for the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PictureValue {
    /// Its size.
    pub size_px: PixelSize,
    /// The PNG, in base64.
    pub png: String,
}

/// A picture as the interface takes it.
pub fn picture_value(picture: &Picture) -> Result<PictureValue> {
    Ok(PictureValue {
        size_px: picture.size(),
        png: base64(&png::write_picture(picture)?),
    })
}

/// `bytes` in base64 (RFC 4648, with padding).
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                text.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// One file that was written, as the command line's file layer reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Written {
    /// Where it was written.
    pub path: String,
    /// What it is.
    #[serde(flatten)]
    pub what: What,
}

/// What a written file is.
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
    /// A job sheet.
    JobSheet {
        /// How many pages it has.
        pages: usize,
    },
    /// A JSON document.
    Document {
        /// The kind of document.
        format: &'static str,
    },
}

/// Something to write, made before anything is written.
pub enum ToWrite<'a> {
    /// An SVG.
    Art(&'a VectorArt),
    /// A PNG for the laser.
    Burn(&'a BurnRaster),
    /// A job sheet.
    Sheet(&'a JobSheet),
    /// A JSON document: its text and its kind.
    Document(String, &'static str),
}

impl ToWrite<'_> {
    /// A document, as it is written.
    pub fn document<T: Document>(value: &T) -> Result<ToWrite<'static>> {
        Ok(ToWrite::Document(to_json(value)?, T::FORMAT))
    }
}

/// Whether `a` and `b` name the same file, as far as can be told.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Refuses, before anything is written, a file that is an open picture's,
/// or one that is there when it may not be replaced.
pub fn check_free(state: &AppState, paths: &[PathBuf], replace: bool) -> Result<()> {
    let open = state.pictures();
    for path in paths {
        if open.iter().any(|picture| same_file(&picture.path, path)) {
            return Err(Error::io(
                path,
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "it is a picture that is open, and is never written over",
                ),
            ));
        }
        if !replace && path.exists() {
            return Err(Error::io(
                path,
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "the file is already there, and was not replaced",
                ),
            ));
        }
    }
    Ok(())
}

/// Writes one file whole, and says what it is.
pub fn write(path: &Path, what: &ToWrite<'_>) -> Result<Written> {
    let what = match what {
        ToWrite::Art(art) => {
            let text = svg::write(art)?;
            // What is reported is what the file holds.
            let info = svg::inspect(&text)?;
            ember_export::save(path, text.as_bytes())?;
            What::Svg {
                size_mm: info.size_mm,
                layers: info.layers.len(),
                paths: info.layers.iter().map(|layer| layer.paths).sum(),
            }
        }
        ToWrite::Burn(raster) => {
            png::write_burn_file(path, raster)?;
            What::BurnPng {
                size_px: raster.size(),
                size_mm: raster.physical_size(),
                lines_per_cm: raster
                    .pitch
                    .offered_lines_per_cm()
                    .map_or_else(|| raster.pitch.lines_per_cm(), f64::from),
                operation: raster.operation(),
            }
        }
        ToWrite::Sheet(job_sheet) => {
            let bytes = sheet::write(job_sheet)?;
            let pages = sheet::inspect(&bytes)?.pages;
            ember_export::save(path, &bytes)?;
            What::JobSheet { pages }
        }
        ToWrite::Document(text, format) => {
            ember_export::save(path, text.as_bytes())?;
            What::Document { format }
        }
    };
    Ok(Written {
        path: path.display().to_string(),
        what,
    })
}

/// Writes every file into `folder`, after checking that none is in the way.
/// If one fails, the error says which were written before it.
pub fn write_all(
    state: &AppState,
    folder: &Path,
    files: &[(String, ToWrite<'_>)],
    replace: bool,
) -> Result<Vec<Written>> {
    let paths: Vec<PathBuf> = files.iter().map(|(name, _)| folder.join(name)).collect();
    check_free(state, &paths, replace)?;
    let mut wrote = Vec::new();
    for (path, (_, what)) in paths.iter().zip(files) {
        match write(path, what) {
            Ok(written) => wrote.push(written),
            Err(error) if wrote.is_empty() => return Err(error),
            Err(error) => {
                let done: Vec<&str> = wrote.iter().map(|w| w.path.as_str()).collect();
                return Err(Error::other(
                    "export",
                    format!("{error}; these were written before it: {}", done.join(", ")),
                ));
            }
        }
    }
    Ok(wrote)
}

/// Today's date, as `2026-12-10`, from the computer's clock (UTC).
pub fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    date_of_day(seconds / 86_400)
}

/// The date of the `days`th day after 1970-01-01, by the civil-calendar
/// algorithm of H. Hinnant, "chrono-Compatible Low-Level Date Algorithms".
fn date_of_day(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// The kind of file a dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// A PNG, a JPEG or a HEIC.
    Picture,
    /// A plain text file.
    Names,
}

/// Opens the system's dialog for one file, and waits for the owner.
pub async fn choose_file(app: AppHandle, wanted: Wanted) -> Result<Option<String>> {
    let dialog = app.dialog().file();
    let dialog = match wanted {
        Wanted::Picture => dialog.add_filter(
            "PNG, JPEG or HEIC pictures",
            &["png", "jpg", "jpeg", "heic", "heif"],
        ),
        Wanted::Names => dialog.add_filter("Plain text, a name to a line", &["txt", "csv"]),
    };
    let chosen = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file())
        .await
        .map_err(|error| Error::other("dialog", error.to_string()))?;
    chosen.map(path_of).transpose()
}

/// Opens the system's dialog for a folder, at `start` if it is given.
pub async fn choose_folder(app: AppHandle, start: Option<String>) -> Result<Option<String>> {
    let mut dialog = app.dialog().file();
    if let Some(start) = start.filter(|start| Path::new(start).is_dir()) {
        dialog = dialog.set_directory(start);
    }
    let chosen = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(|error| Error::other("dialog", error.to_string()))?;
    chosen.map(path_of).transpose()
}

/// A chosen path as text.
fn path_of(chosen: tauri_plugin_dialog::FilePath) -> Result<String> {
    chosen
        .into_path()
        .map(|path| path.display().to_string())
        .map_err(|error| Error::other("dialog", error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_rfc_4648() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe, 0x00]), "//4A");
    }

    #[test]
    fn days_are_dated_by_the_civil_calendar() {
        assert_eq!(date_of_day(0), "1970-01-01");
        assert_eq!(date_of_day(59), "1970-03-01");
        assert_eq!(date_of_day(11_016), "2000-02-29");
        assert_eq!(date_of_day(20_797), "2026-12-10");
        assert_eq!(today().len(), 10);
    }
}
