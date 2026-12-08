//! The JSON document form that Emberline's files are stored in.
//!
//! Every file is wrapped the same way, so it says what it is and which
//! version of the format it was written in:
//!
//! ```json
//! {
//!   "format": "emberline.machine-profile",
//!   "version": 1,
//!   "data": { "name": "xTool S1", "...": "..." }
//! }
//! ```
//!
//! Reading checks the wrapper before the contents, so passing a job where a
//! profile is expected, or opening a file from a newer Emberline, gives a
//! plain message instead of a list of missing fields. Values sent between the
//! engine and the app (Tauri commands) are the bare `data`, without the
//! wrapper.
//!
//! # Conventions for the contents
//!
//! - Keys are `snake_case`. A key ending in `_mm` holds millimetres: either a
//!   number, or an object whose numbers are all millimetres. Other units are
//!   spelled out the same way: `_mm_per_s`, `_percent`, `_w`, `_nm`, `_deg`.
//! - Enumerations are lower-case `snake_case` strings; those that carry data
//!   are objects with a tag key (`shape`, `kind`).
//! - Unknown keys are an error, so a misspelt key is noticed instead of
//!   silently ignored.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// A type that is stored as an Emberline JSON document.
///
/// Implement it for anything that is saved to a file of its own; the
/// functions of this module then read and write it with the standard wrapper.
pub trait Document: Serialize + DeserializeOwned {
    /// Identifies the kind of document, such as `emberline.job`.
    const FORMAT: &'static str;
    /// The current version of the format. Raise it whenever a change would
    /// make an older Emberline misread the file.
    const VERSION: u32;
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    format: &'a str,
    version: u32,
    data: &'a T,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    format: String,
    version: u32,
    data: serde_json::Value,
}

/// Writes `value` as a document: indented JSON with a final newline.
pub fn to_json<T: Document>(value: &T) -> Result<String> {
    let envelope = EnvelopeRef {
        format: T::FORMAT,
        version: T::VERSION,
        data: value,
    };
    let mut text = serde_json::to_string_pretty(&envelope)
        .map_err(|error| Error::other(format!("writing a {} document", T::FORMAT), error))?;
    text.push('\n');
    Ok(text)
}

/// Reads a document of type `T` from `text`.
///
/// Fails with [`Error::Format`] if the text is not JSON, is a different kind
/// of document, was written in a version this build does not know, or does
/// not have the fields `T` needs. The value is not validated beyond that.
pub fn from_json<T: Document>(text: &str) -> Result<T> {
    let what = T::FORMAT;
    // Some Windows editors put a byte-order mark at the start of a UTF-8
    // file; a file the owner edited by hand should still load.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let envelope: Envelope =
        serde_json::from_str(text).map_err(|error| Error::format(what, error))?;
    if envelope.format != T::FORMAT {
        return Err(Error::format(
            what,
            format!(
                "this is a {} document, not a {} document",
                envelope.format,
                T::FORMAT
            ),
        ));
    }
    if envelope.version > T::VERSION {
        return Err(Error::format(
            what,
            format!(
                "it is format version {}, written by a newer Emberline; this one reads up to \
                 version {}",
                envelope.version,
                T::VERSION
            ),
        ));
    }
    if envelope.version < T::VERSION {
        // There are no older versions yet. When there are, they are migrated
        // here, before the data is decoded.
        return Err(Error::format(
            what,
            format!(
                "format version {} is not supported; this Emberline reads version {}",
                envelope.version,
                T::VERSION
            ),
        ));
    }
    serde_json::from_value(envelope.data).map_err(|error| Error::format(what, error))
}

