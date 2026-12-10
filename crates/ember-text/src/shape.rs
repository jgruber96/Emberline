//! Setting one line of text: which glyph draws each character, and where
//! each glyph stands along the baseline.
//!
//! The result, a [`Line`], is in font units and knows nothing of size or of
//! what shape the baseline will have; [`crate::straight`] and [`crate::arc`]
//! take it from there.
//!
//! # What is done to the text first
//!
//! - A tab is a space.
//! - Characters that are instructions to a text editor and draw nothing
//!   (zero-width joiners, direction marks, soft hyphens, a byte-order mark)
//!   are dropped.
//! - A character the font lacks is replaced by its plain equivalent when it
//!   has one the font does have: a curly apostrophe by a straight one, a
//!   no-break space by a space, a typographic dash by a hyphen. Names pasted
//!   from a spreadsheet are full of these. The [`Line`] says what was
//!   replaced.
//! - Any other character the font lacks is an error that names it, as is a
//!   control character. A letter silently left out of a name would be found
//!   on the finished piece.
//!
//! # What is not done
//!
//! Text is set left to right, one glyph a character, with the font's
//! kerning. Scripts that need more than that to be written correctly
//! (Arabic and Hebrew, which run right to left; the scripts of India and
//! South-East Asia, whose letters join and stack) are refused by name, not
//! set wrongly. Ligatures and other optional substitutions are not applied.

use ember_core::error::{Error, Problems, Result};

use crate::font::{Font, GlyphId, Reader};
use crate::kern::Script;

/// What text is called in an error.
pub(crate) const WHAT: &str = "text";

/// The longest line that is set, in characters. A line of a name or an
/// inscription is a few dozen; this is a limit for the file that is not a
/// list of names at all.
pub const MAX_LINE_CHARS: usize = 2000;

/// The spacing of letters, in ems: fractions of the font size, so that
/// spacing keeps its proportion when the text is made larger or smaller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    /// Extra space between every two neighbouring characters. 0.05 is a
    /// twentieth of the font size; a negative value tightens.
    pub letter: f64,
    /// Extra space added to every space character, on top of `letter`.
    pub word: f64,
    /// Whether the font's kerning is applied.
    pub kerning: bool,
}

impl Default for Spacing {
    /// The font's own spacing, kerned.
    fn default() -> Self {
        Self {
            letter: 0.0,
            word: 0.0,
            kerning: true,
        }
    }
}

/// The widest extra spacing accepted, in ems, either way. Ten times the
/// font size between letters is already far past any design.
const MAX_SPACING_EM: f64 = 10.0;

impl Spacing {
    /// Records a problem for each value that is not a number within
    /// [`MAX_SPACING_EM`] of zero.
    pub(crate) fn collect(&self, problems: &mut Problems) {
        for (name, value) in [("letter", self.letter), ("word", self.word)] {
            problems.require(
                value.is_finite() && value.abs() <= MAX_SPACING_EM,
                name,
                format!("must be between -{MAX_SPACING_EM} and {MAX_SPACING_EM} ems, not {value}"),
            );
        }
    }
}

/// One glyph of a line of text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    /// Which glyph of the font.
    pub id: GlyphId,
    /// The character it draws, as it was set: after any replacement.
    pub character: char,
    /// Where the glyph's origin stands along the baseline, in font units
    /// from the start of the line.
    pub x: f64,
    /// The glyph's own width along the baseline, in font units: its
    /// advance, with any extra word spacing. Spacing between glyphs, and
    /// kerning, are in the positions and not in this.
    pub advance: f64,
}

/// A character that was replaced by a plainer one because the font lacks
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaced {
    /// The character in the text.
    pub from: char,
    /// The character that was set in its place.
    pub to: char,
}

