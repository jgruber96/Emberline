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
//! profile is expected, or opening a file from a newer version, gives a plain
//! message instead of a list of missing fields. Values sent between the
//! engine and the app (Tauri commands) are the bare `data`, without the
//! wrapper.
//!
//! # What can go wrong, and how it is reported
//!
//! | The text is... | Error | |
//! |---|---|---|
//! | not JSON, not a document, another kind of document, another version | [`Error::Format`] | the file is not what was expected |
//! | the right kind of document, but its contents do not read: a missing or unknown key, a value of the wrong type or out of range | [`Error::Invalid`] | the first such problem, with its line and column (for a value its own type refuses, such as a line interval of zero, the place is just after the value, or the closing brace if the value is the last in its object) |
//! | readable, but inconsistent | [`Error::Invalid`], from the type's own `validate` | every problem, by field |
//!
//! Numbers survive a round trip exactly: the value read back is bit for bit
//! the value written (`serde_json` is built with `float_roundtrip`).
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

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

use crate::APP_NAME;
use crate::error::{Error, Problem, Result};

/// A type that is stored as a JSON document.
///
/// Implement it for anything that is saved to a file of its own; the
/// functions of this module then read and write it with the standard wrapper.
pub trait Document: Serialize + DeserializeOwned {
    /// Identifies the kind of document, such as `emberline.job`. It is an
    /// identifier written into files, not the product's display name, and
    /// stays the same if the product is renamed.
    const FORMAT: &'static str;
    /// The current version of the format. Raise it whenever a change would
    /// make an older build misread the file.
    const VERSION: u32;
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    format: &'a str,
    version: u32,
    data: &'a T,
}

/// The wrapper alone: enough to tell what the document is before its
/// contents are looked at.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    format: String,
    version: u32,
    #[serde(rename = "data")]
    _data: IgnoredAny,
}

/// The wrapper with its contents read as a `T`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    #[serde(rename = "format")]
    _format: IgnoredAny,
    #[serde(rename = "version")]
    _version: IgnoredAny,
    data: T,
}

/// Writes `value` as a document: indented JSON with a final newline.
pub fn to_json<T: Document>(value: &T) -> Result<String> {
    let envelope = EnvelopeRef {
        format: T::FORMAT,
        version: T::VERSION,
        data: value,
    };
    let mut text = serde_json::to_string_pretty(&envelope)
        .map_err(|error| Error::other(format!("writing {}", T::FORMAT), error))?;
    text.push('\n');
    Ok(text)
}

/// Reads a document of type `T` from `text`.
///
/// Fails with [`Error::Format`] if the text is not JSON, is not a document,
/// is a different kind of document, or was written in a version this build
/// does not know; and with [`Error::Invalid`] if it is the right kind of
/// document but its contents cannot be read as a `T`, naming the first
/// problem and where in the text it is. A value that reads is not checked
/// any further here; that is its type's `validate`.
pub fn from_json<T: Document>(text: &str) -> Result<T> {
    let what = T::FORMAT;
    // Some Windows editors put a byte-order mark at the start of a UTF-8
    // file; a file the owner edited by hand should still load.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);

    // First the wrapper alone, so that the wrong kind of file is called that
    // and not blamed for the fields it lacks.
    let header: Header = serde_json::from_str(text).map_err(|error| Error::format(what, error))?;
    if header.format != T::FORMAT {
        return Err(Error::format(
            what,
            // Worded without "a" or "an" before the name, which would be
            // wrong for one or the other format.
            format!("its format is {}, not {}", header.format, T::FORMAT),
        ));
    }
    if header.version > T::VERSION {
        return Err(Error::format(
            what,
            format!(
                "it is format version {}, written by a newer {APP_NAME}; this one reads up to \
                 version {}",
                header.version,
                T::VERSION
            ),
        ));
    }
    if header.version < T::VERSION {
        // There are no older versions yet. When there are, they are migrated
        // here, before the data is decoded.
        return Err(Error::format(
            what,
            format!(
                "format version {} is not supported; this {APP_NAME} reads version {}",
                header.version,
                T::VERSION
            ),
        ));
    }

    // Then the contents, read from the text itself so that a problem is
    // reported with its line and column.
    let envelope: Envelope<T> = serde_json::from_str(text).map_err(|error| Error::Invalid {
        what: what.to_owned(),
        problems: vec![Problem {
            field: String::new(),
            message: error.to_string(),
        }],
    })?;
    Ok(envelope.data)
}

