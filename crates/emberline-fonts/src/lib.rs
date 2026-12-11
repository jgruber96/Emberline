//! The fonts installed on this computer, for the command line and the app
//! (decision 32).
//!
//! The engine never opens a file or knows where a computer keeps anything,
//! so this crate, which is not part of the engine, does both for fonts:
//!
//! - [`folders`] says where fonts are installed. On Windows that is the
//!   system's `Fonts` folder and the one under `LOCALAPPDATA` that holds the
//!   fonts installed for one person only; on a Mac and on Linux, the
//!   folders those systems keep fonts in. `EMBERLINE_FONT_FOLDERS`, a list
//!   of folders in the form of `PATH`, takes their place: for tests, and for
//!   fonts kept somewhere else.
//! - [`search`] reads every font file in them through `ember-text`'s parser
//!   and returns its [`Catalogue`]: what is offered, and each file that is
//!   not, with the reason.
//! - [`ThisComputer`] is the computer's fonts for a job
//!   ([`InstalledFonts`]): it searches once, when a font is first wanted,
//!   and reads a font's file only when the font is used.
//!
//! It searches with the standard library alone. Nothing here asks the
//! system what is installed: a font installed somewhere other than these
//! folders is not found.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use ember_core::error::{Error, Result};
use ember_job::fonts::InstalledFonts;
use ember_text::Font;
use ember_text::installed::{Catalogue, InstalledName, is_read, not_read};

/// The variable naming folders to search in place of the system's.
pub const FOLDERS_VARIABLE: &str = "EMBERLINE_FONT_FOLDERS";

/// The largest font file that is read. The largest fonts, those with every
/// Chinese, Japanese and Korean character, are a few tens of megabytes.
pub const MAX_FILE_BYTES: u64 = 256 << 20;

/// How many folders deep a search goes below each folder it is given. Linux
/// keeps fonts a folder or two down; Windows keeps them all in one.
pub const DEPTH: usize = 4;

/// The folders fonts are installed in on this computer, or those named by
/// [`FOLDERS_VARIABLE`] if it is set. A folder that is not there is left
/// out by [`search`], not here.
pub fn folders() -> Vec<PathBuf> {
    match std::env::var_os(FOLDERS_VARIABLE) {
        Some(named) => std::env::split_paths(&named).collect(),
        None => system_folders(&|name| std::env::var_os(name)),
    }
}

/// The folders this kind of computer keeps fonts in, from its environment
/// as `variable` gives it.
#[cfg(windows)]
fn system_folders(variable: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(windows) = variable("WINDIR").or_else(|| variable("SystemRoot")) {
        found.push(PathBuf::from(windows).join("Fonts"));
    }
    if let Some(local) = variable("LOCALAPPDATA") {
        found.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
    }
    found
}

/// The folders this kind of computer keeps fonts in, from its environment
/// as `variable` gives it.
#[cfg(target_os = "macos")]
fn system_folders(variable: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut found = vec![
        PathBuf::from("/System/Library/Fonts"),
        PathBuf::from("/Library/Fonts"),
    ];
    if let Some(home) = variable("HOME") {
        found.push(PathBuf::from(home).join("Library/Fonts"));
    }
    found
}

/// The folders this kind of computer keeps fonts in, from its environment
/// as `variable` gives it.
#[cfg(all(not(windows), not(target_os = "macos")))]
fn system_folders(variable: &dyn Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut found = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    let home = variable("HOME").map(PathBuf::from);
    match (variable("XDG_DATA_HOME"), &home) {
        (Some(data), _) => found.push(PathBuf::from(data).join("fonts")),
        (None, Some(home)) => found.push(home.join(".local/share/fonts")),
        (None, None) => {}
    }
    if let Some(home) = home {
        found.push(home.join(".fonts"));
    }
    found
}

/// The bytes of the font file at `path`, if it is no larger than
/// [`MAX_FILE_BYTES`].
pub fn read(path: &Path) -> Result<Vec<u8>> {
    let length = std::fs::metadata(path)
        .map_err(|error| Error::io(path, error))?
        .len();
    if length > MAX_FILE_BYTES {
        return Err(Error::format(
            path.display().to_string(),
            format!(
                "it is {} MB, more than the {} MB a font file may be",
                length >> 20,
                MAX_FILE_BYTES >> 20
            ),
        ));
    }
    std::fs::read(path).map_err(|error| Error::io(path, error))
}