/// A line of text, set: its glyphs in order, each with its place along the
/// baseline. Font units throughout.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// The glyphs, in reading order. Spaces are here too; they draw
    /// nothing but take up room.
    pub glyphs: Vec<Glyph>,
    /// The length of the line along the baseline: where the pen stands
    /// after the last glyph.
    pub advance: f64,
    /// The characters that were replaced by plainer ones, each once.
    pub replaced: Vec<Replaced>,
}

impl Line {
    /// Whether the line has no glyphs at all.
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
}

/// Sets one line of `text` in `font`.
///
/// Fails with [`Error::Invalid`], naming every problem, if the text holds a
/// line break or another control character, a character of a script that
/// cannot be set, or a character the font has no glyph for; and if the
/// spacing is not a sensible number.
pub fn shape(font: &Font, text: &str, spacing: &Spacing) -> Result<Line> {
    shape_with(&font.reader(), font, text, spacing)
}

/// [`shape`], with a reader that is already open: for setting many lines in
/// one font.
pub(crate) fn shape_with(
    reader: &Reader<'_>,
    font: &Font,
    text: &str,
    spacing: &Spacing,
) -> Result<Line> {
    let mut problems = Problems::new();
    problems.scope("spacing", |p| spacing.collect(p));
    problems.finish(WHAT)?;

    let (characters, replaced) = characters(reader, font, text)?;
    let scripts = Script::resolve(characters.iter().map(|(character, _)| *character));
    let units_per_em = font.metrics().units_per_em;
    let letter = spacing.letter * units_per_em;
    let word = spacing.word * units_per_em;

    let mut glyphs: Vec<Glyph> = characters
        .iter()
        .map(|&(character, id)| Glyph {
            id,
            character,
            x: 0.0,
            advance: reader.advance(id) + if is_space(character) { word } else { 0.0 },
        })
        .collect();

    // Kerning first: what it adds between each pair, and the two rarer
    // things a font may ask for, a glyph moved alone or widened.
    let count = glyphs.len();
    let mut between = vec![0.0; count];
    let mut shift = vec![0.0; count];
    if spacing.kerning {
        for index in 0..count.saturating_sub(1) {
            let pair = reader.kerning(scripts[index], glyphs[index].id, glyphs[index + 1].id);
            between[index] += pair.advance;
            shift[index] += pair.first_shift;
            shift[index + 1] += pair.second_shift;
            glyphs[index + 1].advance += pair.second_advance;
        }
    }

    let mut pen = 0.0;
    for (index, glyph) in glyphs.iter_mut().enumerate() {
        glyph.x = pen + shift[index];
        pen += glyph.advance;
        if index + 1 < count {
            pen += between[index] + letter;
        }
    }
    Ok(Line {
        glyphs,
        advance: pen,
        replaced,
    })
}

/// Whether `character` is a space as far as word spacing goes.
fn is_space(character: char) -> bool {
    character == ' '
}

/// Characters that are instructions to software and draw nothing.
fn is_ignorable(character: char) -> bool {
    matches!(
        u32::from(character),
        // Soft hyphen; zero-width space, joiners and direction marks;
        // direction embeddings and isolates; word joiner and invisible
        // operators; variation selectors; byte-order mark.
        0xAD | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFE00..=0xFE0F
            | 0xFEFF
    )
}

/// The plain characters that may stand in for `character` in a font that
/// lacks it, best first.
fn plain_equivalents(character: char) -> &'static [char] {
    match u32::from(character) {
        // No-break, fixed-width and ideographic spaces.
        0xA0 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000 => &[' '],
        // Curly and reversed single quotes, the modifier apostrophe, prime.
        0x2018 | 0x2019 | 0x201B | 0x2BC | 0x2032 => &['\''],
        // Curly and reversed double quotes, double prime.
        0x201C | 0x201D | 0x201F | 0x2033 => &['"'],
        // Hyphen, non-breaking hyphen, figure dash, en dash, minus.
        0x2010..=0x2013 | 0x2212 => &['-'],
        // Em dash and horizontal bar: an en dash if there is one.
        0x2014 | 0x2015 => &['\u{2013}', '-'],
        _ => &[],
    }
}

