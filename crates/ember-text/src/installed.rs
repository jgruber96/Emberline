//! The fonts installed on a computer, as Emberline offers them.
//!
//! The bundled fonts ([`crate::bundled`]) give the same lettering on any
//! computer. An installed font is whatever the computer has, so a job set
//! in one names it the way a person would, by its family and style
//! ([`InstalledName`]), and is set again only where a font of that name is
//! installed.
//!
//! This module never opens a file or knows where fonts are kept: that is
//! the business of whoever calls it (`emberline-fonts`, for the command
//! line and the app). It is handed each file's name and bytes, reads them
//! through the same parser as every other font ([`Font::faces`]), and keeps
//! a [`Catalogue`]:
//!
//! - **A collection** (`.ttc`, `.otc`) offers each of its faces, by its
//!   number in the file.
//! - **A variable font** is offered once, at the regular weight (400) if
//!   its weight axis reaches it and otherwise at its own default; the style
//!   it is offered under is the weight it is set at. Its other axes stay at
//!   their defaults.
//! - **A file that is not read**, a bitmap font, a PostScript Type 1 font
//!   or a web font, and a font file the parser refuses, is listed with the
//!   reason ([`Refused`]), so that a person can see why a font they have is
//!   not offered.
//!
//! Two files that offer the same family and style give one choice: the
//! first met.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};

use crate::font::{FaceInfo, Font, WEIGHT, weight_name};

/// What an installed font is called, which is what a job records of it:
/// the same name finds the same font on another computer, if it is there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstalledName {
    /// The family, such as `Segoe Script`.
    pub family: String,
    /// The style within it, such as `Regular` or `Bold Italic`.
    pub style: String,
}

impl InstalledName {
    /// The name as a person reads it: `Segoe Script Regular`.
    pub fn label(&self) -> String {
        if self.style.is_empty() {
            self.family.clone()
        } else {
            format!("{} {}", self.family, self.style)
        }
    }

    /// Whether `other` names the same font: capitals and the spaces round
    /// the names make no difference.
    pub fn same_as(&self, other: &InstalledName) -> bool {
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        same(&self.family, &other.family) && same(&self.style, &other.style)
    }
}

/// One installed font Emberline offers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Installed {
    /// What it is called.
    pub name: InstalledName,
    /// The file it is in, as the caller named it: a path, usually.
    pub file: String,
    /// Which face of the file: 0 unless the file is a collection.
    pub face: u32,
    /// The weight it is set at: 400 is regular, 700 bold.
    pub weight: f64,
    /// Whether it is italic or oblique.
    pub italic: bool,
    /// Whether it is a variable font, set at [`Installed::weight`].
    pub variable: bool,
}

/// A font file that is not offered, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refused {
    /// The file, as the caller named it.
    pub file: String,
    /// Why, as a sentence without its full stop.
    pub reason: String,
}

/// The ends of the names of the font files that are read.
pub const READ: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// The weight a variable font is offered at, if its weight axis reaches it.
pub const REGULAR: f64 = 400.0;

/// Whether a file of this name is a font file that is read, by the end of
/// its name.
pub fn is_read(file: &str) -> bool {
    extension(file).is_some_and(|end| READ.contains(&end.as_str()))
}

/// Why a file of this name is a font that is not read, or `None` if it is
/// read or is no font at all.
pub fn not_read(file: &str) -> Option<&'static str> {
    Some(match extension(file)?.as_str() {
        "fon" | "fnt" => {
            "a bitmap font: its letters are dots of one size, with no outlines to engrave"
        }
        "pfb" | "pfm" | "afm" => {
            "a PostScript Type 1 font, which is not read; an OpenType version of it is"
        }
        "woff" | "woff2" => {
            "a web font, which is not read; the TrueType or OpenType file it was made from is"
        }
        "dfont" => "a Mac font suitcase, which is not read",
        _ => return None,
    })
}

fn extension(file: &str) -> Option<String> {
    let name = file.rsplit(['/', '\\']).next()?;
    let (_, end) = name.rsplit_once('.')?;
    Some(end.to_lowercase())
}

/// The weight a face is offered at: a variable font's regular weight if
/// its axis reaches it, otherwise the weight it states or its default.
fn offered_weight(info: &FaceInfo) -> f64 {
    match info.axes.iter().find(|axis| axis.tag == WEIGHT) {
        Some(axis) if (axis.min..=axis.max).contains(&REGULAR) => REGULAR,
        Some(axis) => axis.default,
        None => f64::from(info.weight),
    }
}

/// The style a variable font is offered under: the weight it is set at.
fn variable_style(weight: f64, italic: bool) -> String {
    match (weight_name(weight), italic) {
        (name, false) => name,
        (name, true) if name == "Regular" => "Italic".to_owned(),
        (name, true) => format!("{name} Italic"),
    }
}