/// Every file in `folder` and the folders in it, `depth` deep, in the order
/// of their paths. A folder that cannot be listed is passed over.
fn files_in(folder: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        // `is_dir` and `is_file` follow a link, so a linked folder is
        // searched; the depth keeps a loop of links from going on.
        if path.is_dir() {
            if depth > 0 {
                files_in(&path, depth - 1, found);
            }
        } else if path.is_file() {
            found.push(path);
        }
    }
}

/// What the font files in `folders` offer, and every font file in them that
/// is not offered, with the reason. Files that are not fonts are passed
/// over. A folder given twice is searched once.
pub fn search(folders: &[PathBuf]) -> Catalogue {
    let mut catalogue = Catalogue::new();
    let mut searched: Vec<PathBuf> = Vec::new();
    for folder in folders {
        let resolved = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.clone());
        if searched.contains(&resolved) {
            continue;
        }
        searched.push(resolved);
        let mut files = Vec::new();
        files_in(folder, DEPTH, &mut files);
        for path in files {
            let name = path.display().to_string();
            if is_read(&name) {
                match read(&path) {
                    Ok(bytes) => catalogue.add_file(&name, &bytes),
                    Err(Error::Format { detail, .. }) => catalogue.refuse(&name, detail),
                    Err(error) => catalogue.refuse(&name, error.to_string()),
                }
            } else if let Some(reason) = not_read(&name) {
                catalogue.refuse(&name, reason);
            }
        }
    }
    catalogue.sort();
    catalogue
}

/// The fonts installed on this computer, as a job sets them.
#[derive(Debug)]
pub struct ThisComputer {
    folders: Vec<PathBuf>,
    catalogue: OnceLock<Catalogue>,
    /// The fonts read so far, by file and face.
    read: Mutex<HashMap<(String, u32), Font>>,
}

impl Default for ThisComputer {
    fn default() -> Self {
        Self::new()
    }
}

impl ThisComputer {
    /// The fonts in [`folders`].
    pub fn new() -> Self {
        Self::in_folders(folders())
    }

    /// The fonts in `folders` alone.
    pub fn in_folders(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            catalogue: OnceLock::new(),
            read: Mutex::new(HashMap::new()),
        }
    }

    /// The folders searched.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    /// What is installed: searched for the first time it is asked for.
    pub fn catalogue(&self) -> &Catalogue {
        self.catalogue.get_or_init(|| search(&self.folders))
    }
}

