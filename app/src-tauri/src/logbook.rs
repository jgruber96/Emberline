//! The logbook: `ember_sim::logbook`'s entries, kept as files in the folder
//! the owner chose, one for each material, module and operation, with the
//! photo of the result beside its entry. The owner can back the folder up
//! or sync it; the command line reads the same files
//! (`emberline-cli sim logbook`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use ember_core::error::{Error, Result};
use ember_core::id::ModuleId;
use ember_core::job::Operation;
use ember_core::machine::MachineProfile;
use ember_core::material::Material;
use ember_core::tone::ToneCurve;
use ember_core::units::LineInterval;
use ember_sim::logbook::{LogbookEntry, LogbookKey};

use crate::files::{self, PictureValue};
use crate::kept::{self, AppState};

/// The longer side of the copy of a result's photo kept beside its entry.
const PHOTO_PX: u32 = 1024;

/// The longer side of the copy the interface is sent.
const SHOWN_PX: u32 = 320;

/// An entry as the interface shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryView {
    id: String,
    material: Material,
    module: ModuleId,
    operation: Operation,
    power_percent: Option<f64>,
    speed_mm_per_s: Option<f64>,
    passes: Option<u32>,
    lines_per_cm: Option<u32>,
    tone_curve: Option<ToneCurve>,
    dot_gain: Option<f64>,
    notes: String,
    photo: Option<PictureValue>,
    recorded_on: Option<String>,
}

/// An entry as the interface sends it. What the engine works out (the dot
/// gain, the photo, the day) is sent back with it and not read.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryInput {
    id: Option<String>,
    material: Material,
    module: String,
    operation: Operation,
    power_percent: Option<f64>,
    speed_mm_per_s: Option<f64>,
    passes: Option<u32>,
    lines_per_cm: Option<u32>,
    tone_curve: Option<ToneCurve>,
    #[serde(rename = "dot_gain")]
    _dot_gain: Option<f64>,
    notes: String,
    #[serde(rename = "photo")]
    _photo: Option<serde_json::Value>,
    #[serde(rename = "recorded_on")]
    _recorded_on: Option<String>,
}

/// The logbook, with its folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Logbook {
    folder: String,
    entries: Vec<EntryView>,
    /// The files in the folder that could not be read, each with why.
    unread: Vec<String>,
}

/// The photo beside an entry, made small for the screen; `None` if there is
/// none or it cannot be read.
fn photo_of(folder: &Path, entry: &LogbookEntry) -> Option<PictureValue> {
    let name = entry.photo.as_ref()?;
    let image = ember_import::read(folder.join(name)).ok()?;
    let small = ember_job::render::thumbnail(&image.picture, SHOWN_PX).ok()?;
    files::picture_value(&small).ok()
}

/// An entry as the interface shows it.
fn view_of(folder: &Path, entry: &LogbookEntry) -> EntryView {
    EntryView {
        id: entry.key().file_stem(),
        material: entry.material.clone(),
        module: entry.module.clone(),
        operation: entry.operation,
        power_percent: Some(entry.power_percent),
        speed_mm_per_s: Some(entry.speed_mm_per_s),
        passes: Some(entry.passes),
        lines_per_cm: entry
            .line_interval_mm
            .and_then(LineInterval::offered_lines_per_cm),
        tone_curve: entry.tone_curve.clone(),
        dot_gain: entry.tone_curve.as_ref().map(ToneCurve::dot_gain),
        notes: entry.notes.clone(),
        photo: photo_of(folder, entry),
        recorded_on: entry.recorded_on.clone(),
    }
}

/// The logbook's folder, from the preferences.
fn folder_of(state: &AppState) -> PathBuf {
    PathBuf::from(&state.kept().preferences.logbook_folder)
}

/// Reads the logbook again, keeps it for the job's checks, and returns it.
fn reload(state: &AppState) -> Logbook {
    let folder = folder_of(state);
    let (entries, unread) = kept::read_logbook(&folder);
    let views = entries
        .iter()
        .map(|entry| view_of(&folder, entry))
        .collect();
    state.kept().logbook = entries;
    Logbook {
        folder: folder.display().to_string(),
        entries: views,
        unread,
    }
}

/// The logbook: its folder, and every entry.
#[tauri::command(rename_all = "snake_case")]
pub fn logbook_list(state: State<'_, AppState>) -> Logbook {
    reload(&state)
}

/// The key a stored entry's id names.
fn key_of(id: &str) -> Result<LogbookKey> {
    LogbookKey::from_file_name(id)
        .filter(|key| key.file_stem() == id)
        .ok_or_else(|| Error::invalid("logbook entry", "id", format!("there is no entry {id}")))
}

