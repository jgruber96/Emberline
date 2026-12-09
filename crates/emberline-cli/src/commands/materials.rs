//! `emberline-cli materials`: list the built-in materials.

use std::fmt::Write as _;

use ember_core::error::Result;
use ember_core::material::Material;

use crate::context::{Context, print_json};

/// The arguments of `materials`. There are none.
#[derive(Debug, clap::Args)]
pub struct Args {}

/// Runs `materials`.
pub fn run(_args: &Args, context: &Context) -> Result<()> {
    let materials = Material::builtin();
    if context.json {
        print_json(&materials)
    } else {
        print!("{}", table(&materials));
        Ok(())
    }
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
}
