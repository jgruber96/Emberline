//! The font a job is set in: a bundled one, or one installed on the
//! computer (decision 32).
//!
//! A bundled font is part of Emberline, so a job set in one gives the same
//! lettering on any computer. An installed font is not: the draft records
//! it by family and style ([`InstalledName`]), and it is set again only
//! where a font of that name is installed. Where none is, the job's check
//! says so plainly, naming the font ([`missing`]).
//!
//! This crate never opens a file. Whoever runs the job hands it the fonts
//! of the computer through [`InstalledFonts`]; `emberline-fonts` is the one
//! the command line and the app use.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_text::font::Font;
pub use ember_text::installed::InstalledName;

/// The font a draft names.
///
/// In JSON a bundled font is its id, as it always was, and an installed font
/// is its name: `"montserrat"`, or `{"family": "Segoe Script", "style":
/// "Regular"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FontName {
    /// A bundled font, by its id: the same on every computer.
    Bundled(String),
    /// A font installed on the computer the job was made on.
    Installed(InstalledName),
}

impl Default for FontName {
    fn default() -> Self {
        FontName::Bundled(ember_text::bundled::default().id.to_owned())
    }
}

impl FontName {
    /// The font as a person reads its name.
    pub fn label(&self) -> String {
        match self {
            FontName::Bundled(id) => {
                bundled(id).map_or_else(|| id.clone(), |font| font.family.to_owned())
            }
            FontName::Installed(name) => name.label(),
        }
    }

    /// Whether the font is installed rather than bundled.
    pub fn is_installed(&self) -> bool {
        matches!(self, FontName::Installed(_))
    }
}

/// The bundled font whose id is exactly `id`.
fn bundled(id: &str) -> Option<&'static ember_text::bundled::Bundled> {
    ember_text::bundled::ALL.iter().find(|font| font.id == id)
}

/// The fonts installed on the computer a job is run on.
pub trait InstalledFonts: Send + Sync + std::fmt::Debug {
    /// The installed font called `name`, set as Emberline offers it, or
    /// `Ok(None)` if no font of that name is installed. An error is a font
    /// that is there and cannot be read.
    fn font(&self, name: &InstalledName) -> Result<Option<Font>>;
}

/// A computer with no fonts installed, or none that are looked at: for
/// tests, and for work that sets no text.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoInstalledFonts;

impl InstalledFonts for NoInstalledFonts {
    fn font(&self, _: &InstalledName) -> Result<Option<Font>> {
        Ok(None)
    }
}

/// What the check says of a job set in an installed font that this
/// computer does not have.
pub fn missing(name: &InstalledName) -> String {
    format!(
        "the job is set in {}, a font installed on the computer it was made on, and this \
         computer has no font of that name; install it, or choose another font",
        name.label()
    )
}

/// What the check says of `error`, an error setting a draft's font: its
/// first problem's message, or the error itself.
pub fn problem_of(error: Error) -> String {
    match error.problems().first() {
        Some(problem) => problem.message.clone(),
        None => error.to_string(),
    }
}

/// The font `name` names.
///
/// Fails with [`Error::Invalid`] on the field `font` for a bundled id that
/// is not one, and for an installed font this computer does not have.
pub fn font_of(name: &FontName, installed: &dyn InstalledFonts) -> Result<Font> {
    match name {
        FontName::Bundled(id) => bundled(id)
            .ok_or_else(|| {
                Error::invalid(
                    "text",
                    "font",
                    format!("{id:?} is not one of the bundled fonts"),
                )
            })?
            .font(),
        FontName::Installed(wanted) => installed
            .font(wanted)?
            .ok_or_else(|| Error::invalid("text", "font", missing(wanted))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer with one font installed: Pacifico, under another name.
    #[derive(Debug)]
    struct OneFont;

    impl InstalledFonts for OneFont {
        fn font(&self, name: &InstalledName) -> Result<Option<Font>> {
            (name.family == "Handwriting")
                .then(|| ember_text::bundled::find("pacifico").unwrap().font())
                .transpose()
        }
    }

    fn installed(family: &str) -> FontName {
        FontName::Installed(InstalledName {
            family: family.to_owned(),
            style: "Regular".to_owned(),
        })
    }

    #[test]
    fn a_bundled_font_is_its_id_and_an_installed_one_its_name() {
        let bundled: FontName = serde_json::from_str(r#""montserrat""#).unwrap();
        assert_eq!(bundled, FontName::Bundled("montserrat".to_owned()));
        assert_eq!(bundled.label(), "Montserrat");
        let recorded = serde_json::to_string(&installed("Segoe Script")).unwrap();
        assert_eq!(recorded, r#"{"family":"Segoe Script","style":"Regular"}"#);
        let read: FontName = serde_json::from_str(&recorded).unwrap();
        assert_eq!(read, installed("Segoe Script"));
        assert!(read.is_installed() && !bundled.is_installed());
        assert_eq!(read.label(), "Segoe Script Regular");
        // A name with a key it does not have is not a font.
        assert!(serde_json::from_str::<FontName>(r#"{"family":"A","style":"B","x":1}"#).is_err());
        assert!(serde_json::from_str::<FontName>("7").is_err());
    }

    #[test]
    fn an_installed_font_is_set_where_it_is_installed_and_named_where_it_is_not() {
        assert!(font_of(&installed("Handwriting"), &OneFont).is_ok());
        let error = font_of(&installed("Segoe Script"), &OneFont).unwrap_err();
        assert!(
            error.to_string().contains("Segoe Script Regular"),
            "{error}"
        );
        assert!(
            error
                .to_string()
                .contains("install it, or choose another font"),
            "{error}"
        );
        // Nowhere, on a computer whose fonts are not looked at.
        assert!(font_of(&installed("Handwriting"), &NoInstalledFonts).is_err());
        // A bundled font is the same everywhere.
        assert!(font_of(&FontName::default(), &NoInstalledFonts).is_ok());
        let unknown = font_of(&FontName::Bundled("comic".to_owned()), &OneFont).unwrap_err();
        assert!(unknown.to_string().contains("not one of the bundled fonts"));
    }
}