impl InstalledFonts for ThisComputer {
    fn font(&self, name: &InstalledName) -> Result<Option<Font>> {
        let Some(installed) = self.catalogue().find(name) else {
            return Ok(None);
        };
        let key = (installed.file.clone(), installed.face);
        if let Some(font) = self
            .read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            return Ok(Some(font.clone()));
        }
        // Read without holding the lock: a large file takes a moment.
        let font = installed.font(read(Path::new(&installed.file))?)?;
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, font.clone());
        Ok(Some(font))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the system's temporary folder, emptied.
    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir()
            .join("emberline-fonts-tests")
            .join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn bundled(id: &str) -> &'static [u8] {
        ember_text::bundled::find(id).unwrap().bytes()
    }

    fn name(family: &str, style: &str) -> InstalledName {
        InstalledName {
            family: family.to_owned(),
            style: style.to_owned(),
        }
    }

    #[test]
    fn the_fonts_in_a_folder_and_the_folders_in_it_are_offered() {
        let system = folder("system");
        let person = folder("person");
        std::fs::write(system.join("Pacifico.TTF"), bundled("pacifico")).unwrap();
        std::fs::create_dir_all(person.join("a/b")).unwrap();
        std::fs::write(person.join("a/b/cinzel.otf"), bundled("cinzel")).unwrap();
        // Two fonts in one file.
        let both =
            ember_fixtures::font_files::collection(&[bundled("bebas"), bundled("alfa-slab")])
                .unwrap();
        std::fs::write(person.join("pair.ttc"), both).unwrap();
        // What is not a font is passed over; what cannot be used is named.
        std::fs::write(system.join("desktop.ini"), b"[.ShellClassInfo]").unwrap();
        std::fs::write(system.join("SERIFE.FON"), b"MZ").unwrap();
        std::fs::write(system.join("broken.ttf"), b"not a font").unwrap();

        let catalogue = search(&[system.clone(), person.clone(), system.clone()]);
        let offered: Vec<(String, u32)> = catalogue
            .fonts
            .iter()
            .map(|font| (font.name.label(), font.face))
            .collect();
        assert_eq!(
            offered,
            [
                ("Alfa Slab One Regular".to_owned(), 1),
                ("Bebas Neue Regular".to_owned(), 0),
                ("Cinzel Regular".to_owned(), 0),
                ("Pacifico Regular".to_owned(), 0),
            ],
            "{catalogue:#?}"
        );
        let refused: Vec<String> = catalogue
            .refused
            .iter()
            .map(|refused| {
                Path::new(&refused.file)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(refused, ["SERIFE.FON", "broken.ttf"]);
        assert!(catalogue.refused[0].reason.starts_with("a bitmap font"));
    }

    #[test]
    fn a_job_reads_a_font_when_it_is_used_and_finds_none_that_is_not_there() {
        let fonts = folder("used");
        std::fs::write(fonts.join("Pacifico.ttf"), bundled("pacifico")).unwrap();
        let computer = ThisComputer::in_folders(vec![fonts.clone(), fonts.join("not there")]);
        let font = computer
            .font(&name("pacifico", "regular"))
            .unwrap()
            .unwrap();
        assert_eq!(font.family(), "Pacifico");
        // Read once: taking the file away does not lose it.
        std::fs::remove_file(fonts.join("Pacifico.ttf")).unwrap();
        assert!(
            computer
                .font(&name("Pacifico", "Regular"))
                .unwrap()
                .is_some()
        );
        assert!(
            computer
                .font(&name("Segoe Script", "Regular"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_variable_font_is_set_at_the_weight_it_is_offered_at() {
        let fonts = folder("variable");
        std::fs::write(fonts.join("Montserrat[wght].ttf"), bundled("montserrat")).unwrap();
        let computer = ThisComputer::in_folders(vec![fonts]);
        let [offered] = computer.catalogue().fonts.as_slice() else {
            panic!("{:?}", computer.catalogue());
        };
        assert!(offered.variable);
        let font = computer.font(&offered.name).unwrap().unwrap();
        assert_eq!(font.weight(), ember_text::installed::REGULAR);
    }

    #[test]
    fn a_file_too_large_to_be_a_font_is_not_read() {
        let fonts = folder("large");
        let file = std::fs::File::create(fonts.join("huge.ttf")).unwrap();
        file.set_len(MAX_FILE_BYTES + 1).unwrap();
        drop(file);
        let catalogue = search(&[fonts]);
        assert!(catalogue.fonts.is_empty());
        assert!(
            catalogue.refused[0]
                .reason
                .contains("MB a font file may be"),
            "{catalogue:?}"
        );
    }

    #[test]
    fn each_kind_of_computer_has_its_folders() {
        let environment = |name: &str| -> Option<OsString> {
            match name {
                "WINDIR" => Some(r"C:\Windows".into()),
                "LOCALAPPDATA" => Some(r"C:\Users\A\AppData\Local".into()),
                "HOME" => Some("/home/a".into()),
                _ => None,
            }
        };
        let found = system_folders(&environment);
        #[cfg(windows)]
        assert_eq!(
            found,
            [
                PathBuf::from(r"C:\Windows\Fonts"),
                PathBuf::from(r"C:\Users\A\AppData\Local\Microsoft\Windows\Fonts"),
            ]
        );
        #[cfg(target_os = "macos")]
        assert!(found.contains(&PathBuf::from("/home/a/Library/Fonts")));
        #[cfg(all(not(windows), not(target_os = "macos")))]
        assert!(found.contains(&PathBuf::from("/home/a/.local/share/fonts")));
        // With nothing set, there is still somewhere to look, except on
        // Windows, where every folder comes from the environment.
        let bare = system_folders(&|_| None);
        assert_eq!(bare.is_empty(), cfg!(windows));
    }
}