/// Reads a document of type `T` from the file at `path`.
pub fn read_file<T: Document>(path: impl AsRef<Path>) -> Result<T> {
    let path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|error| Error::io(path, error))?;
    // Say which file the trouble is in.
    from_json(&text).map_err(|error| match error {
        Error::Format { what, detail } => Error::Format {
            what,
            detail: format!("{}: {detail}", path.display()),
        },
        Error::Invalid { what, problems } => Error::Invalid {
            what: format!("{what} in {}", path.display()),
            problems,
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
            "cannot read emberline.test-note: its format is emberline.job, not emberline.test-note"
        );
    }

    #[test]
    fn rejects_a_newer_version_with_a_plain_message() {
        let error = from_json::<Note>(&document("emberline.test-note", 3)).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Format);
        // The product is named from the one constant, not spelled here.
        assert_eq!(
            error.to_string(),
            format!(
                "cannot read emberline.test-note: it is format version 3, written by a newer \
                 {APP_NAME}; this one reads up to version 2"
            )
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

    /// The right kind of document with the wrong contents is invalid input,
    /// not an unreadable file, and the problem is located in the text.
    #[test]
    fn contents_that_do_not_read_are_invalid_and_located() {
        let missing =
            r#"{ "format": "emberline.test-note", "version": 2, "data": { "title": "x" } }"#;
        let error = from_json::<Note>(missing).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(
            error.to_string(),
            "invalid emberline.test-note: missing field `size_mm` at line 1 column 73"
        );

        let unknown = "{ \"format\": \"emberline.test-note\", \"version\": 2, \"data\": {\n  \
                       \"title\": \"x\",\n  \"size_mm\": 1.0,\n  \"colour\": \"red\" } }";
        let error = from_json::<Note>(unknown).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        let message = error.to_string();
        assert!(message.contains("unknown field `colour`"), "{message}");
        assert!(message.contains("at line 4 column"), "{message}");

        let wrong_type = r#"{ "format": "emberline.test-note", "version": 2,
            "data": { "title": 7, "size_mm": 1.0 } }"#;
        let error = from_json::<Note>(wrong_type).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert!(error.to_string().contains("expected a string"), "{error}");
    }

    /// A value that a type refuses while it is being read (a line interval of
    /// zero) is invalid input too, with its place in the text.
    #[test]
    fn a_value_out_of_range_is_invalid_and_located() {
        #[derive(Debug, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Pitch {
            line_interval_mm: crate::units::LineInterval,
        }
        impl Document for Pitch {
            const FORMAT: &'static str = "emberline.test-pitch";
            const VERSION: u32 = 1;
        }

        let text = "{\n  \"format\": \"emberline.test-pitch\",\n  \"version\": 1,\n  \"data\": \
                    {\n    \"line_interval_mm\": 0\n  }\n}\n";
        let error = from_json::<Pitch>(text).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        assert_eq!(error.problems().len(), 1);
        // A value its own type refuses is located by where the reader is
        // when the refusal reaches it. The value here is the last in its
        // object, and that is the closing brace (line 6), not the value
        // (line 5).
        assert_eq!(
            error.to_string(),
            "invalid emberline.test-pitch: invalid line interval: must be greater than zero at \
             line 6 column 3"
        );

        // With something after it in the object, it is the value itself.
        let text = "{\n  \"format\": \"emberline.test-pitch\",\n  \"version\": 1,\n  \"data\": \
                    {\n    \"line_interval_mm\": 0,\n    \"more\": 1\n  }\n}\n";
        let error = from_json::<Pitch>(text).unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid emberline.test-pitch: invalid line interval: must be greater than zero at \
             line 5 column 25"
        );
    }

    /// Without `float_roundtrip`, about one double in ten comes back from
    /// JSON one unit in the last place away from what was written.
    #[test]
    fn numbers_round_trip_exactly() {
        let awkward = [
            43.160_521_224_220_204,
            0.1 + 0.2,
            1.0 / 3.0,
            0.08 * 1250.0,
            276.460_153_515_901_77,
            5e-324,
            1.797_693_134_862_315_7e308,
            123_456_789.123_456_79,
            0.000_123_456_789_012_345_67,
        ];
        // And a deterministic spread of ordinary values.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let spread = (0..20_000).map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64 * 1000.0
        });
        for value in awkward.into_iter().chain(spread) {
            let written = to_json(&Note {
                title: String::new(),
                size_mm: value,
            })
            .unwrap();
            let read = from_json::<Note>(&written).unwrap();
            assert_eq!(
                read.size_mm.to_bits(),
                value.to_bits(),
                "{value:e} was written as {written} and read back as {:e}",
                read.size_mm
            );
        }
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

        // A document whose contents do not read names its file as well.
        let wrong = dir.join(format!("{unique}-wrong.json"));
        let text = to_json(&note())
            .unwrap()
            .replace("\"size_mm\"", "\"size_cm\"");
        std::fs::write(&wrong, text).unwrap();
        let read = read_file::<Note>(&wrong);
        std::fs::remove_file(&wrong).unwrap();
        let error = read.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid);
        let message = error.to_string();
        assert!(
            message.contains(&format!("{unique}-wrong.json")),
            "{message}"
        );
        assert!(message.contains("size_cm"), "{message}");
    }
}
