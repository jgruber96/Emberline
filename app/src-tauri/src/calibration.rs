//! Calibration: the cards, read back, and the one import check, through
//! `ember_job::calibration`.

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use ember_core::error::{Error, Result};
use ember_core::job::Operation;
use ember_job::calibration::{
    self, CardContent, CardFile, CardInfo, CardSetup, FoundCard, ImportCheck, ReadBack,
};
use ember_job::draft::Point;
use ember_job::render::{self, View};

use crate::files::{self, PictureValue, ToWrite, Written};
use crate::job::ExportReport;
use crate::kept::{AppState, OpenPicture};

/// Every card, as the app offers them.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_cards(state: State<'_, AppState>) -> Result<Vec<CardInfo>> {
    calibration::cards(&state.kept().profile)
}

/// A preview, as the interface takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardPreview {
    picture: PictureValue,
    notes: Vec<String>,
}

/// A part of a card, as it goes to the laser.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_card_preview(
    state: State<'_, AppState>,
    setup: CardSetup,
    view: View,
) -> Result<CardPreview> {
    let profile = state.kept().profile.clone();
    let drawn = calibration::preview(&setup, &profile, &view, &|| false)?;
    Ok(CardPreview {
        picture: files::picture_value(&drawn.picture)?,
        notes: drawn.notes,
    })
}

/// A card's files, ready to write.
fn to_write(files: &[CardFile]) -> Result<Vec<(String, ToWrite<'_>)>> {
    files
        .iter()
        .map(|file| {
            let what = match &file.content {
                CardContent::Art(art) => ToWrite::Art(art),
                CardContent::Burn(raster) => ToWrite::Burn(raster),
                CardContent::Ticket(ticket) => ToWrite::document(ticket.as_ref())?,
            };
            Ok((file.name.clone(), what))
        })
        .collect()
}

/// Writes a card into `folder`: a file for each operation it is made for.
pub fn export_card(
    state: &AppState,
    setup: &CardSetup,
    folder: &Path,
    replace: bool,
) -> Result<ExportReport> {
    let profile = state.kept().profile.clone();
    let made = calibration::files(setup, &profile)?;
    let wrote = files::write_all(state, folder, &to_write(&made.files)?, replace)?;
    Ok(ExportReport {
        wrote,
        next: made.next,
    })
}

/// Writes a card: a file for each operation it is made for.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_card_export(
    state: State<'_, AppState>,
    setup: CardSetup,
    folder: String,
    replace: bool,
) -> Result<ExportReport> {
    export_card(&state, &setup, Path::new(&folder), replace)
}

/// An opened photo, by its id.
fn photo(state: &AppState, picture: &str) -> Result<Arc<OpenPicture>> {
    state.picture(picture).ok_or_else(|| {
        Error::invalid(
            "picture",
            "picture",
            format!("{picture} is not an open picture"),
        )
    })
}

/// A part of an opened photo, as it is, to place a card's corners on.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_photo_view(
    state: State<'_, AppState>,
    picture: String,
    view: View,
) -> Result<CardPreview> {
    let open = photo(&state, &picture)?;
    let drawn = render::picture(&open.opened.picture, &view)?;
    Ok(CardPreview {
        picture: files::picture_value(&drawn.picture)?,
        notes: drawn.notes,
    })
}

/// Where a burned grey ramp is in a photo of it, if it can be found.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_find_card(
    state: State<'_, AppState>,
    setup: CardSetup,
    operation: Operation,
    picture: String,
) -> Result<Option<FoundCard>> {
    let open = photo(&state, &picture)?;
    let profile = state.kept().profile.clone();
    calibration::find_card(&setup, operation, &open.opened.picture, &profile)
}

/// Reads a burned grey ramp from a photo of it: within `corners`, in the
/// photo's pixels, or with none from a photo cropped to the card.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_read_photo(
    state: State<'_, AppState>,
    setup: CardSetup,
    operation: Operation,
    picture: String,
    corners: Option<[Point; 4]>,
) -> Result<ReadBack> {
    let open = photo(&state, &picture)?;
    let profile = state.kept().profile.clone();
    calibration::read_photo(&setup, operation, &open.opened.picture, corners, &profile)
}

