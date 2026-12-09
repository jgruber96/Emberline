//! The error type every Emberline crate returns, and a collector for
//! validation problems.
//!
//! Which variant to use:
//!
//! | Variant | Whose fault | Example |
//! |---|---|---|
//! | [`Error::Invalid`] | the caller's input | a negative size, an unknown module id |
//! | [`Error::Io`] | the environment | a file that cannot be opened |
//! | [`Error::Format`] | the data that was read | a corrupt image, a job file passed as a profile |
//! | [`Error::Unsupported`] | this build | a feature that is not written yet |
//! | [`Error::Other`] | a dependency | a decoder error, wrapped with context |

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::ser::SerializeStruct;

/// Result alias used across the engine; the error defaults to [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// One thing wrong with a value, addressed by the field it concerns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Dotted path of the offending field, such as
    /// `layers[0].settings.power_percent`. Empty when the problem concerns
    /// the value as a whole.
    pub field: String,
    /// What is wrong, in plain words: lower case, no trailing full stop.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            f.write_str(&self.message)
        } else {
            write!(f, "{}: {}", self.field, self.message)
        }
    }
}

/// The broad class of an [`Error`], for callers that branch on it (the CLI's
/// exit code, the app's error display).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// See [`Error::Invalid`].
    Invalid,
    /// See [`Error::Io`].
    Io,
    /// See [`Error::Format`].
    Format,
    /// See [`Error::Unsupported`].
    Unsupported,
    /// See [`Error::Other`].
    Other,
}