/// Why a script cannot be set by placing one glyph after another, if
/// `character` belongs to such a script.
fn unsupported_script(character: char) -> Option<&'static str> {
    Some(match u32::from(character) {
        0x590..=0x5FF | 0xFB1D..=0xFB4F => "Hebrew, which is written right to left",
        0x600..=0x6FF | 0x750..=0x77F | 0x8A0..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => {
            "Arabic, which is written right to left with joined letters"
        }
        0x700..=0x74F | 0x780..=0x7FF | 0x800..=0x85F => "a script that is written right to left",
        0x900..=0xDFF => "a script of India, whose letters join and stack",
        0xE00..=0xEFF => "Thai or Lao, whose marks stack above and below the letters",
        0xF00..=0xFFF | 0x1000..=0x109F | 0x1780..=0x17FF => {
            "a script whose letters join and stack"
        }
        0x1800..=0x18AF => "Mongolian, which is written top to bottom",
        // Marks that are drawn over the letter before them. A letter with
        // its mark as one character (é, not e followed by a mark) is fine.
        0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF => {
            "a combining mark on its own; type the accented letter as one character"
        }
        _ => return None,
    })
}

/// How a character is shown in an error: itself and its code, or the code
/// alone if it would not show.
fn describe(character: char) -> String {
    let code = u32::from(character);
    if character.is_control()
        || character.is_whitespace()
        || unsupported_script(character).is_some()
    {
        format!("U+{code:04X}")
    } else {
        format!("\u{2018}{character}\u{2019} (U+{code:04X})")
    }
}

/// The characters of a text as they will be set, each with its glyph, and
/// what was replaced on the way.
type Characters = (Vec<(char, GlyphId)>, Vec<Replaced>);

/// The characters of `text` as they will be set, each with its glyph.
fn characters(reader: &Reader<'_>, font: &Font, text: &str) -> Result<Characters> {
    let mut problems = Problems::new();
    let mut set = Vec::new();
    let mut replaced: Vec<Replaced> = Vec::new();
    // Each kind of trouble is reported once, however often it occurs.
    let mut missing: Vec<char> = Vec::new();
    let mut scripts: Vec<&'static str> = Vec::new();
    let mut controls: Vec<char> = Vec::new();

    let count = text.chars().count();
    if count > MAX_LINE_CHARS {
        return Err(Error::invalid(
            WHAT,
            "",
            format!(
                "a line of {count} characters is longer than the {MAX_LINE_CHARS} that are set"
            ),
        ));
    }

    for character in text.chars() {
        let character = if character == '\t' { ' ' } else { character };
        if is_ignorable(character) {
            continue;
        }
        if character.is_control() {
            if !controls.contains(&character) {
                controls.push(character);
            }
            continue;
        }
        if let Some(script) = unsupported_script(character) {
            if !scripts.contains(&script) {
                scripts.push(script);
            }
            continue;
        }
        if let Some(glyph) = reader.glyph(character) {
            set.push((character, glyph));
            continue;
        }
        let stand_in = plain_equivalents(character)
            .iter()
            .find_map(|&plain| reader.glyph(plain).map(|glyph| (plain, glyph)));
        match stand_in {
            Some((plain, glyph)) => {
                set.push((plain, glyph));
                let entry = Replaced {
                    from: character,
                    to: plain,
                };
                if !replaced.contains(&entry) {
                    replaced.push(entry);
                }
            }
            None => {
                if !missing.contains(&character) {
                    missing.push(character);
                }
            }
        }
    }

    for character in controls {
        problems.add(
            "",
            if matches!(character, '\n' | '\r') {
                "a line of text cannot hold a line break".to_owned()
            } else {
                format!("holds a control character, {}", describe(character))
            },
        );
    }
    for script in scripts {
        problems.add(
            "",
            format!(
                "holds {script}; {} cannot set that yet",
                ember_core::APP_NAME
            ),
        );
    }
    if !missing.is_empty() {
        let list: Vec<String> = missing
            .iter()
            .map(|&character| describe(character))
            .collect();
        problems.add(
            "",
            format!("{} has no glyph for {}", font.family(), list.join(", ")),
        );
    }
    problems.finish(WHAT)?;
    Ok((set, replaced))
}