/// Every installed font found, and every font file that was not offered.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Catalogue {
    /// What is offered, by family, then lighter before heavier, upright
    /// before italic.
    pub fonts: Vec<Installed>,
    /// What is not, by file.
    pub refused: Vec<Refused>,
}

impl Catalogue {
    /// An empty catalogue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds what the font file `file` offers, read from `bytes`; or, if
    /// nothing in it can be used, the reason.
    pub fn add_file(&mut self, file: &str, bytes: &[u8]) {
        let faces = match Font::faces(bytes) {
            Ok(faces) => faces,
            Err(error) => {
                let reason = match error {
                    Error::Format { detail, .. } => detail,
                    other => other.to_string(),
                };
                self.refuse(file, reason);
                return;
            }
        };
        for info in faces {
            let variable = !info.axes.is_empty();
            let weight = offered_weight(&info);
            let style = if variable && info.axes.iter().any(|axis| axis.tag == WEIGHT) {
                variable_style(weight, info.italic)
            } else {
                info.style.clone()
            };
            let name = InstalledName {
                family: info.family.clone(),
                style,
            };
            if self.find(&name).is_some() {
                continue;
            }
            self.fonts.push(Installed {
                name,
                file: file.to_owned(),
                face: info.face,
                weight,
                italic: info.italic,
                variable,
            });
        }
    }

    /// Lists `file` as not offered, for `reason`.
    pub fn refuse(&mut self, file: &str, reason: impl Into<String>) {
        self.refused.push(Refused {
            file: file.to_owned(),
            reason: reason.into(),
        });
    }

    /// Puts the fonts in the order they are offered, and the refused files
    /// in the order of their names. Call once everything is added.
    pub fn sort(&mut self) {
        self.fonts.sort_by(|a, b| {
            a.name
                .family
                .to_lowercase()
                .cmp(&b.name.family.to_lowercase())
                .then(a.weight.total_cmp(&b.weight))
                .then(a.italic.cmp(&b.italic))
                .then(a.name.style.cmp(&b.name.style))
        });
        self.refused.sort_by(|a, b| a.file.cmp(&b.file));
    }

    /// The installed font called `name`.
    pub fn find(&self, name: &InstalledName) -> Option<&Installed> {
        self.fonts.iter().find(|font| font.name.same_as(name))
    }

    /// The installed font a person means by `text`: its full name
    /// (`Segoe Script Bold`), or its family (`Segoe Script`), which is its
    /// style called Regular, or else its upright face of weight 400, or else
    /// its first. Capitals and spaces round it make no difference.
    pub fn named(&self, text: &str) -> Option<&Installed> {
        let wanted = text.trim().to_lowercase();
        if let Some(font) = self
            .fonts
            .iter()
            .find(|font| font.name.label().to_lowercase() == wanted)
        {
            return Some(font);
        }
        let family: Vec<&Installed> = self
            .fonts
            .iter()
            .filter(|font| font.name.family.to_lowercase() == wanted)
            .collect();
        family
            .iter()
            .find(|font| font.name.style.eq_ignore_ascii_case("regular"))
            .or_else(|| {
                family
                    .iter()
                    .find(|font| !font.italic && font.weight == REGULAR)
            })
            .or_else(|| family.first())
            .copied()
    }
}

impl Installed {
    /// The font, from the bytes of its file, set as it is offered.
    pub fn font(&self, bytes: Vec<u8>) -> Result<Font> {
        let font = Font::from_bytes(bytes, self.face)?;
        if font.axis(WEIGHT).is_some() {
            font.with_weight(self.weight)
        } else {
            Ok(font)
        }
    }

