//! A font made in code, for tests: every outline, width and kerning value
//! is a round number chosen here, so a test can say exactly where each
//! point of a line of text must fall.
//!
//! The repository holds no font but the bundled ones, and those are what
//! they are; a test of layout arithmetic needs a font it can do sums with.
//! [`TestFont::build`] writes a real TrueType file, table by table, from
//! the OpenType specification, and the tests read it back through the same
//! code as any other font.
//!
//! [`blocks`] is the font most tests use.

/// One point of a glyph's contour, in font units with `y` up, as a
/// TrueType file holds it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct P {
    pub x: i16,
    pub y: i16,
    /// Whether the point is on the curve; one that is not is the control
    /// point of a quadratic curve.
    pub on: bool,
}

/// A point on the curve.
pub(crate) const fn on(x: i16, y: i16) -> P {
    P { x, y, on: true }
}

/// A control point.
pub(crate) const fn off(x: i16, y: i16) -> P {
    P { x, y, on: false }
}

/// A rectangle, running clockwise as a TrueType outline does (`y` up).
pub(crate) fn rect(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<P> {
    vec![on(x0, y0), on(x0, y1), on(x1, y1), on(x1, y0)]
}

/// One glyph of a test font.
#[derive(Debug, Clone)]
pub(crate) struct TestGlyph {
    /// The character it draws, if any.
    pub character: Option<char>,
    pub advance: u16,
    pub contours: Vec<Vec<P>>,
}

fn glyph(character: char, advance: u16, contours: Vec<Vec<P>>) -> TestGlyph {
    TestGlyph {
        character: Some(character),
        advance,
        contours,
    }
}

/// Where a test font keeps its kerning.
#[derive(Debug, Clone, Default)]
pub(crate) enum Kerning {
    #[default]
    None,
    /// An old-style `kern` table: pairs of characters and a value.
    Table(Vec<(char, char, i16)>),
    /// A positioning table with one lookup, under the feature tagged
    /// `feature` (`kern`, for kerning that is to be found), holding these
    /// subtables in order, under the script tags given. With `table`, an
    /// old-style `kern` table as well.
    Positioning {
        feature: [u8; 4],
        scripts: Vec<[u8; 4]>,
        subtables: Vec<PairSubtable>,
        table: Vec<(char, char, i16)>,
    },
}

/// One pair-adjustment subtable of a test font's positioning table.
#[derive(Debug, Clone)]
pub(crate) enum PairSubtable {
    /// Pairs listed one by one.
    Pairs(Vec<(char, char, i16)>),
    /// Classes: the first glyphs each with a class from 1 up, likewise the
    /// second glyphs, and a value for each class pair as `(first class,
    /// second class, value)`. Class 0 is every other glyph.
    Classes {
        first: Vec<(char, u16)>,
        second: Vec<(char, u16)>,
        values: Vec<(u16, u16, i16)>,
    },
}

/// A font to be built.
#[derive(Debug, Clone)]
pub(crate) struct TestFont {
    pub family: &'static str,
    pub style: &'static str,
    pub units_per_em: u16,
    pub ascent: i16,
    /// Below the baseline, so negative.
    pub descent: i16,
    pub line_gap: i16,
    /// What the font states as its cap height and x-height; `None` leaves
    /// the table that states them out.
    pub heights: Option<(i16, i16)>,
    /// Glyph 0, which every font must have, is added in front of these.
    pub glyphs: Vec<TestGlyph>,
    pub kerning: Kerning,
}

/// The font most tests use: square-cut letters on a thousand-unit em.
///
/// | Character | Advance | Outline (y up) |
/// |---|---|---|
/// | space | 250 | none |
/// | `H` | 700 | a block from (50, 0) to (650, 700) |
/// | `I` | 300 | a bar from (100, 0) to (200, 700) |
/// | `o` | 600 | a square ring: (50, 0)–(550, 500) with a hole (150, 100)–(450, 400) |
/// | `p` | 300 | a bar from (100, −200) to (200, 500): it has a descender |
/// | `A` | 700 | a triangle, point up: (0, 0), (350, 700), (700, 0) |
/// | `V` | 700 | a triangle, point down: (0, 700), (700, 700), (350, 0) |
/// | `c` | 500 | a quarter round: from (0, 0) curving through the corner (0, 500) to (500, 500), then (500, 0) |
/// | `T` | 600 | a bar (0, 600)–(600, 700) on a stem (250, 0)–(350, 600); the two meet edge to edge |
/// | `.` | 200 | a dot from (50, 0) to (150, 100) |
/// | `-` | 400 | a dash from (50, 300) to (350, 400) |
/// | `'` | 200 | a tick from (50, 500) to (150, 700) |
///
/// Ascent 800, descent 200, no line gap; cap height 700, x-height 500.
/// It kerns `AV` by −100 and `VA` by −80 in a `kern` table unless
/// `kerning` is replaced.
pub(crate) fn blocks() -> TestFont {
    TestFont {
        family: "Blocks",
        style: "Regular",
        units_per_em: 1000,
        ascent: 800,
        descent: -200,
        line_gap: 0,
        heights: Some((700, 500)),
        glyphs: vec![
            glyph(' ', 250, vec![]),
            glyph('H', 700, vec![rect(50, 0, 650, 700)]),
            glyph('I', 300, vec![rect(100, 0, 200, 700)]),
            glyph(
                'o',
                600,
                vec![
                    rect(50, 0, 550, 500),
                    // The hole runs the other way.
                    vec![on(150, 100), on(450, 100), on(450, 400), on(150, 400)],
                ],
            ),
            glyph('p', 300, vec![rect(100, -200, 200, 500)]),
            glyph('A', 700, vec![vec![on(0, 0), on(350, 700), on(700, 0)]]),
            glyph('V', 700, vec![vec![on(0, 700), on(700, 700), on(350, 0)]]),
            glyph(
                'c',
                500,
                vec![vec![on(0, 0), off(0, 500), on(500, 500), on(500, 0)]],
            ),
            glyph(
                'T',
                600,
                vec![rect(0, 600, 600, 700), rect(250, 0, 350, 600)],
            ),
            glyph('.', 200, vec![rect(50, 0, 150, 100)]),
            glyph('-', 400, vec![rect(50, 300, 350, 400)]),
            glyph('\'', 200, vec![rect(50, 500, 150, 700)]),
        ],
        kerning: Kerning::Table(vec![('A', 'V', -100), ('V', 'A', -80)]),
    }
}

/// The bytes of [`blocks`], and the font read from them.
pub(crate) fn blocks_font() -> crate::font::Font {
    crate::font::Font::from_bytes(blocks().build(), 0).expect("the test font reads")
}

/// Big-endian bytes, as a font file holds every number.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u8(&mut self, value: u8) -> &mut Self {
        self.0.push(value);
        self
    }
    fn u16(&mut self, value: u16) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }
    fn i16(&mut self, value: i16) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }
    fn u32(&mut self, value: u32) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }
    fn tag(&mut self, tag: &[u8; 4]) -> &mut Self {
        self.0.extend(tag);
        self
    }
    fn zeros(&mut self, count: usize) -> &mut Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend(bytes);
        self
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    /// Pads with zeros to a multiple of four bytes.
    fn align(&mut self) -> &mut Self {
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        self
    }
    /// Writes `value` over the two bytes at `at`.
    fn set_u16(&mut self, at: usize, value: u16) {
        self.0[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
}

fn to_u16(value: usize) -> u16 {
    u16::try_from(value).expect("the test font's tables are small")
}

impl TestFont {
    /// Every glyph, with glyph 0 in front.
    fn all_glyphs(&self) -> Vec<TestGlyph> {
        let mut glyphs = vec![TestGlyph {
            character: None,
            advance: self.units_per_em / 2,
            contours: Vec::new(),
        }];
        glyphs.extend(self.glyphs.iter().cloned());
        glyphs
    }

    /// The number of the glyph that draws `character`.
    pub(crate) fn glyph_of(&self, character: char) -> u16 {
        let position = self
            .glyphs
            .iter()
            .position(|glyph| glyph.character == Some(character))
            .unwrap_or_else(|| panic!("the test font has no {character:?}"));
        to_u16(position + 1)
    }

    /// The font as the bytes of a TrueType file.
    pub(crate) fn build(&self) -> Vec<u8> {
        let glyphs = self.all_glyphs();
        let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();

        let (glyf, loca) = self.glyf_and_loca(&glyphs);
        tables.push((*b"head", self.head()));
        tables.push((*b"hhea", self.hhea(&glyphs)));
        tables.push((*b"maxp", self.maxp(&glyphs)));
        tables.push((*b"hmtx", self.hmtx(&glyphs)));
        tables.push((*b"cmap", self.cmap(&glyphs)));
        tables.push((*b"loca", loca));
        tables.push((*b"glyf", glyf));
        tables.push((*b"name", self.name()));
        if let Some(heights) = self.heights {
            tables.push((*b"OS/2", self.os2(heights)));
        }
        match &self.kerning {
            Kerning::None => {}
            Kerning::Table(pairs) => tables.push((*b"kern", self.kern(pairs))),
            Kerning::Positioning {
                feature,
                scripts,
                subtables,
                table,
            } => {
                tables.push((*b"GPOS", self.gpos(feature, scripts, subtables)));
                if !table.is_empty() {
                    tables.push((*b"kern", self.kern(table)));
                }
            }
        }
        // The directory lists tables in order of their tags.
        tables.sort_by_key(|(tag, _)| *tag);

        let count = to_u16(tables.len());
        let mut file = Bytes::default();
        file.u32(0x0001_0000).u16(count);
        // Three fields that help a binary search and that nothing checks.
        file.u16(0).u16(0).u16(0);
        let mut offset = 12 + 16 * tables.len();
        for (tag, data) in &tables {
            file.tag(tag)
                .u32(0)
                .u32(u32::try_from(offset).unwrap())
                .u32(u32::try_from(data.len()).unwrap());
            offset += data.len().next_multiple_of(4);
        }
        for (_, data) in &tables {
            file.bytes(data).align();
        }
        file.0
    }

    fn head(&self) -> Vec<u8> {
        let mut table = Bytes::default();
        table
            .u32(0x0001_0000) // version
            .u32(0x0001_0000) // font revision
            .u32(0) // checksum adjustment
            .u32(0x5F0F_3CF5) // magic number
            .u16(0) // flags
            .u16(self.units_per_em)
            .zeros(16) // created, modified
            .i16(0)
            .i16(self.descent)
            .i16(1000)
            .i16(self.ascent) // bounding box
            .u16(0) // mac style
            .u16(8) // lowest readable size
            .i16(2) // direction hint
            .i16(1) // long offsets in `loca`
            .i16(0); // glyph data format
        table.0
    }

    fn hhea(&self, glyphs: &[TestGlyph]) -> Vec<u8> {
        let widest = glyphs.iter().map(|glyph| glyph.advance).max().unwrap_or(0);
        let mut table = Bytes::default();
        table
            .u32(0x0001_0000)
            .i16(self.ascent)
            .i16(self.descent)
            .i16(self.line_gap)
            .u16(widest)
            .zeros(6) // side bearings and extent
            .i16(1) // caret slope rise
            .zeros(4) // caret slope run and offset
            .zeros(8) // reserved
            .i16(0) // metric data format
            .u16(to_u16(glyphs.len()));
        table.0
    }

    fn maxp(&self, glyphs: &[TestGlyph]) -> Vec<u8> {
        let most_points = glyphs
            .iter()
            .map(|glyph| glyph.contours.iter().map(Vec::len).sum::<usize>())
            .max()
            .unwrap_or(0);
        let most_contours = glyphs
            .iter()
            .map(|glyph| glyph.contours.len())
            .max()
            .unwrap_or(0);
        let mut table = Bytes::default();
        table
            .u32(0x0001_0000)
            .u16(to_u16(glyphs.len()))
            .u16(to_u16(most_points))
            .u16(to_u16(most_contours))
            .zeros(4) // composite glyphs: none
            .u16(1) // zones
            .zeros(18); // the rest concerns instructions, of which there are none
        table.0
    }

    fn hmtx(&self, glyphs: &[TestGlyph]) -> Vec<u8> {
        let mut table = Bytes::default();
        for glyph in glyphs {
            let left = glyph
                .contours
                .iter()
                .flatten()
                .map(|point| point.x)
                .min()
                .unwrap_or(0);
            table.u16(glyph.advance).i16(left);
        }
        table.0
    }

    fn cmap(&self, glyphs: &[TestGlyph]) -> Vec<u8> {
        // One segment a character, in order of code, and the closing
        // segment the format requires.
        let mut mapped: Vec<(u16, u16)> = glyphs
            .iter()
            .enumerate()
            .filter_map(|(index, glyph)| {
                let code = u16::try_from(u32::from(glyph.character?)).expect("a basic character");
                Some((code, to_u16(index)))
            })
            .collect();
        mapped.sort_unstable();
        let segments = mapped.len() + 1;

        let mut subtable = Bytes::default();
        subtable
            .u16(4) // format
            .u16(to_u16(16 + 8 * segments)) // length
            .u16(0) // language
            .u16(to_u16(2 * segments))
            .zeros(6); // search hints
        for &(code, _) in &mapped {
            subtable.u16(code);
        }
        subtable.u16(0xFFFF).u16(0);
        for &(code, _) in &mapped {
            subtable.u16(code);
        }
        subtable.u16(0xFFFF);
        for &(code, glyph) in &mapped {
            subtable.u16(glyph.wrapping_sub(code));
        }
        subtable.u16(1);
        subtable.zeros(2 * segments); // no range offsets

        let mut table = Bytes::default();
        // One subtable, for Windows, Unicode.
        table.u16(0).u16(1).u16(3).u16(1).u32(12).bytes(&subtable.0);
        table.0
    }

    fn glyf_and_loca(&self, glyphs: &[TestGlyph]) -> (Vec<u8>, Vec<u8>) {
        let mut glyf = Bytes::default();
        let mut loca = Bytes::default();
        for glyph in glyphs {
            loca.u32(u32::try_from(glyf.len()).unwrap());
            let points: Vec<P> = glyph.contours.iter().flatten().copied().collect();
            if points.is_empty() {
                continue;
            }
            let bound = |pick: fn(&P) -> i16, most: bool| {
                let values = points.iter().map(pick);
                if most { values.max() } else { values.min() }.unwrap_or(0)
            };
            glyf.i16(i16::try_from(glyph.contours.len()).unwrap())
                .i16(bound(|p| p.x, false))
                .i16(bound(|p| p.y, false))
                .i16(bound(|p| p.x, true))
                .i16(bound(|p| p.y, true));
            let mut last = 0usize;
            for contour in &glyph.contours {
                last += contour.len();
                glyf.u16(to_u16(last - 1));
            }
            glyf.u16(0); // no instructions
            // One flag a point; coordinates as full-width steps from the
            // point before, which needs no further flags.
            for point in &points {
                glyf.u8(u8::from(point.on));
            }
            for pick in [(|p: &P| p.x) as fn(&P) -> i16, |p: &P| p.y] {
                let mut previous = 0i16;
                for point in &points {
                    glyf.i16(pick(point) - previous);
                    previous = pick(point);
                }
            }
            glyf.align();
        }
        loca.u32(u32::try_from(glyf.len()).unwrap());
        (glyf.0, loca.0)
    }

    fn name(&self) -> Vec<u8> {
        let full = format!("{} {}", self.family, self.style);
        let names: [(u16, &str); 5] = [
            (0, "Made for tests; no rights reserved"),
            (1, self.family),
            (2, self.style),
            (4, &full),
            (5, "Version 1.000"),
        ];
        let mut strings = Bytes::default();
        let mut records = Bytes::default();
        for (id, text) in names {
            let start = strings.len();
            for unit in text.encode_utf16() {
                strings.u16(unit);
            }
            // Windows, Unicode, English as written in the United States.
            records
                .u16(3)
                .u16(1)
                .u16(0x0409)
                .u16(id)
                .u16(to_u16(strings.len() - start))
                .u16(to_u16(start));
        }
        let mut table = Bytes::default();
        table
            .u16(0)
            .u16(to_u16(names.len()))
            .u16(to_u16(6 + records.len()))
            .bytes(&records.0)
            .bytes(&strings.0);
        table.0
    }

    fn os2(&self, (cap_height, x_height): (i16, i16)) -> Vec<u8> {
        let mut table = Bytes::default();
        table
            .u16(4) // version
            .i16(500) // average width
            .u16(400) // weight
            .u16(5) // width
            .zeros(2) // embedding
            .zeros(20) // subscript, superscript, strikeout
            .zeros(2) // family class
            .zeros(10) // panose
            .zeros(16) // Unicode ranges
            .tag(b"TEST")
            .u16(0x0040) // regular
            .u16(0x20)
            .u16(0x7A)
            .i16(self.ascent)
            .i16(self.descent)
            .i16(self.line_gap)
            .u16(self.ascent.unsigned_abs())
            .u16(self.descent.unsigned_abs())
            .zeros(8) // code pages
            .i16(x_height)
            .i16(cap_height)
            .zeros(6);
        assert_eq!(table.len(), 96);
        table.0
    }

    fn kern(&self, pairs: &[(char, char, i16)]) -> Vec<u8> {
        let mut pairs: Vec<(u16, u16, i16)> = pairs
            .iter()
            .map(|&(left, right, value)| (self.glyph_of(left), self.glyph_of(right), value))
            .collect();
        pairs.sort_unstable();
        let mut table = Bytes::default();
        table
            .u16(0) // version
            .u16(1) // one subtable
            .u16(0)
            .u16(to_u16(14 + 6 * pairs.len()))
            .u16(0x0001) // horizontal kerning, format 0
            .u16(to_u16(pairs.len()))
            .zeros(6); // search hints
        for (left, right, value) in pairs {
            table.u16(left).u16(right).i16(value);
        }
        table.0
    }

    /// A coverage table: the glyphs a subtable speaks for, in order.
    fn coverage(glyphs: &[u16]) -> Vec<u8> {
        let mut table = Bytes::default();
        table.u16(1).u16(to_u16(glyphs.len()));
        for &glyph in glyphs {
            table.u16(glyph);
        }
        table.0
    }

    /// A class definition: each glyph listed with its class.
    fn class_definition(classes: &[(u16, u16)]) -> Vec<u8> {
        let mut table = Bytes::default();
        table.u16(2).u16(to_u16(classes.len()));
        for &(glyph, class) in classes {
            table.u16(glyph).u16(glyph).u16(class);
        }
        table.0
    }

    fn pair_subtable(&self, subtable: &PairSubtable) -> Vec<u8> {
        /// The value format that holds a change of advance and nothing
        /// else.
        const ADVANCE: u16 = 0x0004;
        let mut table = Bytes::default();
        match subtable {
            PairSubtable::Pairs(pairs) => {
                let mut pairs: Vec<(u16, u16, i16)> = pairs
                    .iter()
                    .map(|&(left, right, value)| (self.glyph_of(left), self.glyph_of(right), value))
                    .collect();
                pairs.sort_unstable();
                let mut firsts: Vec<u16> = pairs.iter().map(|pair| pair.0).collect();
                firsts.dedup();
                table
                    .u16(1)
                    .u16(0)
                    .u16(ADVANCE)
                    .u16(0)
                    .u16(to_u16(firsts.len()));
                let offsets = table.len();
                table.zeros(2 * firsts.len());
                for (index, &first) in firsts.iter().enumerate() {
                    let at = to_u16(table.len());
                    table.set_u16(offsets + 2 * index, at);
                    let seconds: Vec<_> = pairs.iter().filter(|pair| pair.0 == first).collect();
                    table.u16(to_u16(seconds.len()));
                    for pair in seconds {
                        table.u16(pair.1).i16(pair.2);
                    }
                }
                let at = to_u16(table.len());
                table.set_u16(2, at);
                table.bytes(&Self::coverage(&firsts));
            }
            PairSubtable::Classes {
                first,
                second,
                values,
            } => {
                let numbered = |list: &[(char, u16)]| {
                    let mut list: Vec<(u16, u16)> = list
                        .iter()
                        .map(|&(character, class)| (self.glyph_of(character), class))
                        .collect();
                    list.sort_unstable();
                    list
                };
                let (first, second) = (numbered(first), numbered(second));
                let count =
                    |list: &[(u16, u16)]| list.iter().map(|entry| entry.1).max().unwrap_or(0) + 1;
                let (first_count, second_count) = (count(&first), count(&second));
                table
                    .u16(2)
                    .u16(0)
                    .u16(ADVANCE)
                    .u16(0)
                    .u16(0)
                    .u16(0)
                    .u16(first_count)
                    .u16(second_count);
                for one in 0..first_count {
                    for two in 0..second_count {
                        let value = values
                            .iter()
                            .find(|entry| entry.0 == one && entry.1 == two)
                            .map_or(0, |entry| entry.2);
                        table.i16(value);
                    }
                }
                let covered: Vec<u16> = first.iter().map(|entry| entry.0).collect();
                let at = to_u16(table.len());
                table.set_u16(2, at);
                table.bytes(&Self::coverage(&covered));
                let at = to_u16(table.len());
                table.set_u16(8, at);
                table.bytes(&Self::class_definition(&first));
                let at = to_u16(table.len());
                table.set_u16(10, at);
                table.bytes(&Self::class_definition(&second));
            }
        }
        table.0
    }

    fn gpos(&self, feature: &[u8; 4], scripts: &[[u8; 4]], subtables: &[PairSubtable]) -> Vec<u8> {
        // The script list: every script points at one language system,
        // which asks for feature 0.
        let mut scripts: Vec<[u8; 4]> = scripts.to_vec();
        scripts.sort_unstable();
        let mut script_list = Bytes::default();
        script_list.u16(to_u16(scripts.len()));
        let script_table = to_u16(2 + 6 * scripts.len());
        for tag in &scripts {
            script_list.tag(tag).u16(script_table);
        }
        // The script: a default language system at offset 4, no others.
        script_list.u16(4).u16(0);
        // The language system: no required feature, one feature, number 0.
        script_list.u16(0).u16(0xFFFF).u16(1).u16(0);

        // The feature list: one feature, which uses lookup 0.
        let mut feature_list = Bytes::default();
        feature_list.u16(1).tag(feature).u16(8).u16(0).u16(1).u16(0);

        // The lookup list: one lookup of pair adjustments.
        let built: Vec<Vec<u8>> = subtables
            .iter()
            .map(|subtable| self.pair_subtable(subtable))
            .collect();
        let mut lookup = Bytes::default();
        lookup.u16(2).u16(0).u16(to_u16(built.len()));
        let mut at = 6 + 2 * built.len();
        for subtable in &built {
            lookup.u16(to_u16(at));
            at += subtable.len();
        }
        for subtable in &built {
            lookup.bytes(subtable);
        }
        let mut lookup_list = Bytes::default();
        lookup_list.u16(1).u16(4).bytes(&lookup.0);

        let mut table = Bytes::default();
        let scripts_at = 10;
        let features_at = scripts_at + script_list.len();
        let lookups_at = features_at + feature_list.len();
        table
            .u16(1)
            .u16(0)
            .u16(to_u16(scripts_at))
            .u16(to_u16(features_at))
            .u16(to_u16(lookups_at))
            .bytes(&script_list.0)
            .bytes(&feature_list.0)
            .bytes(&lookup_list.0);
        table.0
    }
}