/// Reads a burned grey ramp by eye, from two patches.
#[tauri::command(rename_all = "snake_case")]
pub fn calibration_read_steps(
    state: State<'_, AppState>,
    setup: CardSetup,
    operation: Operation,
    first_visible: usize,
    last_distinct: usize,
) -> Result<ReadBack> {
    let profile = state.kept().profile.clone();
    calibration::read_steps(&setup, operation, first_visible, last_distinct, &profile)
}

/// What to look for after importing each calibration file.
#[tauri::command(rename_all = "snake_case")]
pub fn import_checks() -> Result<Vec<ImportCheck>> {
    calibration::import_files(
        calibration::IMPORT_SQUARE_MM,
        calibration::IMPORT_LINES_PER_CM,
    )
    .map(|(_, checks)| checks)
}

/// What the import check wrote, and what to look for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportFiles {
    wrote: Vec<Written>,
    checks: Vec<ImportCheck>,
}

/// Writes the files of the import check into `folder`.
pub fn export_import_files(state: &AppState, folder: &Path, replace: bool) -> Result<ImportFiles> {
    let (made, checks) = calibration::import_files(
        calibration::IMPORT_SQUARE_MM,
        calibration::IMPORT_LINES_PER_CM,
    )?;
    let wrote = files::write_all(state, folder, &to_write(&made)?, replace)?;
    Ok(ImportFiles { wrote, checks })
}

/// Writes the files of the first-run checklist's import check.
#[tauri::command(rename_all = "snake_case")]
pub fn import_files_export(
    state: State<'_, AppState>,
    folder: String,
    replace: bool,
) -> Result<ImportFiles> {
    export_import_files(&state, Path::new(&folder), replace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::id::ModuleId;
    use ember_core::material::Material;
    use ember_job::calibration::CardKind;

    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir()
            .join("emberline-app-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn wood() -> Material {
        Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "wood")
            .unwrap()
    }

    #[test]
    fn a_card_is_written_a_file_for_each_operation_and_not_written_over_unasked() {
        let folder = scratch("calibration-card");
        let state = AppState::load(folder.join("data"), &folder.join("logbook"));
        let module = ModuleId::new(state.kept().profile.modules[0].id.to_string()).unwrap();
        let setup = CardSetup {
            card: CardKind::GreyRamp,
            material: wood(),
            module,
            lines_per_cm: Some(100),
        };
        let out = folder.join("cards");
        let report = export_card(&state, &setup, &out, false).unwrap();
        // A ramp for each of its two operations, with the ticket that reads
        // it back.
        let names: Vec<String> = report
            .wrote
            .iter()
            .map(|written| {
                Path::new(&written.path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(
            names.iter().filter(|name| name.ends_with(".png")).count() >= 2,
            "{names:?}"
        );
        for written in &report.wrote {
            assert!(Path::new(&written.path).is_file(), "{}", written.path);
        }
        assert!(!report.next.is_empty());

        let error = export_card(&state, &setup, &out, false).unwrap_err();
        assert!(matches!(error, Error::Io { .. }), "{error}");
        assert!(export_card(&state, &setup, &out, true).is_ok());

        // Read back by eye, it gives a curve.
        let read = calibration::read_steps(
            &setup,
            Operation::DitherEngrave,
            2,
            18,
            &state.kept().profile,
        )
        .unwrap();
        assert_eq!(read.operation, Operation::DitherEngrave);
        assert!(!read.steps.is_empty());
        assert!(read.dot_gain.is_finite());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_import_check_writes_its_files_and_says_what_to_look_for() {
        let folder = scratch("import-files");
        let state = AppState::load(folder.join("data"), &folder.join("logbook"));
        let written = export_import_files(&state, &folder.join("import"), false).unwrap();
        // The square as SVG and PNG, and the layer colours filled and scored.
        assert_eq!(written.wrote.len(), 4);
        assert!(!written.checks.is_empty());
        for check in &written.checks {
            assert!(!check.file.is_empty() && !check.look_for.is_empty());
        }
        // The square is the first-burn check, and is not written over unasked.
        assert!(export_import_files(&state, &folder.join("import"), false).is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