/// The outlines of a font's glyphs, each read once however often it is
/// used: a name has few different letters.
pub(crate) struct Outlines<'r, 'f> {
    reader: &'r Reader<'f>,
    read: std::collections::HashMap<GlyphId, Vec<ember_core::vector::Contour>>,
}

impl<'r, 'f> Outlines<'r, 'f> {
    pub(crate) fn new(reader: &'r Reader<'f>) -> Self {
        Self {
            reader,
            read: std::collections::HashMap::new(),
        }
    }

    /// The contours of `glyph`, in font units with `y` down; empty for a
    /// glyph that draws nothing.
    pub(crate) fn of(&mut self, glyph: GlyphId) -> &[ember_core::vector::Contour] {
        self.read
            .entry(glyph)
            .or_insert_with(|| self.reader.outline(glyph))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testfont::{Kerning, PairSubtable, blocks, blocks_font};
    use ember_core::error::ErrorKind;

    fn set(text: &str) -> Line {
        shape(&blocks_font(), text, &Spacing::default()).unwrap()
    }

    fn places(line: &Line) -> Vec<f64> {
        line.glyphs.iter().map(|glyph| glyph.x).collect()
    }

    fn refusal(text: &str) -> String {
        let error = shape(&blocks_font(), text, &Spacing::default()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Invalid, "{error}");
        error.to_string()
    }

    #[test]
    fn glyphs_stand_one_after_another_by_their_widths() {
        let line = set("HoI");
        let characters: String = line.glyphs.iter().map(|glyph| glyph.character).collect();
        assert_eq!(characters, "HoI");
        // H is 700 wide, o 600, I 300.
        assert_eq!(places(&line), [0.0, 700.0, 1300.0]);
        assert_eq!(line.advance, 1600.0);
        assert_eq!(line.glyphs[1].advance, 600.0);
        assert!(line.replaced.is_empty());

        let empty = set("");
        assert!(empty.is_empty());
        assert_eq!(empty.advance, 0.0);
    }

    #[test]
    fn a_kerned_pair_is_drawn_together() {
        // The font kerns AV by -100 and VA by -80.
        let line = set("AVA");
        assert_eq!(places(&line), [0.0, 600.0, 1220.0]);
        assert_eq!(line.advance, 1920.0);
        // A glyph's own width is not changed by kerning.
        assert_eq!(line.glyphs[0].advance, 700.0);

        let unkerned = Spacing {
            kerning: false,
            ..Spacing::default()
        };
        let line = shape(&blocks_font(), "AVA", &unkerned).unwrap();
        assert_eq!(places(&line), [0.0, 700.0, 1400.0]);
        // A pair the font says nothing about is left as it is.
        assert_eq!(places(&set("HA")), [0.0, 700.0]);
    }

    #[test]
    fn letter_spacing_goes_between_letters_and_not_after_the_last() {
        let spaced = Spacing {
            letter: 0.1,
            ..Spacing::default()
        };
        // A tenth of the 1000-unit em between each two.
        let line = shape(&blocks_font(), "HIH", &spaced).unwrap();
        assert_eq!(places(&line), [0.0, 800.0, 1200.0]);
        assert_eq!(line.advance, 1900.0);
        // Tightening works the same way, and adds to kerning.
        let tight = Spacing {
            letter: -0.05,
            ..Spacing::default()
        };
        assert_eq!(
            places(&shape(&blocks_font(), "AV", &tight).unwrap()),
            [0.0, 550.0]
        );
        // One letter has nothing to be spaced from.
        assert_eq!(shape(&blocks_font(), "H", &spaced).unwrap().advance, 700.0);
    }

    #[test]
    fn word_spacing_widens_the_spaces() {
        let wide = Spacing {
            word: 0.2,
            ..Spacing::default()
        };
        let line = shape(&blocks_font(), "H I", &wide).unwrap();
        // The space is 250 wide, and 200 wider.
        assert_eq!(line.glyphs[1].advance, 450.0);
        assert_eq!(places(&line), [0.0, 700.0, 1150.0]);
        assert_eq!(line.advance, 1450.0);
    }

    #[test]
    fn a_tab_is_a_space_and_invisible_marks_are_dropped() {
        assert_eq!(set("H\tI"), set("H I"));
        // A zero-width joiner, a direction mark, a soft hyphen, a
        // variation selector and a byte-order mark.
        assert_eq!(set("\u{feff}H\u{200d}I\u{200e}\u{ad}\u{fe0f}"), set("HI"));
    }

    #[test]
    fn a_character_the_font_lacks_is_replaced_by_its_plain_equivalent() {
        // The font has a straight apostrophe, a hyphen and a space, and
        // none of the typographic ones.
        let line = set("H\u{2019}I");
        let characters: String = line.glyphs.iter().map(|glyph| glyph.character).collect();
        assert_eq!(characters, "H'I");
        assert_eq!(
            line.replaced,
            [Replaced {
                from: '\u{2019}',
                to: '\''
            }]
        );
        assert_eq!(places(&line), places(&set("H'I")));

        let line = set("H\u{a0}I\u{2013}I\u{2014}I\u{a0}");
        let characters: String = line.glyphs.iter().map(|glyph| glyph.character).collect();
        assert_eq!(characters, "H I-I-I ");
        // Each replacement is reported once.
        let from: Vec<char> = line.replaced.iter().map(|entry| entry.from).collect();
        assert_eq!(from, ['\u{a0}', '\u{2013}', '\u{2014}']);
    }

    #[test]
    fn a_character_the_font_has_no_glyph_for_is_an_error_that_names_it() {
        assert_eq!(
            refusal("HZ"),
            "invalid text: Blocks has no glyph for \u{2018}Z\u{2019} (U+005A)"
        );
        // Every missing character, each once, in the order they come.
        assert_eq!(
            refusal("Zé HZ é\u{1F525}"),
            "invalid text: Blocks has no glyph for \u{2018}Z\u{2019} (U+005A), \u{2018}é\u{2019} \
             (U+00E9), \u{2018}\u{1F525}\u{2019} (U+1F525)"
        );
        // A double quote has no equivalent the font has either.
        assert!(refusal("\u{201c}H\u{201d}").contains("U+201C"));
    }

    #[test]
    fn control_characters_and_line_breaks_are_refused() {
        assert_eq!(
            refusal("H\nI"),
            "invalid text: a line of text cannot hold a line break"
        );
        assert_eq!(
            refusal("H\u{7}I\u{1b}"),
            "invalid text: holds a control character, U+0007; holds a control character, U+001B"
        );
    }

    #[test]
    fn a_script_that_cannot_be_set_is_refused_by_name() {
        let hebrew = refusal("H\u{5e9}\u{5dc}\u{5d5}\u{5dd}");
        assert_eq!(
            hebrew,
            "invalid text: holds Hebrew, which is written right to left; Emberline cannot set \
             that yet"
        );
        assert!(refusal("\u{645}\u{631}\u{62d}\u{628}\u{627}").contains("Arabic"));
        assert!(
            refusal("\u{928}\u{92e}\u{938}\u{94d}\u{924}\u{947}").contains("a script of India")
        );
        assert!(refusal("\u{e2a}\u{e27}\u{e31}\u{e2a}\u{e14}\u{e35}").contains("Thai or Lao"));
        // A letter and a separate accent, as some software writes é.
        assert!(
            refusal("He\u{301}").contains("type the accented letter as one character"),
            "{}",
            refusal("He\u{301}")
        );
    }

    #[test]
    fn spacing_must_be_a_sensible_number() {
        for (letter, word) in [
            (f64::NAN, 0.0),
            (0.0, f64::INFINITY),
            (11.0, 0.0),
            (0.0, -11.0),
        ] {
            let spacing = Spacing {
                letter,
                word,
                kerning: true,
            };
            let error = shape(&blocks_font(), "H", &spacing).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Invalid);
            assert!(error.to_string().contains("ems"), "{error}");
        }
    }

