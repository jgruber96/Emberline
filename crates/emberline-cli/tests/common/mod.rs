//! Shared by the command-line tests: run the real binary and look at what it
//! printed.

// Each test file uses some of these and not others.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Runs `emberline-cli` with `args` and waits for it.
pub fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emberline-cli"))
        .args(args)
        .output()
        .expect("emberline-cli can be started")
}

/// Runs `emberline-cli` with `args`, as on a computer whose installed fonts
/// are those in `folder` and no others.
pub fn run_with_fonts(folder: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_emberline-cli"))
        .env("EMBERLINE_FONT_FOLDERS", folder)
        .args(args)
        .output()
        .expect("emberline-cli can be started")
}

/// What the command wrote to standard output, with line endings normalized.
pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
}

/// What the command wrote to standard error, with line endings normalized.
pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n")
}

/// A scratch file that is deleted when the test ends, pass or fail.
pub struct TempFile(PathBuf);

impl TempFile {
    /// Creates a file with `contents`. `name` must be unique among the tests,
    /// which run side by side.
    pub fn new(name: &str, contents: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("emberline-cli-{}-{name}", std::process::id()));
        std::fs::write(&path, contents).expect("a scratch file can be written");
        TempFile(path)
    }

    /// The file's path.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The file's path as text, for passing as an argument.
    pub fn arg(&self) -> &str {
        self.0.to_str().expect("the scratch path is valid Unicode")
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A scratch folder that is deleted, with everything in it, when the test
/// ends, pass or fail.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Creates an empty folder. `name` must be unique among the tests, which
    /// run side by side.
    pub fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("emberline-cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a scratch folder can be made");
        TempDir(path)
    }

    /// The path of `name` inside the folder, as text for an argument.
    pub fn file(&self, name: &str) -> String {
        self.0
            .join(name)
            .to_str()
            .expect("the scratch path is valid Unicode")
            .to_owned()
    }

    /// Writes `bytes` to `name` inside the folder and returns its path.
    pub fn write(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.file(name);
        std::fs::write(&path, bytes).expect("a scratch file can be written");
        path
    }

    /// The names of the files in the folder, sorted.
    pub fn names(&self) -> Vec<String> {
        names_in(&self.0)
    }
}

/// The names of the files in `folder`, sorted.
pub fn names_in(folder: impl AsRef<Path>) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder can be listed")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The path of a file in the committed fixtures folder, such as
/// `phone/photo.heic`.
pub fn fixture_file(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/fixtures")
        .join(name)
        .to_str()
        .expect("the fixture path is valid Unicode")
        .to_owned()
}

/// The path of a committed fixture image, such as `shapes/star`.
pub fn fixture(id: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/fixtures")
        .join(format!("{id}.png"))
        .to_str()
        .expect("the fixture path is valid Unicode")
        .to_owned()
}