impl ErrorKind {
    /// Stable lower-case name, used when an error is serialized for the UI.
    pub const fn as_str(self) -> &'static str {
        match self {
            ErrorKind::Invalid => "invalid",
            ErrorKind::Io => "io",
            ErrorKind::Format => "format",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::Other => "other",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The error type shared by every Emberline crate.
///
/// It serializes as `{ "kind", "message", "problems" }` so a Tauri command can
/// return it to the UI unchanged.
#[derive(Debug)]
pub enum Error {
    /// The caller supplied a value that is out of range, inconsistent or
    /// malformed. Every problem that was found is listed, not just the first.
    Invalid {
        /// What was being checked, such as `job` or `line interval`.
        what: String,
        /// The problems found; never empty.
        problems: Vec<Problem>,
    },
    /// A file could not be read or written.
    Io {
        /// The file concerned.
        path: PathBuf,
        /// The operating system's error.
        source: std::io::Error,
    },
    /// Data was read but is not what was expected: a corrupt image, malformed
    /// JSON, the wrong kind of document, a newer format version.
    Format {
        /// What was being read, such as `machine profile` or `PNG image`.
        what: String,
        /// Why it could not be understood.
        detail: String,
    },
    /// The request is understood but this build cannot carry it out.
    Unsupported {
        /// What was asked for.
        what: String,
    },
    /// A failure reported by a dependency, wrapped with context.
    Other {
        /// What Emberline was doing at the time.
        context: String,
        /// The underlying error.
        source: Box<dyn std::error::Error + Send + Sync + 'static>,
    },
}

impl Error {
    /// An [`Error::Invalid`] with a single problem.
    pub fn invalid(
        what: impl Into<String>,
        field: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Error::Invalid {
            what: what.into(),
            problems: vec![Problem {
                field: field.into(),
                message: message.into(),
            }],
        }
    }

    /// An [`Error::Io`] for `path`. There is deliberately no
    /// `From<std::io::Error>`: an I/O error without its path is of little use
    /// to the person reading it.
    pub fn io(path: impl AsRef<Path>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.as_ref().to_path_buf(),
            source,
        }
    }

    /// An [`Error::Format`].
    pub fn format(what: impl Into<String>, detail: impl fmt::Display) -> Self {
        Error::Format {
            what: what.into(),
            detail: detail.to_string(),
        }
    }

    /// An [`Error::Unsupported`].
    pub fn unsupported(what: impl Into<String>) -> Self {
        Error::Unsupported { what: what.into() }
    }

    /// An [`Error::Other`] wrapping `source`.
    pub fn other(
        context: impl Into<String>,
        source: impl Into<Box<dyn std::error::Error + Send + Sync + 'static>>,
    ) -> Self {
        Error::Other {
            context: context.into(),
            source: source.into(),
        }
    }

    /// The broad class of this error.
    pub fn kind(&self) -> ErrorKind {
        match self {
            Error::Invalid { .. } => ErrorKind::Invalid,
            Error::Io { .. } => ErrorKind::Io,
            Error::Format { .. } => ErrorKind::Format,
            Error::Unsupported { .. } => ErrorKind::Unsupported,
            Error::Other { .. } => ErrorKind::Other,
        }
    }

    /// The validation problems carried by an [`Error::Invalid`]; empty for
    /// every other variant.
    pub fn problems(&self) -> &[Problem] {
        match self {
            Error::Invalid { problems, .. } => problems,
            _ => &[],
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid { what, problems } => {
                write!(f, "invalid {what}")?;
                for (index, problem) in problems.iter().enumerate() {
                    f.write_str(if index == 0 { ": " } else { "; " })?;
                    write!(f, "{problem}")?;
                }
                Ok(())
            }
            Error::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Error::Format { what, detail } => write!(f, "cannot read {what}: {detail}"),
            Error::Unsupported { what } => write!(f, "not supported: {what}"),
            Error::Other { context, source } => write!(f, "{context}: {source}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { source, .. } => Some(source),
            Error::Other { source, .. } => Some(source.as_ref()),
            Error::Invalid { .. } | Error::Format { .. } | Error::Unsupported { .. } => None,
        }
    }
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Error", 3)?;
        state.serialize_field("kind", self.kind().as_str())?;
        state.serialize_field("message", &self.to_string())?;
        state.serialize_field("problems", self.problems())?;
        state.end()
    }
}

/// Collects validation problems so that a check can report everything that is
/// wrong at once, with each problem addressed by field.
///
/// ```
/// use ember_core::error::Problems;
///
/// let mut problems = Problems::new();
/// problems.scope("size", |p| {
///     p.require_positive("width", -1.0);
///     p.require_positive("height", 20.0);
/// });
/// let error = problems.finish("design").unwrap_err();
/// assert_eq!(error.to_string(), "invalid design: size.width: must be greater than zero");
/// ```
#[derive(Debug, Default)]
pub struct Problems {
    path: Vec<String>,
    list: Vec<Problem>,
}

impl Problems {
    /// An empty collector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a problem with field `name` of the current scope. Pass an empty
    /// `name` for a problem with the scope itself.
    pub fn add(&mut self, name: &str, message: impl Into<String>) {
        let field = self.field_path(name);
        self.list.push(Problem {
            field,
            message: message.into(),
        });
    }

    /// Records a problem with field `name` unless `ok` holds.
    pub fn require(&mut self, ok: bool, name: &str, message: impl Into<String>) {
        if !ok {
            self.add(name, message);
        }
    }

    /// Requires a finite number greater than zero.
    pub fn require_positive(&mut self, name: &str, value: f64) {
        self.require(
            value.is_finite() && value > 0.0,
            name,
            "must be greater than zero",
        );
    }

    /// Requires a finite number that is zero or greater.
    pub fn require_non_negative(&mut self, name: &str, value: f64) {
        self.require(
            value.is_finite() && value >= 0.0,
            name,
            "must be zero or greater",
        );
    }

    /// Requires text that is not empty or all white space.
    pub fn require_text(&mut self, name: &str, value: &str) {
        self.require(!value.trim().is_empty(), name, "must not be empty");
    }

    /// Runs `check` with `name` appended to the field path, so the problems it
    /// records are addressed as `name.field`. Use `items[3]` style names for
    /// list entries.
    pub fn scope<R>(&mut self, name: &str, check: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(name.to_owned());
        let result = check(self);
        self.path.pop();
        result
    }

