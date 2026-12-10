//! Kerning: how much closer, or further apart, a font wants two particular
//! letters than their widths alone would put them. `AV` and `To` are the
//! familiar cases.
//!
//! A font keeps its kerning in one of two places, and this module reads
//! both:
//!
//! - **The positioning table** (`GPOS`), where every current font has it, as
//!   "pair adjustment" lookups under the feature tagged `kern`. The parser
//!   crate reads the table's structures; the walk through them is written
//!   here, following the OpenType specification's account of how a lookup is
//!   applied ("GPOS Lookup Type 2: Pair Adjustment Positioning Subtable"):
//!   the lookups of the `kern` feature for the text's script are taken in
//!   the order the font lists them, and within one lookup the first subtable
//!   that has something to say about the pair is the one that is used.
//! - **The old `kern` table**, which is used only when the positioning table
//!   has no kerning in it, as text engines do.
//!
//! What is read is the horizontal part of an adjustment, which is all a pair
//! of letters on one line has. A variable font's kerning changes with its
//! weight, and the change is applied.
//!
//! Not read: the kerning tables only Apple's own fonts use (`kerx`), and
//! adjustments that depend on more than the two glyphs side by side. A font
//! that kerns only by those is set without kerning, which is how it would
//! look in any program that does not read them.

use serde::Serialize;
use ttf_parser as ttf;
use ttf_parser::gpos::{Device, PairAdjustment, PositioningSubtable, ValueRecord};
use ttf_parser::opentype_layout::LayoutTable;

use crate::font::GlyphId;

/// Where a font keeps the kerning this crate reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The font has no kerning that is read here.
    None,
    /// In its positioning table (`GPOS`).
    Positioning,
    /// In its old-style `kern` table.
    KernTable,
}

impl Source {
    /// The source in words.
    pub const fn label(self) -> &'static str {
        match self {
            Source::None => "none",
            Source::Positioning => "in its positioning table (GPOS)",
            Source::KernTable => "in its kern table",
        }
    }
}

/// The writing system a stretch of text is in, as far as kerning needs to
/// know: a font files its kerning by script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    /// Latin letters.
    Latin,
    /// Greek letters.
    Greek,
    /// Cyrillic letters.
    Cyrillic,
    /// Anything else, and text with no letters in it: the font's default.
    Other,
}

impl Script {
    /// Every script, in the order [`Plan`] keeps them.
    const ALL: [Script; 4] = [
        Script::Latin,
        Script::Greek,
        Script::Cyrillic,
        Script::Other,
    ];

    /// The script `character` belongs to, or `None` for a character that
    /// belongs to none of its own (a space, a digit, punctuation) and takes
    /// the script of the letters around it.
    pub fn of(character: char) -> Option<Script> {
        let code = u32::from(character);
        Some(match code {
            0x41..=0x5A | 0x61..=0x7A | 0xAA | 0xBA => Script::Latin,
            // The Latin-1 letters, without the multiplication and division
            // signs that sit among them.
            0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x24F => Script::Latin,
            0x1E00..=0x1EFF | 0x2C60..=0x2C7F | 0xA720..=0xA7FF | 0xFB00..=0xFB06 => Script::Latin,
            0xFF21..=0xFF3A | 0xFF41..=0xFF5A => Script::Latin,
            0x370..=0x3FF | 0x1F00..=0x1FFF => Script::Greek,
            0x400..=0x52F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => Script::Cyrillic,
            _ if character.is_alphabetic() => Script::Other,
            _ => return None,
        })
    }

    /// The script of each character of a text: its own, or for a character
    /// with none, that of the nearest letter before it, or failing that
    /// after it. A text with no letters at all is [`Script::Other`].
    pub fn resolve(text: impl Iterator<Item = char>) -> Vec<Script> {
        let own: Vec<Option<Script>> = text.map(Script::of).collect();
        let first = own
            .iter()
            .flatten()
            .next()
            .copied()
            .unwrap_or(Script::Other);
        let mut current = first;
        own.into_iter()
            .map(|script| {
                current = script.unwrap_or(current);
                current
            })
            .collect()
    }

    fn index(self) -> usize {
        match self {
            Script::Latin => 0,
            Script::Greek => 1,
            Script::Cyrillic => 2,
            Script::Other => 3,
        }
    }

