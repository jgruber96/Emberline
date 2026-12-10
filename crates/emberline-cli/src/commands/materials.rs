//! `emberline-cli materials`: the built-in materials, and the do-not-laser
//! list (brief section 5).

use std::fmt::Write as _;

use serde::Serialize;

use ember_core::error::Result;
use ember_core::material::Material;
use ember_core::safety::{self, DoNotLaser, Source};

use crate::context::{Context, print_json};

/// The arguments of `materials`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Debug, clap::Subcommand)]
enum Action {
    /// List the built-in materials (what `materials` does by itself)
    List,
    /// Ask whether a material is on the do-not-laser list
    ///
    /// Matches the name against the list of materials that published
    /// sources say not to laser. A name that matches nothing has not been
    /// cleared: never laser a material you cannot identify.
    Check {
        /// The material's name, as it is written on its label
        name: String,
    },
    /// Show the do-not-laser list, with its sources
    DoNotLaser,
}

/// Runs `materials`.
pub fn run(args: &Args, context: &Context) -> Result<()> {
    match &args.action {
        None | Some(Action::List) => {
            let materials = Material::builtin();
            if context.json {
                print_json(&materials)
            } else {
                crate::context::print_text(&table(&materials));
                Ok(())
            }
        }
        Some(Action::Check { name }) => {
            if !name.chars().any(char::is_alphanumeric) {
                return Err(ember_core::error::Error::invalid(
                    "arguments",
                    "name",
                    "give the material's name, as it is written on its label",
                ));
            }
            let matches = safety::check(name);
            if context.json {
                print_json(&Checked {
                    name,
                    do_not_laser: !matches.is_empty(),
                    matches,
                })
            } else {
                crate::context::print_text(&checked(name, &matches));
                Ok(())
            }
        }
        Some(Action::DoNotLaser) => {
            if context.json {
                print_json(&Whole {
                    sources_read: safety::SOURCES_READ,
                    materials: &safety::DO_NOT_LASER,
                    sources: &safety::SOURCES,
                })
            } else {
                crate::context::print_text(&whole_list());
                Ok(())
            }
        }
    }
}

/// What `materials check` reports as JSON.
#[derive(Debug, Serialize)]
struct Checked<'a> {
    name: &'a str,
    do_not_laser: bool,
    matches: Vec<&'static DoNotLaser>,
}

/// What `materials do-not-laser` reports as JSON.
#[derive(Debug, Serialize)]
struct Whole {
    sources_read: &'static str,
    materials: &'static [DoNotLaser],
    sources: &'static [Source],
}

/// The widest a line of text may be.
const WIDTH: usize = 78;

/// `text` broken into lines of at most [`WIDTH`] characters, each indented
/// by `indent` spaces, with a line break after the last.
pub(crate) fn wrapped(text: &str, indent: usize) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && indent + line.chars().count() + 1 + word.chars().count() > WIDTH {
            let _ = writeln!(out, "{:indent$}{line}", "");
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        let _ = writeln!(out, "{:indent$}{line}", "");
    }
    out
}

/// One source in a line: who published it, its title, and its date.
fn cited(source: &Source) -> String {
    let mut text = format!("{}, \"{}\"", source.publisher, source.title);
    if !source.dated.is_empty() {
        let _ = write!(text, ", {}", source.dated);
    }
    text
}

/// One entry of the list as text: its danger, its note, and its sources.
fn entry_text(entry: &DoNotLaser, indent: usize) -> String {
    let mut text = wrapped(entry.danger, indent);
    if !entry.note.is_empty() {
        text.push_str(&wrapped(entry.note, indent));
    }
    let sources: Vec<String> = entry.sources().map(cited).collect();
    text.push_str(&wrapped(
        &format!("Sources: {}.", sources.join("; ")),
        indent,
    ));
    text
}

/// The answer of `materials check`, for a person to read.
fn checked(name: &str, matches: &[&DoNotLaser]) -> String {
    if matches.is_empty() {
        return wrapped(
            &format!(
                "{name}: not on the do-not-laser list. That does not clear it: the list matches \
                 names, and a material you cannot identify should not be lasered at all."
            ),
            0,
        );
    }
    let mut text = format!("{name}: DO NOT LASER\n");
    for entry in matches {
        let _ = writeln!(text, "  {}", entry.name);
        text.push_str(&entry_text(entry, 4));
    }
    text.push_str(&wrapped(
        "What each source says is set out in docs/do-not-laser.md.",
        0,
    ));
    text
}

/// The whole list, for a person to read.
fn whole_list() -> String {
    let mut text = wrapped(
        &format!(
            "Do not laser: {} kinds of material that published sources say not to put under a \
             laser. A name that matches none of them has not been cleared: never laser a \
             material you cannot identify.",
            safety::DO_NOT_LASER.len()
        ),
        0,
    );
    for entry in &safety::DO_NOT_LASER {
        let _ = writeln!(text, "\n{}", entry.name);
        text.push_str(&wrapped(entry.danger, 2));
        if !entry.note.is_empty() {
            text.push_str(&wrapped(entry.note, 2));
        }
        text.push_str(&wrapped(
            &format!("Matched by: {}.", entry.names.join(", ")),
            2,
        ));
        text.push_str(&wrapped(
            &format!("Sources: {}.", entry.sources.join(", ")),
            2,
        ));
    }
    let _ = writeln!(text, "\nSources, read on {}", safety::SOURCES_READ);
    let width = safety::SOURCES
        .iter()
        .map(|source| source.id.len())
        .max()
        .unwrap_or(0);
    let indent = 2 + width + 2;
    for source in &safety::SOURCES {
        // The citation, wrapped to the right of the keys; the key goes in
        // the margin of its first line.
        let citation = wrapped(&cited(source), indent);
        let _ = write!(text, "  {:<width$}  {}", source.id, &citation[indent..]);
        let _ = writeln!(text, "{:indent$}{}", "", source.url);
    }
    text.push_str(&wrapped(
        "What each source says, where they disagree, and what was left off the list are in \
         docs/do-not-laser.md.",
        0,
    ));
    text
}