    /// Whether no problem has been recorded.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// `Ok(())` when nothing was recorded, otherwise an [`Error::Invalid`]
    /// about `what` listing every problem.
    pub fn finish(self, what: &str) -> Result<()> {
        if self.list.is_empty() {
            Ok(())
        } else {
            Err(Error::Invalid {
                what: what.to_owned(),
                problems: self.list,
            })
        }
    }

    fn field_path(&self, name: &str) -> String {
        let mut field = self.path.join(".");
        if !name.is_empty() {
            if !field.is_empty() {
                field.push('.');
            }
            field.push_str(name);
        }
        field
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_lists_every_problem() {
        let mut problems = Problems::new();
        problems.add("name", "must not be empty");
        problems.scope("layers[0]", |p| {
            p.scope("settings", |p| {
                p.add("power_percent", "must be between 0 and 100")
            });
        });
        let error = problems.finish("job").unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(error.problems().len(), 2);
        assert_eq!(
            error.problems()[1].field,
            "layers[0].settings.power_percent"
        );
        assert_eq!(
            error.to_string(),
            "invalid job: name: must not be empty; \
             layers[0].settings.power_percent: must be between 0 and 100"
        );
    }

    #[test]
    fn a_problem_with_the_scope_itself_has_the_scope_as_its_field() {
        let mut problems = Problems::new();
        problems.scope("modules", |p| p.add("", "must not be empty"));
        problems.add("", "nothing fits");
        let error = problems.finish("machine profile").unwrap_err();
        assert_eq!(error.problems()[0].field, "modules");
        assert_eq!(error.problems()[1].field, "");
        assert_eq!(
            error.to_string(),
            "invalid machine profile: modules: must not be empty; nothing fits"
        );
    }

    #[test]
    fn no_problems_is_ok() {
        let mut problems = Problems::new();
        problems.require_positive("width", 1.0);
        problems.require_non_negative("offset", 0.0);
        problems.require_text("name", "x");
        assert!(problems.is_empty());
        assert!(problems.finish("thing").is_ok());
    }

    #[test]
    fn number_checks_reject_non_finite_values() {
        let mut problems = Problems::new();
        problems.require_positive("a", f64::NAN);
        problems.require_positive("b", f64::INFINITY);
        problems.require_positive("c", 0.0);
        problems.require_non_negative("d", -0.1);
        problems.require_non_negative("e", f64::NEG_INFINITY);
        problems.require_text("f", "  ");
        let error = problems.finish("numbers").unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["a", "b", "c", "d", "e", "f"]);
    }

    #[test]
    fn io_errors_name_the_path_and_keep_their_source() {
        let source = std::io::Error::new(std::io::ErrorKind::NotFound, "no such file");
        let error = Error::io("profiles/s1.json", source);
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(error.to_string().contains("s1.json"));
        assert!(error.to_string().contains("no such file"));
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn display_of_the_other_variants() {
        assert_eq!(
            Error::format("machine profile", "expected a number").to_string(),
            "cannot read machine profile: expected a number"
        );
        assert_eq!(
            Error::unsupported("trace").to_string(),
            "not supported: trace"
        );
        let wrapped = Error::other("decoding photo.png", "bad checksum");
        assert_eq!(wrapped.to_string(), "decoding photo.png: bad checksum");
        assert_eq!(wrapped.kind(), ErrorKind::Other);
        assert!(std::error::Error::source(&wrapped).is_some());
    }

    #[test]
    fn serializes_for_the_ui() {
        let error = Error::invalid("line interval", "", "must be greater than zero");
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["kind"], "invalid");
        assert_eq!(
            json["message"],
            "invalid line interval: must be greater than zero"
        );
        assert_eq!(json["problems"][0]["field"], "");
        assert_eq!(json["problems"][0]["message"], "must be greater than zero");

        let json = serde_json::to_value(Error::unsupported("sim")).unwrap();
        assert_eq!(json["kind"], "unsupported");
        assert_eq!(json["problems"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn error_is_send_sync_and_static() {
        fn assert_bounds<T: Send + Sync + 'static>() {}
        assert_bounds::<Error>();
    }
}