    #[test]
    fn a_line_far_too_long_is_refused() {
        let long = "H".repeat(MAX_LINE_CHARS + 1);
        assert!(refusal(&long).contains("longer than the 2000 that are set"));
        assert_eq!(
            set(&"H".repeat(MAX_LINE_CHARS)).glyphs.len(),
            MAX_LINE_CHARS
        );
    }

    /// The test font with its kerning in a positioning table.
    fn positioned(scripts: &[&[u8; 4]], subtables: Vec<PairSubtable>) -> Font {
        let mut font = blocks();
        font.kerning = Kerning::Positioning {
            feature: *b"kern",
            scripts: scripts.iter().map(|tag| **tag).collect(),
            subtables,
            table: Vec::new(),
        };
        Font::from_bytes(font.build(), 0).unwrap()
    }

    fn second_place(font: &Font, text: &str) -> f64 {
        shape(font, text, &Spacing::default()).unwrap().glyphs[1].x
    }

    #[test]
    fn kerning_is_read_from_a_positioning_table_pair_by_pair() {
        let font = positioned(
            &[b"latn"],
            vec![PairSubtable::Pairs(vec![
                ('A', 'V', -100),
                ('A', 'o', -40),
                ('T', 'o', -120),
                ('V', 'A', 30),
            ])],
        );
        assert_eq!(font.info().kerning, crate::kern::Source::Positioning);
        assert_eq!(second_place(&font, "AV"), 600.0);
        assert_eq!(second_place(&font, "Ao"), 660.0);
        // T is 600 wide.
        assert_eq!(second_place(&font, "To"), 480.0);
        // Kerning can push apart as well as draw together.
        assert_eq!(second_place(&font, "VA"), 730.0);
        // A pair that is not listed, and one listed the other way round.
        assert_eq!(second_place(&font, "AH"), 700.0);
        assert_eq!(second_place(&font, "oA"), 600.0);
    }