/// Reads the entry with id `id`.
fn read_entry(folder: &Path, id: &str) -> Result<LogbookEntry> {
    let path = kept::entry_path(folder, &key_of(id)?);
    if !path.exists() {
        return Err(Error::invalid(
            "logbook entry",
            "id",
            format!("there is no entry {id}"),
        ));
    }
    ember_core::json::read_file(&path)
}

/// The engine's entry for what the owner typed, with every problem found.
fn entry_of(input: EntryInput, profile: &MachineProfile) -> Result<LogbookEntry> {
    let mut problems = ember_core::error::Problems::new();
    let module = ModuleId::new(input.module.clone()).ok();
    match module.as_ref().and_then(|id| profile.module(id)) {
        None => problems.add(
            "module",
            format!("{} is not a module of {}", input.module, profile.name),
        ),
        Some(module) => problems.require(
            input.material.lasers.contains(&module.kind),
            "module",
            format!(
                "the laser of {} does not mark {}",
                module.id, input.material.name
            ),
        ),
    }
    for (field, given) in [
        ("power_percent", input.power_percent.is_some()),
        ("speed_mm_per_s", input.speed_mm_per_s.is_some()),
        ("passes", input.passes.is_some()),
    ] {
        problems.require(
            given,
            field,
            "must be given: it is what was burned, and the logbook records nothing else",
        );
    }
    if let Some(speed) = input.speed_mm_per_s {
        problems.require(
            speed <= profile.top_speed_mm_per_s,
            "speed_mm_per_s",
            format!(
                "must be at most the machine's top speed of {} mm/s",
                profile.top_speed_mm_per_s
            ),
        );
    }
    let interval = match input.lines_per_cm.map(LineInterval::offered).transpose() {
        Ok(interval) => interval,
        Err(error) => {
            for problem in error.problems() {
                problems.add("lines_per_cm", problem.message.clone());
            }
            None
        }
    };
    problems.finish("logbook entry")?;
    let entry = LogbookEntry {
        material: input.material,
        module: module.ok_or_else(|| Error::other("logbook", "a module that was checked"))?,
        operation: input.operation,
        power_percent: input.power_percent.unwrap_or_default(),
        speed_mm_per_s: input.speed_mm_per_s.unwrap_or_default(),
        passes: input.passes.unwrap_or_default(),
        line_interval_mm: interval,
        tone_curve: input.tone_curve,
        appearance: None,
        notes: input.notes,
        photo: None,
        recorded_on: Some(files::today()),
    };
    entry.validate().map_err(|error| match error {
        Error::Invalid { what, mut problems } => {
            for problem in &mut problems {
                if problem.field == "line_interval_mm" {
                    "lines_per_cm".clone_into(&mut problem.field);
                }
            }
            Error::Invalid { what, problems }
        }
        other => other,
    })?;
    Ok(entry)
}

/// Writes an entry into `folder`, which is made if it is not there.
fn write_entry(folder: &Path, entry: &LogbookEntry) -> Result<()> {
    kept::write_kept(&kept::entry_path(folder, &entry.key()), entry)
}

/// The name of an entry's photo.
fn photo_name(key: &LogbookKey) -> String {
    format!("{}.png", key.file_stem())
}

/// Saves an entry: there is one for each material, module and operation.
pub fn save_entry(state: &AppState, input: EntryInput) -> Result<EntryView> {
    let folder = folder_of(state);
    let profile = state.kept().profile.clone();
    let old_id = input.id.clone();
    let mut entry = entry_of(input, &profile)?;
    let key = entry.key();
    let old = old_id
        .as_deref()
        .map(|id| read_entry(&folder, id))
        .transpose()?;
    let moved = old_id.as_deref().is_some_and(|id| id != key.file_stem());
    if (old.is_none() || moved) && kept::entry_path(&folder, &key).exists() {
        return Err(Error::invalid(
            "logbook entry",
            "operation",
            format!(
                "there is already an entry for {}, {}, {}",
                entry.material.name, entry.module, entry.operation
            ),
        ));
    }
    if let Some(old) = &old {
        // What the owner did not type is kept: the colours a photo of the
        // card showed, and the photo of the result.
        entry.appearance.clone_from(&old.appearance);
        if let Some(photo) = &old.photo {
            if moved {
                let name = photo_name(&key);
                std::fs::rename(folder.join(photo), folder.join(&name))
                    .map_err(|error| Error::io(folder.join(photo), error))?;
                entry.photo = Some(name);
            } else {
                entry.photo = Some(photo.clone());
            }
        }
    }
    write_entry(&folder, &entry)?;
    if let (true, Some(old)) = (moved, &old) {
        let path = kept::entry_path(&folder, &old.key());
        std::fs::remove_file(&path).map_err(|error| Error::io(&path, error))?;
    }
    reload(state);
    Ok(view_of(&folder, &entry))
}