    /// The tags a font may file this script under, in the order to try.
    fn tags(self) -> [ttf::Tag; 3] {
        let tag = |bytes: &[u8; 4]| ttf::Tag::from_bytes(bytes);
        let (default, latin) = (tag(b"DFLT"), tag(b"latn"));
        match self {
            Script::Latin => [latin, default, default],
            Script::Greek => [tag(b"grek"), default, latin],
            Script::Cyrillic => [tag(b"cyrl"), default, latin],
            Script::Other => [default, latin, latin],
        }
    }
}

/// What a font's kerning does to one pair of glyphs side by side, in font
/// units. All four are zero for a pair the font does not kern.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pair {
    /// Added to the distance from the first glyph to the second. This is
    /// the kerning proper; negative draws the pair together.
    pub advance: f64,
    /// Moves the first glyph alone.
    pub first_shift: f64,
    /// Moves the second glyph alone.
    pub second_shift: f64,
    /// Added to the distance from the second glyph to whatever follows it.
    pub second_advance: f64,
}

impl Pair {
    fn add(&mut self, first: &ValueRecord<'_>, second: &ValueRecord<'_>, face: &ttf::Face<'_>) {
        self.advance += resolved(face, first.x_advance, first.x_advance_device);
        self.first_shift += resolved(face, first.x_placement, first.x_placement_device);
        self.second_shift += resolved(face, second.x_placement, second.x_placement_device);
        self.second_advance += resolved(face, second.x_advance, second.x_advance_device);
    }
}

/// A value of the positioning table at the face's weight: the stated value,
/// plus what the font says it changes by at these axis settings. The change
/// is rounded to a whole unit, as text engines round it.
fn resolved(face: &ttf::Face<'_>, value: i16, device: Option<Device<'_>>) -> f64 {
    let mut value = f64::from(value);
    if let Some(Device::Variation(variation)) = device
        && face.has_non_default_variation_coordinates()
        && let Some(definitions) = face.tables().gdef
        && let Some(delta) = definitions.glyph_variation_delta(
            variation.outer_index,
            variation.inner_index,
            face.variation_coordinates(),
        )
    {
        value += f64::from(delta).round();
    }
    value
}

/// Where a font's kerning is, worked out once when the font is loaded.
#[derive(Debug, Clone, Default)]
pub(crate) struct Plan {
    /// For each script, the lookups of the positioning table that kern it,
    /// in the order they apply.
    lookups: [Vec<u16>; 4],
    /// Whether the old `kern` table is the one to use.
    table: bool,
}

impl Plan {
    pub(crate) fn read(face: &ttf::Face<'_>) -> Plan {
        let mut plan = Plan::default();
        if let Some(positioning) = face.tables().gpos {
            for script in Script::ALL {
                plan.lookups[script.index()] = kerning_lookups(&positioning, script);
            }
        }
        // The old table counts only when the new one has no kerning: a
        // font that has both means the new one.
        plan.table = plan.lookups.iter().all(Vec::is_empty)
            && face.tables().kern.is_some_and(|table| {
                table
                    .subtables
                    .into_iter()
                    .any(|subtable| usable(&subtable))
            });
        plan
    }

    pub(crate) fn source(&self) -> Source {
        if self.table {
            Source::KernTable
        } else if self.lookups.iter().any(|lookups| !lookups.is_empty()) {
            Source::Positioning
        } else {
            Source::None
        }
    }

    pub(crate) fn pair(
        &self,
        face: &ttf::Face<'_>,
        script: Script,
        left: GlyphId,
        right: GlyphId,
    ) -> Pair {
        let mut pair = Pair::default();
        if self.table {
            if let Some(table) = face.tables().kern {
                for subtable in table.subtables {
                    if usable(&subtable)
                        && let Some(value) = subtable.glyphs_kerning(left.raw(), right.raw())
                    {
                        pair.advance += f64::from(value);
                    }
                }
            }
            return pair;
        }
        let lookups = &self.lookups[script.index()];
        if lookups.is_empty() {
            return pair;
        }
        let Some(positioning) = face.tables().gpos else {
            return pair;
        };
        for &index in lookups {
            let Some(lookup) = positioning.lookups.get(index) else {
                continue;
            };
            // Within one lookup, the first subtable that covers the pair
            // is the one that applies.
            for subtable in lookup.subtables.into_iter::<PositioningSubtable<'_>>() {
                let PositioningSubtable::Pair(adjustment) = subtable else {
                    continue;
                };
                if let Some((first, second)) = adjustment_for(&adjustment, left, right) {
                    pair.add(&first, &second, face);
                    break;
                }
            }
        }
        pair
    }
}