    #[test]
    fn kerning_is_read_from_a_positioning_table_by_classes() {
        // A and T are of two classes of first glyph; V and o of two classes
        // of second glyph.
        let font = positioned(
            &[b"latn"],
            vec![PairSubtable::Classes {
                first: vec![('A', 1), ('T', 2)],
                second: vec![('V', 1), ('o', 2)],
                values: vec![(1, 1, -100), (1, 2, -40), (2, 2, -120)],
            }],
        );
        assert_eq!(second_place(&font, "AV"), 600.0);
        assert_eq!(second_place(&font, "Ao"), 660.0);
        assert_eq!(second_place(&font, "To"), 480.0);
        // T before V: a class pair with nothing stated.
        assert_eq!(second_place(&font, "TV"), 600.0);
        // A before H: H is in no class, which is class 0.
        assert_eq!(second_place(&font, "AH"), 700.0);
        // H is not a first glyph the subtable speaks for.
        assert_eq!(second_place(&font, "HV"), 700.0);
    }

    #[test]
    fn the_first_subtable_that_speaks_for_a_pair_is_the_one_used() {
        // Pairs first, classes second: AV is listed in the first.
        let font = positioned(
            &[b"latn"],
            vec![
                PairSubtable::Pairs(vec![('A', 'V', -100)]),
                PairSubtable::Classes {
                    first: vec![('A', 1)],
                    second: vec![('V', 1), ('o', 2)],
                    values: vec![(1, 1, -30), (1, 2, -40)],
                },
            ],
        );
        assert_eq!(second_place(&font, "AV"), 600.0);
        // Ao is not in the first subtable's list for A, so the second is
        // asked.
        assert_eq!(second_place(&font, "Ao"), 660.0);

        // Classes first: a class subtable that covers the first glyph
        // answers for it, with zero if need be, and nothing after it is
        // asked. This is the specification's rule, and what text engines
        // do.
        let font = positioned(
            &[b"latn"],
            vec![
                PairSubtable::Classes {
                    first: vec![('A', 1)],
                    second: vec![('V', 1)],
                    values: vec![(1, 1, -30)],
                },
                PairSubtable::Pairs(vec![('A', 'o', -70), ('T', 'o', -120)]),
            ],
        );
        assert_eq!(second_place(&font, "AV"), 670.0);
        assert_eq!(second_place(&font, "Ao"), 700.0);
        // T is not covered by the class subtable, so the pairs are asked.
        assert_eq!(second_place(&font, "To"), 480.0);
    }