/// Reads a document of type `T` from the file at `path`.
pub fn read_file<T: Document>(path: impl AsRef<Path>) -> Result<T> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|error| Error::io(path, error))?;
    from_json(&text).map_err(|error| match error {
        // Say which file could not be understood.
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Note {
        title: String,
        size_mm: f64,
    }

    impl Document for Note {
        const FORMAT: &'static str = "emberline.test-note";
        const VERSION: u32 = 2;
    }

    fn note() -> Note {
        Note {
            title: "Coaster".to_owned(),
            size_mm: 90.0,
        }
    }

    #[test]
    fn writes_the_wrapper_indented_with_a_final_newline() {
        let text = to_json(&note()).unwrap();
        assert_eq!(
            text,
            "{\n  \"format\": \"emberline.test-note\",\n  \"version\": 2,\n  \"data\": {\n    \
             \"title\": \"Coaster\",\n    \"size_mm\": 90.0\n  }\n}\n"
        );
    }

    #[test]
    fn round_trip() {
        assert_eq!(
            from_json::<Note>(&to_json(&note()).unwrap()).unwrap(),
            note()
        );
    }

    #[test]
    fn a_leading_byte_order_mark_is_ignored() {
        let with_mark = format!("\u{feff}{}", to_json(&note()).unwrap());
        assert_eq!(from_json::<Note>(&with_mark).unwrap(), note());
    }

    fn document(format: &str, version: u32) -> String {
        format!(
            r#"{{ "format": "{format}", "version": {version},
                 "data": {{ "title": "Coaster", "size_mm": 90.0 }} }}"#
        )
    }

    #[test]
    fn rejects_another_kind_of_document() {
        let error = from_json::<Note>(&document("emberline.job", 2)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert_eq!(
            error.to_string(),
            "cannot read emberline.test-note: this is a emberline.job document, \
             not a emberline.test-note document"
        );
    }

    #[test]
    fn rejects_a_newer_version_with_a_plain_message() {
        let error = from_json::<Note>(&document("emberline.test-note", 3)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error.to_string().contains("written by a newer Emberline"),
            "{error}"
        );
    }

    #[test]
    fn rejects_an_older_version_until_a_migration_exists() {
        let error = from_json::<Note>(&document("emberline.test-note", 1)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error
                .to_string()
                .contains("format version 1 is not supported"),
            "{error}"
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_document() {
        for text in [
            "",
            "not json",
            "[]",
            "{}",
            r#"{ "format": "emberline.test-note" }"#,
        ] {
            let error = from_json::<Note>(text).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Format, "{text:?}");
        }
        // Extra keys beside the wrapper's own are refused too.
        let extra = r#"{ "format": "emberline.test-note", "version": 2, "data": {
            "title": "x", "size_mm": 1.0 }, "extra": true }"#;
        assert!(from_json::<Note>(extra).is_err());
    }

    #[test]
    fn rejects_data_with_missing_or_unknown_fields() {
        let missing =
            r#"{ "format": "emberline.test-note", "version": 2, "data": { "title": "x" } }"#;
        let error = from_json::<Note>(missing).unwrap_err();
        assert!(error.to_string().contains("size_mm"), "{error}");

        let unknown = r#"{ "format": "emberline.test-note", "version": 2, "data": {
            "title": "x", "size_mm": 1.0, "colour": "red" } }"#;
        let error = from_json::<Note>(unknown).unwrap_err();
        assert!(error.to_string().contains("colour"), "{error}");
    }

    #[test]
    fn read_file_reports_a_missing_file_by_path() {
        let path = std::env::temp_dir().join("emberline-core-test-no-such-file.json");
        let error = read_file::<Note>(&path).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Io);
        assert!(
            error
                .to_string()
                .contains("emberline-core-test-no-such-file.json"),
            "{error}"
        );
    }

    #[test]
    fn read_file_reads_a_document_and_names_a_bad_one() {
        let dir = std::env::temp_dir();
        let unique = format!("emberline-core-test-{}", std::process::id());

        let good = dir.join(format!("{unique}-good.json"));
        std::fs::write(&good, to_json(&note()).unwrap()).unwrap();
        let read = read_file::<Note>(&good);
        std::fs::remove_file(&good).unwrap();
        assert_eq!(read.unwrap(), note());

        let bad = dir.join(format!("{unique}-bad.json"));
        std::fs::write(&bad, "not json").unwrap();
        let read = read_file::<Note>(&bad);
        std::fs::remove_file(&bad).unwrap();
        let error = read.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        assert!(
            error.to_string().contains(&format!("{unique}-bad.json")),
            "{error}"
        );
    }
}