/// Saves an entry.
#[tauri::command(rename_all = "snake_case")]
pub fn logbook_save(state: State<'_, AppState>, entry: EntryInput) -> Result<EntryView> {
    save_entry(&state, entry)
}

/// Removes an entry, and its photo.
pub fn delete_entry(state: &AppState, id: &str) -> Result<()> {
    let folder = folder_of(state);
    let entry = read_entry(&folder, id)?;
    let path = kept::entry_path(&folder, &entry.key());
    std::fs::remove_file(&path).map_err(|error| Error::io(&path, error))?;
    if let Some(photo) = &entry.photo {
        // An entry is gone once its file is; a photo left behind is not an
        // entry, and is listed by nothing.
        let _ = std::fs::remove_file(folder.join(photo));
    }
    reload(state);
    Ok(())
}

/// Removes an entry, and its photo.
#[tauri::command(rename_all = "snake_case")]
pub fn logbook_delete(state: State<'_, AppState>, id: String) -> Result<()> {
    delete_entry(&state, &id)
}

/// Attaches a photo of the result to an entry, a copy of it beside the
/// entry; with `None`, takes it away.
pub fn set_photo(state: &AppState, id: &str, path: Option<&str>) -> Result<EntryView> {
    let folder = folder_of(state);
    let mut entry = read_entry(&folder, id)?;
    match path {
        Some(path) => {
            let image = ember_import::read(path)?;
            let small = ember_job::render::thumbnail(&image.picture, PHOTO_PX)?;
            let name = photo_name(&entry.key());
            ember_export::png::write_picture_file(folder.join(&name), &small)?;
            entry.photo = Some(name);
        }
        None => {
            if let Some(photo) = entry.photo.take() {
                let _ = std::fs::remove_file(folder.join(photo));
            }
        }
    }
    write_entry(&folder, &entry)?;
    reload(state);
    Ok(view_of(&folder, &entry))
}

/// Attaches a photo of the result to an entry, or takes it away.
#[tauri::command(rename_all = "snake_case")]
pub fn logbook_set_photo(
    state: State<'_, AppState>,
    id: String,
    path: Option<String>,
) -> Result<EntryView> {
    set_photo(&state, &id, path.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(state: &AppState) -> EntryInput {
        let profile = state.kept().profile.clone();
        let material = Material::builtin()
            .into_iter()
            .find(|m| m.id.as_str() == "wood")
            .unwrap();
        EntryInput {
            id: None,
            material,
            module: profile.modules[0].id.to_string(),
            operation: Operation::DitherEngrave,
            power_percent: Some(40.0),
            speed_mm_per_s: Some(200.0),
            passes: Some(1),
            lines_per_cm: Some(100),
            tone_curve: None,
            _dot_gain: None,
            notes: "first try".to_owned(),
            _photo: None,
            _recorded_on: None,
        }
    }

    #[test]
    fn an_entry_is_saved_listed_given_a_photo_and_deleted() {
        let folder = std::env::temp_dir().join(format!(
            "emberline-app-tests/logbook-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        let state = AppState::load(folder.join("data"), &folder.join("logbook"));

        // Nothing typed is nothing saved.
        let mut empty = input(&state);
        empty.power_percent = None;
        empty.lines_per_cm = Some(5);
        let error = save_entry(&state, empty).unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["power_percent", "lines_per_cm"]);

        let saved = save_entry(&state, input(&state)).unwrap();
        assert_eq!(saved.lines_per_cm, Some(100));
        assert_eq!(saved.recorded_on.as_deref().map(str::len), Some(10));
        assert_eq!(state.kept().logbook.len(), 1);
        // A second entry for the same material, module and operation is
        // refused.
        let error = save_entry(&state, input(&state)).unwrap_err();
        assert_eq!(error.problems()[0].field, "operation");

        let photo =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata/fixtures/shapes/badge.png");
        let with_photo = set_photo(&state, &saved.id, Some(&photo.display().to_string())).unwrap();
        assert!(with_photo.photo.is_some());

        // Saved again under another operation, it moves, photo and all.
        let mut moved = input(&state);
        moved.id = Some(saved.id.clone());
        moved.operation = Operation::GrayscaleEngrave;
        let moved = save_entry(&state, moved).unwrap();
        assert_ne!(moved.id, saved.id);
        assert!(moved.photo.is_some());
        let listed = reload(&state);
        assert_eq!(listed.entries.len(), 1);
        assert!(listed.unread.is_empty());

        delete_entry(&state, &moved.id).unwrap();
        assert!(reload(&state).entries.is_empty());
        assert!(
            !folder
                .join("logbook")
                .join(format!("{}.png", moved.id))
                .exists()
        );
        let error = delete_entry(&state, &moved.id).unwrap_err();
        assert_eq!(error.problems()[0].field, "id");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
