//! What the app keeps: the machine profile, the preferences and the owner's
//! own materials, as documents in the app's data folder; the logbook, in
//! the folder the owner chose; and, for this run only, the pictures that
//! are open and the tasks that have been called off.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::json::{Document, read_file, to_json};
use ember_core::machine::MachineProfile;
use ember_core::material::Material;
use ember_job::art::Opened;
use ember_job::check::{FitMeasurements, Limits};
use ember_sim::logbook::{LogbookEntry, LogbookKey};

/// How an import check turned out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportAnswer {
    /// The file came in as it should.
    Matches,
    /// It did not.
    Differs,
}

/// How far the first-run checklist has got.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checklist {
    /// The safety page has been read.
    pub safety_read: bool,
    /// Each import check's answer, by its id; absent until tried.
    pub import_checks: BTreeMap<String, ImportAnswer>,
    /// The machine's figures have been looked over.
    pub machine_reviewed: bool,
    /// The logbook's folder has been confirmed.
    pub logbook_folder_confirmed: bool,
    /// The checklist is done.
    pub finished: bool,
}

/// What the app remembers between runs besides the profile, the materials
/// and the logbook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    /// The logbook's folder.
    pub logbook_folder: String,
    /// The folder last exported to.
    pub export_folder: Option<String>,
    /// Warn when a design wraps further round an object than this.
    pub max_wrap_percent: f64,
    /// Warn when focus drifts more than this; `None` sets no limit.
    pub max_focus_error_mm: Option<f64>,
    /// What the fit check needs.
    pub fit: FitMeasurements,
    /// The first-run checklist.
    pub checklist: Checklist,
    /// Whether "the preview is a model, not a promise" has been seen.
    pub preview_notice_seen: bool,
}

impl Document for Preferences {
    const FORMAT: &'static str = "emberline.preferences";
    const VERSION: u32 = 1;
}

impl Preferences {
    /// The preferences of a fresh installation: nothing measured, nothing
    /// assumed.
    pub fn fresh(logbook_folder: &Path, profile: &MachineProfile) -> Self {
        let limits = Limits::default();
        Self {
            logbook_folder: logbook_folder.display().to_string(),
            export_folder: None,
            // Brief section 4.4: 40 percent, for a design seen from one side.
            max_wrap_percent: limits.max_wrap_percent,
            // No figure is published for the S1's depth of focus.
            max_focus_error_mm: None,
            fit: FitMeasurements {
                clearance_mm: vec![None; positions(profile)],
                ..FitMeasurements::default()
            },
            checklist: Checklist::default(),
            preview_notice_seen: false,
        }
    }

    /// The limits a job is checked against.
    pub fn limits(&self) -> Limits {
        Limits {
            max_wrap_percent: self.max_wrap_percent,
            max_focus_error_mm: self.max_focus_error_mm,
            fit: self.fit.clone(),
        }
    }

    /// Checks the preferences against the profile in use, listing every
    /// problem.
    pub fn validate(&self, profile: &MachineProfile) -> Result<()> {
        let mut problems = ember_core::error::Problems::new();
        problems.require_text("logbook_folder", &self.logbook_folder);
        problems.require(
            self.max_wrap_percent > 0.0 && self.max_wrap_percent <= 100.0,
            "max_wrap_percent",
            "must be greater than 0 and at most 100",
        );
        if let Some(limit) = self.max_focus_error_mm {
            problems.require_positive("max_focus_error_mm", limit);
        }
        let most = positions(profile).max(1);
        if let Some(position) = self.fit.base_plate_position {
            problems.require(
                (1..=most).contains(&(position as usize)),
                "fit.base_plate_position",
                format!("must be a whole number from 1 to {most}"),
            );
        }
        for (index, clearance) in self.fit.clearance_mm.iter().enumerate() {
            if let Some(value) = clearance {
                problems.require_positive(&format!("fit.clearance_mm[{index}]"), *value);
            }
        }
        if let Some(value) = self.fit.roller_stack_height_mm {
            problems.require_positive("fit.roller_stack_height_mm", value);
        }
        if let Some(value) = self.fit.chuck_stack_height_mm {
            problems.require_positive("fit.chuck_stack_height_mm", value);
        }
        problems.finish("preferences")
    }

    /// Keeps a clearance for each of the riser's base plate positions, and
    /// forgets a position the riser does not have.
    pub fn fit_to(&mut self, profile: &MachineProfile) {
        let positions = positions(profile);
        self.fit.clearance_mm.resize(positions, None);
        if self
            .fit
            .base_plate_position
            .is_some_and(|position| position as usize > positions)
        {
            self.fit.base_plate_position = None;
        }
    }
}

/// How many base plate positions the profile's riser has.
fn positions(profile: &MachineProfile) -> usize {
    profile
        .riser
        .as_ref()
        .map_or(0, |riser| riser.base_plate_positions as usize)
}

/// The owner's own materials, as they are kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnMaterials {
    /// In the order they were added.
    pub materials: Vec<Material>,
}