    /// What kind of font it is, for a list: `variable, set at Regular`.
    pub fn kind(&self) -> Option<String> {
        self.variable
            .then(|| format!("variable, set at {}", weight_name(self.weight)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundled;
    use crate::testfont::{TestFont, blocks};

    fn font(family: &'static str, style: &'static str) -> Vec<u8> {
        TestFont {
            family,
            style,
            ..blocks()
        }
        .build()
    }

    fn name(family: &str, style: &str) -> InstalledName {
        InstalledName {
            family: family.to_owned(),
            style: style.to_owned(),
        }
    }

    #[test]
    fn a_font_file_offers_its_family_and_style() {
        let mut catalogue = Catalogue::new();
        catalogue.add_file(r"C:\Fonts\blocks.ttf", &font("Blocks", "Bold"));
        catalogue.sort();
        let [blocks] = catalogue.fonts.as_slice() else {
            panic!("{catalogue:?}");
        };
        assert_eq!(blocks.name, name("Blocks", "Bold"));
        assert_eq!(blocks.name.label(), "Blocks Bold");
        assert_eq!(
            (blocks.file.as_str(), blocks.face),
            (r"C:\Fonts\blocks.ttf", 0)
        );
        assert!(!blocks.variable && blocks.kind().is_none());
        assert!(catalogue.refused.is_empty());
        // Set from its file, it is the font that was offered.
        let set = blocks.font(font("Blocks", "Bold")).unwrap();
        assert_eq!(set.family(), "Blocks");
    }

    #[test]
    fn a_collection_offers_each_of_its_faces() {
        let (regular, italic) = (font("Blocks", "Regular"), font("Blocks", "Italic"));
        let file = ember_fixtures::font_files::collection(&[&regular, &italic]).unwrap();
        let mut catalogue = Catalogue::new();
        catalogue.add_file("blocks.ttc", &file);
        catalogue.sort();
        let offered: Vec<(String, u32)> = catalogue
            .fonts
            .iter()
            .map(|font| (font.name.label(), font.face))
            .collect();
        assert_eq!(
            offered,
            [
                ("Blocks Italic".to_owned(), 1),
                ("Blocks Regular".to_owned(), 0)
            ]
        );
        // Each face is set from the same file.
        let italic = catalogue.find(&name("Blocks", "Italic")).unwrap();
        assert_eq!(italic.font(file.clone()).unwrap().info().face, 1);
    }

    #[test]
    fn a_variable_font_is_offered_once_at_the_regular_weight() {
        // Montserrat's file starts at its thinnest; offered, it is Regular.
        let montserrat = bundled::find("montserrat").unwrap();
        let mut catalogue = Catalogue::new();
        catalogue.add_file("Montserrat[wght].ttf", montserrat.bytes());
        let [offered] = catalogue.fonts.as_slice() else {
            panic!("{catalogue:?}");
        };
        assert_eq!(offered.name, name("Montserrat", "Regular"));
        assert!(offered.variable);
        assert_eq!(offered.weight, REGULAR);
        assert_eq!(offered.kind().as_deref(), Some("variable, set at Regular"));
        let set = offered.font(montserrat.bytes().to_vec()).unwrap();
        assert_eq!(set.weight(), REGULAR);
        // An italic one is offered as Italic.
        assert_eq!(variable_style(REGULAR, true), "Italic");
        assert_eq!(variable_style(700.0, true), "Bold Italic");
    }

    #[test]
    fn what_cannot_be_read_is_refused_with_the_reason() {
        let mut catalogue = Catalogue::new();
        catalogue.add_file("broken.ttf", b"not a font at all");
        assert_eq!(catalogue.refused.len(), 1);
        assert_eq!(catalogue.refused[0].file, "broken.ttf");
        assert!(!catalogue.refused[0].reason.is_empty());
        assert!(catalogue.fonts.is_empty());
        // Kinds of font that are not read are known by their names.
        assert!(
            not_read(r"C:\Windows\Fonts\SERIFE.FON")
                .unwrap()
                .starts_with("a bitmap font")
        );
        assert!(not_read("Garamond.pfb").unwrap().contains("Type 1"));
        assert!(not_read("inter.woff2").unwrap().starts_with("a web font"));
        assert_eq!(not_read("desktop.ini"), None);
        assert_eq!(not_read("arial.ttf"), None);
        assert!(is_read("ARIAL.TTF") && is_read("/usr/share/fonts/x.otc"));
        assert!(!is_read("arial") && !is_read("fonts.ttf.bak"));
    }

    #[test]
    fn the_same_font_twice_is_offered_once_and_fonts_are_found_by_name() {
        let mut catalogue = Catalogue::new();
        catalogue.add_file("system/blocks.ttf", &font("Blocks", "Regular"));
        catalogue.add_file("user/blocks.ttf", &font("Blocks", "Regular"));
        catalogue.add_file("user/blocks-bold.ttf", &font("Blocks", "Bold"));
        catalogue.add_file("user/aardvark.ttf", &font("Aardvark", "Regular"));
        catalogue.sort();
        let offered: Vec<String> = catalogue
            .fonts
            .iter()
            .map(|font| font.name.label())
            .collect();
        // The test font states one weight for every style, so Bold sorts by
        // its name after Regular here.
        assert_eq!(
            offered,
            ["Aardvark Regular", "Blocks Bold", "Blocks Regular"]
        );
        assert_eq!(
            catalogue.find(&name("Blocks", "Regular")).unwrap().file,
            "system/blocks.ttf"
        );
        // By full name or by family, which means its regular style.
        assert_eq!(catalogue.named("blocks bold").unwrap().name.style, "Bold");
        assert_eq!(catalogue.named(" Blocks ").unwrap().name.style, "Regular");
        assert!(catalogue.named("Blocks Black").is_none());
        assert!(name("Blocks", "Regular").same_as(&name(" blocks", "REGULAR ")));
        assert!(!name("Blocks", "Regular").same_as(&name("Blocks", "Bold")));
    }
}
