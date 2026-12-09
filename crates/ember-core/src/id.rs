//! Identifiers for things that are referred to by key: laser modules and
//! materials.
//!
//! The logbook holds one entry per material, module and operation, and a job
//! names its module, so both need a key that survives a display name being
//! edited. The two id types are distinct so that a function taking both
//! cannot have its arguments swapped unnoticed.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Longest identifier accepted, in characters.
pub const MAX_ID_LENGTH: usize = 64;

/// Checks the shape shared by every identifier: 1 to [`MAX_ID_LENGTH`]
/// characters, lower-case ASCII letters, digits and hyphens, starting and
/// ending with a letter or digit.
fn check_id(what: &str, text: &str) -> Result<()> {
    let edge_ok = |c: Option<char>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let body_ok = text
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if text.len() <= MAX_ID_LENGTH
        && body_ok
        && edge_ok(text.chars().next())
        && edge_ok(text.chars().next_back())
    {
        Ok(())
    } else {
        Err(Error::invalid(
            what,
            "",
            format!(
                "{text:?} must be 1 to {MAX_ID_LENGTH} lower-case letters, digits or hyphens, \
                 starting and ending with a letter or digit"
            ),
        ))
    }
}

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident, $what:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Wraps `text` after checking its shape: 1 to 64 lower-case
            /// ASCII letters, digits and hyphens, starting and ending with a
            /// letter or digit.
            pub fn new(text: impl Into<String>) -> Result<Self> {
                let text = text.into();
                check_id($what, &text)?;
                Ok(Self(text))
            }

            /// The identifier as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl FromStr for $name {
            type Err = Error;

            fn from_str(text: &str) -> Result<Self> {
                Self::new(text)
            }
        }

        impl TryFrom<String> for $name {
            type Error = Error;

            fn try_from(text: String) -> Result<Self> {
                Self::new(text)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

id_type!(
    /// Identifies a laser module within a machine profile, such as `blue-20w`.
    ModuleId,
    "module id"
);

id_type!(
    /// Identifies a material, such as `black-acrylic`. The logbook keys its
    /// entries on it, so it stays the same when the display name is edited.
    MaterialId,
    "material id"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_well_formed_ids() {
        for good in [
            "a",
            "7",
            "wood",
            "blue-20w",
            "black-acrylic",
            "a-b-c-1",
            &"x".repeat(64),
        ] {
            assert!(ModuleId::new(good).is_ok(), "{good:?} was rejected");
            assert!(MaterialId::new(good).is_ok(), "{good:?} was rejected");
        }
    }

    #[test]
    fn rejects_malformed_ids() {
        let too_long = "x".repeat(65);
        for bad in [
            "", " ", "Wood", "blue 20w", "-wood", "wood-", "wood_oak", "café", &too_long,
        ] {
            assert!(ModuleId::new(bad).is_err(), "{bad:?} was accepted");
            assert!(MaterialId::new(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn the_error_names_the_kind_of_id() {
        let error = MaterialId::new("Bad Id").unwrap_err();
        assert!(
            error.to_string().starts_with("invalid material id:"),
            "{error}"
        );
        let error = ModuleId::new("").unwrap_err();
        assert!(
            error.to_string().starts_with("invalid module id:"),
            "{error}"
        );
    }

    #[test]
    fn text_round_trips() {
        let id: ModuleId = "blue-20w".parse().unwrap();
        assert_eq!(id.as_str(), "blue-20w");
        assert_eq!(id.to_string(), "blue-20w");
        assert_eq!(id.as_ref(), "blue-20w");
        assert_eq!(String::from(id.clone()), "blue-20w");
        assert_eq!(ModuleId::try_from("blue-20w".to_owned()).unwrap(), id);
    }

    #[test]
    fn serializes_as_a_string_and_validates_on_the_way_in() {
        let id = MaterialId::new("black-acrylic").unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), r#""black-acrylic""#);
        assert_eq!(
            serde_json::from_str::<MaterialId>(r#""black-acrylic""#).unwrap(),
            id
        );
        assert!(serde_json::from_str::<MaterialId>(r#""Black Acrylic""#).is_err());
    }
}