impl Document for OwnMaterials {
    const FORMAT: &'static str = "emberline.materials";
    const VERSION: u32 = 1;
}

/// The names of the documents in the app's data folder.
const PROFILE: &str = "machine-profile.json";
const PREFERENCES: &str = "preferences.json";
const MATERIALS: &str = "materials.json";

/// Reads a document, or `None` if there is no file.
fn read_kept<T: Document>(path: &Path) -> Result<Option<T>> {
    if path.exists() {
        read_file(path).map(Some)
    } else {
        Ok(None)
    }
}

/// Writes a document whole, making its folder first.
pub fn write_kept<T: Document>(path: &Path, value: &T) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| Error::io(folder, error))?;
    }
    ember_export::save(path, to_json(value)?.as_bytes())
}

/// What is kept between runs, in memory.
#[derive(Debug, Clone)]
pub struct Kept {
    /// The machine profile in use.
    pub profile: MachineProfile,
    /// The preferences.
    pub preferences: Preferences,
    /// The owner's own materials.
    pub materials: Vec<Material>,
    /// The logbook, as read from its folder.
    pub logbook: Vec<LogbookEntry>,
}

/// A picture that is open.
#[derive(Debug)]
pub struct OpenPicture {
    /// The file it was read from.
    pub path: PathBuf,
    /// The picture, upright, and what to know about it.
    pub opened: Opened,
}

/// Everything the commands share.
#[derive(Debug)]
pub struct AppState {
    /// The app's own data folder.
    folder: PathBuf,
    /// What is kept between runs.
    kept: Mutex<Kept>,
    /// The pictures that are open, by their handles.
    pictures: Mutex<HashMap<String, Arc<OpenPicture>>>,
    /// The number of the last picture opened.
    opened: AtomicU64,
    /// The tasks that have been called off and not yet stopped.
    cancelled: Mutex<HashSet<String>>,
    /// What could not be read at the start, each a sentence: the app starts
    /// all the same, and the next save writes the file again.
    unread: Vec<String>,
    /// The fonts installed on this computer, searched when first wanted.
    fonts: Arc<emberline_fonts::ThisComputer>,
}

/// Locks a mutex, taking it over if a command panicked while it held it:
/// what it guards is replaced whole, never left half-changed.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl AppState {
    /// Reads what is kept in `folder`, the app's data folder; a fresh
    /// installation keeps its logbook in `logbook_folder`.
    pub fn load(folder: PathBuf, logbook_folder: &Path) -> Self {
        let mut unread = Vec::new();
        fn take<T>(result: Result<Option<T>>, unread: &mut Vec<String>) -> Option<T> {
            result.unwrap_or_else(|error| {
                unread.push(error.to_string());
                None
            })
        }
        let profile = take(read_kept(&folder.join(PROFILE)), &mut unread)
            .unwrap_or_else(MachineProfile::xtool_s1);
        let mut preferences: Preferences = take(read_kept(&folder.join(PREFERENCES)), &mut unread)
            .unwrap_or_else(|| Preferences::fresh(logbook_folder, &profile));
        preferences.fit_to(&profile);
        let materials = take(
            read_kept::<OwnMaterials>(&folder.join(MATERIALS)),
            &mut unread,
        )
        .unwrap_or_default()
        .materials;
        let logbook = read_logbook(Path::new(&preferences.logbook_folder)).0;
        Self {
            folder,
            kept: Mutex::new(Kept {
                profile,
                preferences,
                materials,
                logbook,
            }),
            pictures: Mutex::new(HashMap::new()),
            opened: AtomicU64::new(0),
            cancelled: Mutex::new(HashSet::new()),
            unread,
            fonts: Arc::new(emberline_fonts::ThisComputer::new()),
        }
    }

    /// The fonts installed on this computer.
    pub fn fonts(&self) -> Arc<emberline_fonts::ThisComputer> {
        Arc::clone(&self.fonts)
    }

    /// What could not be read at the start.
    pub fn unread(&self) -> &[String] {
        &self.unread
    }

    /// What is kept, locked for reading or changing.
    pub fn kept(&self) -> MutexGuard<'_, Kept> {
        lock(&self.kept)
    }

    /// A copy of what is kept, for work that takes a while and should not
    /// hold the lock.
    pub fn snapshot(&self) -> Kept {
        self.kept().clone()
    }

    /// Saves the profile.
    pub fn save_profile(&self, profile: &MachineProfile) -> Result<()> {
        write_kept(&self.folder.join(PROFILE), profile)
    }

    /// Saves the preferences.
    pub fn save_preferences(&self, preferences: &Preferences) -> Result<()> {
        write_kept(&self.folder.join(PREFERENCES), preferences)
    }

    /// Saves the owner's own materials.
    pub fn save_materials(&self, materials: &[Material]) -> Result<()> {
        write_kept(
            &self.folder.join(MATERIALS),
            &OwnMaterials {
                materials: materials.to_vec(),
            },
        )
    }

    /// Keeps a picture that has been opened, and returns its handle.
    pub fn keep_picture(&self, picture: OpenPicture) -> String {
        let id = format!(
            "picture-{}",
            self.opened.fetch_add(1, Ordering::Relaxed) + 1
        );
        lock(&self.pictures).insert(id.clone(), Arc::new(picture));
        id
    }

    /// The picture with handle `id`.
    pub fn picture(&self, id: &str) -> Option<Arc<OpenPicture>> {
        lock(&self.pictures).get(id).cloned()
    }

    /// Every picture that is open.
    pub fn pictures(&self) -> Vec<Arc<OpenPicture>> {
        lock(&self.pictures).values().cloned().collect()
    }

    /// Lets go of a picture.
    pub fn close_picture(&self, id: &str) {
        lock(&self.pictures).remove(id);
    }

    /// Asks the task named `task` to stop.
    pub fn cancel(&self, task: &str) {
        lock(&self.cancelled).insert(task.to_owned());
    }

    /// Whether the task named `task` has been asked to stop.
    pub fn is_cancelled(&self, task: &str) -> bool {
        lock(&self.cancelled).contains(task)
    }

    /// Forgets a task that has ended.
    pub fn forget_task(&self, task: &str) {
        lock(&self.cancelled).remove(task);
    }
}