/// The materials as a table for a person to read.
fn table(materials: &[Material]) -> String {
    let lasers = |material: &Material| {
        material
            .lasers
            .iter()
            .map(|kind| kind.label())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let rows: Vec<[String; 6]> = materials
        .iter()
        .map(|material| {
            [
                material.id.to_string(),
                material.name.clone(),
                material.family.label().to_owned(),
                material.burn_result.label().to_owned(),
                lasers(material),
                material.notes.clone(),
            ]
        })
        .collect();
    let header = ["ID", "NAME", "FAMILY", "BURNS", "LASERS", "NOTES"];

    // Every column but the last is padded to its widest entry.
    let mut widths = header.map(str::len);
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }

    let mut text = String::new();
    let mut line = |cells: [&str; 6]| {
        let mut out = String::new();
        for (index, (cell, width)) in cells.iter().zip(widths).enumerate() {
            if index + 1 == cells.len() {
                out.push_str(cell);
            } else {
                let _ = write!(out, "{cell:<width$}  ");
            }
        }
        let _ = writeln!(text, "{}", out.trim_end());
    };
    line(header);
    for row in &rows {
        line(row.each_ref().map(String::as_str));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_lists_every_builtin_material() {
        let text = table(&Material::builtin());
        let expected = "\
ID             NAME           FAMILY                  BURNS  LASERS                NOTES
powder-coat    Powder coat    Powder coat             light  blue diode            The coating is removed and bare metal shows.
wood           Wood           Wood                    dark   blue diode
slate          Slate          Slate, stone and glass  light  blue diode
stone          Stone          Slate, stone and glass  light  blue diode
glass          Glass          Slate, stone and glass  light  blue diode            May need a coating before it will mark.
leather        Leather        Leather                 dark   blue diode
black-acrylic  Black acrylic  Acrylic                 light  blue diode, infrared  Marks pale. Other colours of acrylic burn differently.
";
        assert_eq!(text, expected);
    }

    #[test]
    fn an_empty_list_is_just_the_header() {
        assert_eq!(table(&[]), "ID  NAME  FAMILY  BURNS  LASERS  NOTES\n");
    }

    #[test]
    fn text_is_wrapped_to_the_width_with_its_indent() {
        let text = wrapped(&"word ".repeat(40), 4);
        assert!(text.lines().count() > 2, "{text}");
        for line in text.lines() {
            assert!(line.starts_with("    w"), "{line:?}");
            assert!(line.chars().count() <= WIDTH, "{line:?}");
            assert_eq!(line, line.trim_end());
        }
        assert_eq!(wrapped("short", 2), "  short\n");
        assert_eq!(wrapped("", 2), "");
        // A word longer than a line stands on its own.
        let long = "x".repeat(100);
        assert_eq!(
            wrapped(&format!("a {long} b"), 0),
            format!("a\n{long}\nb\n")
        );
    }

    #[test]
    fn a_material_on_the_list_is_answered_with_the_danger_and_the_sources() {
        let text = checked(
            "Galvanised steel tag",
            &safety::check("Galvanised steel tag"),
        );
        let expected = "\
Galvanised steel tag: DO NOT LASER
  Galvanized metal
    The zinc coating vaporizes into zinc oxide fumes, which cause metal fume
    fever.
    Sources: xTool Academy, \"The Complete Laser Cutting Materials List\",
    Updated on November 05, 2026; Thunder Laser USA, \"Which Materials Are Not
    Suitable for Laser Cutting and Engraving?\", Published March 31, 2026;
    updated September 13, 2026.
What each source says is set out in docs/do-not-laser.md.
";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_material_that_matches_nothing_is_not_cleared() {
        let text = checked("Birch plywood", &[]);
        assert!(
            text.starts_with("Birch plywood: not on the do-not-laser list. That does not clear it"),
            "{text}"
        );
        assert!(
            text.lines().all(|line| line.chars().count() <= WIDTH),
            "{text}"
        );
    }

    #[test]
    fn the_whole_list_names_every_entry_and_every_source() {
        let text = whole_list();
        for entry in &safety::DO_NOT_LASER {
            assert!(
                text.contains(&format!("\n{}\n", entry.name)),
                "{} is missing",
                entry.name
            );
        }
        for source in &safety::SOURCES {
            assert!(text.contains(source.url), "{} is missing", source.id);
        }
        assert!(text.contains("Sources, read on 2026-12-08"), "{text}");
        // PVC and vinyl head the list: theirs is the first entry after the
        // opening paragraph.
        let first = text
            .split("\n\n")
            .nth(1)
            .and_then(|entry| entry.lines().next());
        assert_eq!(first, Some("PVC and vinyl"), "{text}");
        // Nothing but an address runs past the width.
        for line in text.lines().filter(|line| !line.contains("https://")) {
            assert!(line.chars().count() <= WIDTH, "{line:?}");
        }
    }
}
