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