/// A logbook entry's file in `folder`.
pub fn entry_path(folder: &Path, key: &LogbookKey) -> PathBuf {
    folder.join(format!("{}.json", key.file_stem()))
}

/// Every entry of the logbook in `folder`, in the order of their names,
/// and the files that could not be read, each with why. A folder that does
/// not exist yet is an empty logbook.
pub fn read_logbook(folder: &Path) -> (Vec<LogbookEntry>, Vec<String>) {
    let mut entries = Vec::new();
    let mut unread = Vec::new();
    let Ok(listing) = std::fs::read_dir(folder) else {
        return (entries, unread);
    };
    let mut names: Vec<PathBuf> = listing
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && path.extension().is_some_and(|ext| ext == "json")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.starts_with('.'))
        })
        .collect();
    names.sort();
    for path in names {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let read = read_file::<LogbookEntry>(&path).and_then(|entry| {
            entry.validate()?;
            entry.check_file_name(&name)?;
            Ok(entry)
        });
        match read {
            Ok(entry) => entries.push(entry),
            Err(error) => unread.push(error.to_string()),
        }
    }
    (entries, unread)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir()
            .join("emberline-app-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn a_fresh_installation_assumes_nothing() {
        let profile = MachineProfile::xtool_s1();
        let fresh = Preferences::fresh(Path::new("logbook"), &profile);
        assert_eq!(fresh.max_focus_error_mm, None);
        assert_eq!(fresh.max_wrap_percent, 40.0);
        assert_eq!(fresh.fit.clearance_mm.len(), positions(&profile));
        assert!(fresh.fit.clearance_mm.iter().all(Option::is_none));
        fresh.validate(&profile).unwrap();
    }

    #[test]
    fn preferences_out_of_range_are_refused_by_field() {
        let profile = MachineProfile::xtool_s1();
        let mut preferences = Preferences::fresh(Path::new("logbook"), &profile);
        preferences.max_wrap_percent = 0.0;
        preferences.fit.base_plate_position = Some(99);
        preferences.fit.chuck_stack_height_mm = Some(-1.0);
        let error = preferences.validate(&profile).unwrap_err();
        let fields: Vec<&str> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "max_wrap_percent",
                "fit.base_plate_position",
                "fit.chuck_stack_height_mm"
            ]
        );
    }

    #[test]
    fn what_is_saved_is_read_back_on_the_next_start() {
        let folder = scratch("kept");
        let logbook = folder.join("logbook");
        let state = AppState::load(folder.clone(), &logbook);
        assert!(state.unread().is_empty());
        let mut profile = state.kept().profile.clone();
        profile.name = "My S1".to_owned();
        state.save_profile(&profile).unwrap();
        let mut preferences = state.kept().preferences.clone();
        preferences.preview_notice_seen = true;
        state.save_preferences(&preferences).unwrap();

        let again = AppState::load(folder.clone(), &logbook);
        assert_eq!(again.kept().profile.name, "My S1");
        assert!(again.kept().preferences.preview_notice_seen);

        // A damaged file is said, and the rest still starts.
        std::fs::write(folder.join(PREFERENCES), "{").unwrap();
        let damaged = AppState::load(folder.clone(), &logbook);
        assert_eq!(damaged.unread().len(), 1);
        assert_eq!(damaged.kept().profile.name, "My S1");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn tasks_are_called_off_by_name() {
        let state = AppState::load(scratch("tasks"), Path::new("nowhere"));
        assert!(!state.is_cancelled("task-1"));
        state.cancel("task-1");
        assert!(state.is_cancelled("task-1"));
        assert!(!state.is_cancelled("task-2"));
        state.forget_task("task-1");
        assert!(!state.is_cancelled("task-1"));
    }
}