/// A subtable of the old `kern` table that kerns horizontal text pair by
/// pair, which is the only kind read.
fn usable(subtable: &ttf::kern::Subtable<'_>) -> bool {
    subtable.horizontal
        && !subtable.variable
        && !subtable.has_cross_stream
        && !subtable.has_state_machine
}

/// What one pair-adjustment subtable says of a pair, or `None` if it says
/// nothing and the next subtable should be asked.
fn adjustment_for<'a>(
    adjustment: &PairAdjustment<'a>,
    left: GlyphId,
    right: GlyphId,
) -> Option<(ValueRecord<'a>, ValueRecord<'a>)> {
    match adjustment {
        // Pairs listed one by one, under their first glyph.
        PairAdjustment::Format1 { coverage, sets } => {
            sets.get(coverage.get(left.raw())?)?.get(right.raw())
        }
        // Glyphs sorted into classes, and a table of class against class.
        // A first glyph the subtable covers is answered here, even with
        // zeros, and no later subtable is asked.
        PairAdjustment::Format2 {
            coverage,
            classes,
            matrix,
        } => {
            coverage.get(left.raw())?;
            matrix.get((classes.0.get(left.raw()), classes.1.get(right.raw())))
        }
    }
}

/// The lookups that kern `script`: those of the feature tagged `kern`, in
/// the language system a text in that script uses by default.
fn kerning_lookups(positioning: &LayoutTable<'_>, script: Script) -> Vec<u16> {
    let kern = ttf::Tag::from_bytes(b"kern");
    let Some(found) = script
        .tags()
        .into_iter()
        .find_map(|tag| positioning.scripts.find(tag))
    else {
        return Vec::new();
    };
    // A script with no default language system has only named ones; the
    // first stands in.
    let Some(language) = found.default_language.or_else(|| found.languages.get(0)) else {
        return Vec::new();
    };
    let mut lookups: Vec<u16> = language
        .required_feature
        .into_iter()
        .chain(language.feature_indices)
        .filter_map(|index| positioning.features.get(index))
        .filter(|feature| feature.tag == kern)
        .flat_map(|feature| feature.lookup_indices)
        .collect();
    // Lookups apply in the order the font lists them, each once.
    lookups.sort_unstable();
    lookups.dedup();
    lookups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_a_script_and_the_rest_take_their_neighbours() {
        assert_eq!(Script::of('A'), Some(Script::Latin));
        assert_eq!(Script::of('é'), Some(Script::Latin));
        assert_eq!(Script::of('Ł'), Some(Script::Latin));
        assert_eq!(Script::of('Ω'), Some(Script::Greek));
        assert_eq!(Script::of('Ж'), Some(Script::Cyrillic));
        assert_eq!(Script::of('日'), Some(Script::Other));
        for common in [' ', '1', '-', '.', '&', '×', '÷', '\''] {
            assert_eq!(Script::of(common), None, "{common:?}");
        }

        let resolve = |text: &str| Script::resolve(text.chars());
        assert_eq!(resolve("Ab"), [Script::Latin; 2]);
        // Digits and marks take the script before them, or the first one
        // there is.
        assert_eq!(resolve("1. Жук & Co"), {
            let (c, l) = (Script::Cyrillic, Script::Latin);
            [c, c, c, c, c, c, c, c, c, l, l]
        });
        assert_eq!(resolve("2026"), [Script::Other; 4]);
        assert_eq!(resolve(""), []);
    }

    #[test]
    fn every_script_tries_the_default_too() {
        let default = ttf::Tag::from_bytes(b"DFLT");
        for script in Script::ALL {
            assert!(script.tags().contains(&default), "{script:?}");
        }
        assert_eq!(Script::Latin.tags()[0], ttf::Tag::from_bytes(b"latn"));
        assert_eq!(Script::Other.tags()[0], default);
    }
}