    #[test]
    fn kerning_is_found_under_the_default_script_or_the_latin_one() {
        let pairs = || vec![PairSubtable::Pairs(vec![('A', 'V', -100), ('.', '-', -50)])];
        for scripts in [&[b"latn"][..], &[b"DFLT"][..], &[b"DFLT", b"latn"][..]] {
            let font = positioned(scripts, pairs());
            assert_eq!(second_place(&font, "AV"), 600.0, "{scripts:?}");
            // Text with no letters in it: the default script, or failing
            // that the Latin one. A full stop is 200 wide.
            assert_eq!(second_place(&font, ".-"), 150.0, "{scripts:?}");
        }
        // A font that files its kerning under another script only kerns
        // nothing in Latin text.
        let font = positioned(&[b"cyrl"], pairs());
        assert_eq!(second_place(&font, "AV"), 700.0);
        assert_eq!(font.info().kerning, crate::kern::Source::Positioning);
    }

    #[test]
    fn the_old_table_counts_only_when_the_positioning_table_has_no_kerning() {
        // Both tables, saying different things: the positioning table is
        // the one a font means.
        let mut both = blocks();
        both.kerning = Kerning::Positioning {
            feature: *b"kern",
            scripts: vec![*b"latn"],
            subtables: vec![PairSubtable::Pairs(vec![('A', 'V', -100)])],
            table: vec![('A', 'V', -300), ('V', 'A', -80)],
        };
        let font = Font::from_bytes(both.build(), 0).unwrap();
        assert_eq!(second_place(&font, "AV"), 600.0);
        assert_eq!(second_place(&font, "VA"), 700.0);

        // A positioning table whose only feature is not kerning, beside an
        // old table: the old table is used.
        let mut other = blocks();
        other.kerning = Kerning::Positioning {
            feature: *b"cpsp",
            scripts: vec![*b"latn"],
            subtables: vec![PairSubtable::Pairs(vec![('A', 'V', -100)])],
            table: vec![('A', 'V', -300)],
        };
        let font = Font::from_bytes(other.build(), 0).unwrap();
        assert_eq!(font.info().kerning, crate::kern::Source::KernTable);
        assert_eq!(second_place(&font, "AV"), 400.0);
    }

    #[test]
    fn outlines_are_read_once_and_served_again() {
        let font = blocks_font();
        let reader = font.reader();
        let mut outlines = Outlines::new(&reader);
        let h = font.glyph('H').unwrap();
        let first = outlines.of(h).to_vec();
        assert_eq!(outlines.of(h), first.as_slice());
        assert_eq!(first, font.outline(h));
        assert!(outlines.of(font.glyph(' ').unwrap()).is_empty());
    }
}
