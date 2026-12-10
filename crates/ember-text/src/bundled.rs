//! The fonts that ship inside Emberline, so that text set on Windows comes
//! out the same on a Mac (brief section 4.3).
//!
//! All are under the SIL Open Font License 1.1 and are held here exactly as
//! they were published. `fonts/README.md` in this crate records where each
//! came from and what the licence asks; each font's licence text is part of
//! the program ([`Bundled::license`]) so that whatever ships the fonts can
//! show it.

use ember_core::error::Result;

use crate::font::Font;

/// The licence every bundled font is under.
pub const LICENSE_NAME: &str = "SIL Open Font License 1.1";

/// One bundled font family.
#[derive(Debug)]
pub struct Bundled {
    /// The name the font is asked for by: lower case, no spaces.
    pub id: &'static str,
    /// The family's name.
    pub family: &'static str,
    /// What kind of face it is, in a word or two.
    pub kind: &'static str,
    /// What it suits on an engraving.
    pub suits: &'static str,
    /// The font file, under this crate's `fonts` folder, as published.
    pub file: &'static str,
    /// The SHA-256 of the font file, in lower-case hexadecimal.
    pub sha256: &'static str,
    /// The licence text that was published with the font: the SIL Open
    /// Font License 1.1, headed by the font's copyright notice.
    pub license: &'static str,
    /// The weight the font is given when none is asked for, for a family
    /// with a range of weights; `None` for a family that has one.
    pub weight: Option<f64>,
    data: &'static [u8],
}

impl Bundled {
    /// The font, at the weight it is given when none is asked for.
    pub fn font(&self) -> Result<Font> {
        let font = Font::from_static(self.data, 0)?;
        match self.weight {
            Some(weight) => font.with_weight(weight),
            None => Ok(font),
        }
    }

    /// The font's copyright notice: the first line of its licence text.
    pub fn copyright(&self) -> &'static str {
        self.license.lines().next().unwrap_or_default().trim()
    }

    /// The bytes of the font file.
    pub fn bytes(&self) -> &'static [u8] {
        self.data
    }
}

/// Every bundled font, in the order they are offered: a sans serif first,
/// which is the one used when no font is named.
pub const ALL: [Bundled; 7] = [
    Bundled {
        id: "montserrat",
        family: "Montserrat",
        kind: "sans serif",
        suits: "names and plain lettering; sturdy at any size",
        file: "montserrat/Montserrat[wght].ttf",
        sha256: "0f7b311b2f3279e4eef9b2f968bcdbab6e28f4daeb1f049f4f278a902bcd82f7",
        license: include_str!("../fonts/montserrat/OFL.txt"),
        // The file's own default is its thinnest weight, which is too fine
        // a line to engrave well. SemiBold holds up on a tumbler.
        weight: Some(600.0),
        data: include_bytes!("../fonts/montserrat/Montserrat[wght].ttf"),
    },
    Bundled {
        id: "baskerville",
        family: "Libre Baskerville",
        kind: "serif",
        suits: "formal names, dates and inscriptions",
        file: "librebaskerville/LibreBaskerville[wght].ttf",
        sha256: "05a95421961341c5b2556285e8415df9db27dab4f4abe22b446b3c6a8b916c5d",
        license: include_str!("../fonts/librebaskerville/OFL.txt"),
        weight: Some(400.0),
        data: include_bytes!("../fonts/librebaskerville/LibreBaskerville[wght].ttf"),
    },
    Bundled {
        id: "bebas",
        family: "Bebas Neue",
        kind: "condensed capitals",
        suits: "tall narrow capitals; long names in little width",
        file: "bebasneue/BebasNeue-Regular.ttf",
        sha256: "08e4623805102d819f58601e46e345648846075e363b2ceb23313c2d1c83ec73",
        license: include_str!("../fonts/bebasneue/OFL.txt"),
        weight: None,
        data: include_bytes!("../fonts/bebasneue/BebasNeue-Regular.ttf"),
    },
    Bundled {
        id: "alfa-slab",
        family: "Alfa Slab One",
        kind: "heavy slab serif",
        suits: "bold marks on wood and leather",
        file: "alfaslabone/AlfaSlabOne-Regular.ttf",
        sha256: "28664afa698a3393bd5a29eec750230a0645c5301d62200e5f2d3a027fb2299d",
        license: include_str!("../fonts/alfaslabone/OFL.txt"),
        weight: None,
        data: include_bytes!("../fonts/alfaslabone/AlfaSlabOne-Regular.ttf"),
    },
    Bundled {
        id: "great-vibes",
        family: "Great Vibes",
        kind: "formal script",
        suits: "flowing names for gifts and weddings; fine lines, so keep it large",
        file: "greatvibes/GreatVibes-Regular.ttf",
        sha256: "8d509802186f1b51572531ecf313e8098f9a5bfdfaca93f0c9b34467f9982d15",
        license: include_str!("../fonts/greatvibes/OFL.txt"),
        weight: None,
        data: include_bytes!("../fonts/greatvibes/GreatVibes-Regular.ttf"),
    },
    Bundled {
        id: "pacifico",
        family: "Pacifico",
        kind: "brush script",
        suits: "friendly joined-up names; thick strokes that engrave well",
        file: "pacifico/Pacifico-Regular.ttf",
        sha256: "5b6c0d5334a7bf77dea52b975c5a0c408878c0f7115ed5b6fb151f634b7bf701",
        license: include_str!("../fonts/pacifico/OFL.txt"),
        weight: None,
        data: include_bytes!("../fonts/pacifico/Pacifico-Regular.ttf"),
    },
    Bundled {
        id: "cinzel",
        family: "Cinzel",
        kind: "inscription capitals",
        suits: "monograms and initials; capitals in the Roman manner",
        file: "cinzel/Cinzel[wght].ttf",
        sha256: "f4d83d34d1f6c741193e4acf4b3dff9531e5a67b6aa65228d00a7db72a4e0f34",
        license: include_str!("../fonts/cinzel/OFL.txt"),
        weight: Some(400.0),
        data: include_bytes!("../fonts/cinzel/Cinzel[wght].ttf"),
    },
];

/// The font used when none is named: the first of [`ALL`].
pub fn default() -> &'static Bundled {
    &ALL[0]
}

/// The bundled font called `name`, by its id or its family name. Capitals,
/// spaces, hyphens and underscores make no difference: `great-vibes`,
/// `Great Vibes` and `greatvibes` are one font.
pub fn find(name: &str) -> Option<&'static Bundled> {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(|character| !matches!(character, ' ' | '-' | '_'))
            .flat_map(char::to_lowercase)
            .collect()
    };
    let wanted = plain(name);
    ALL.iter()
        .find(|font| plain(font.id) == wanted || plain(font.family) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kern::Source;
    use crate::shape::{Spacing, shape};

    /// The largest whole number whose `power`th power is at most `value`.
    fn root(value: u128, power: u32) -> u128 {
        let (mut low, mut high) = (0u128, 1u128 << 40);
        while low + 1 < high {
            let middle = (low + high) / 2;
            if middle.pow(power) <= value {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }

    /// SHA-256, from the standard (FIPS 180-4), for checking the font
    /// files against the record. Its constants are worked out as the
    /// standard defines them, from the roots of the first primes, not
    /// copied.
    fn sha256(data: &[u8]) -> String {
        let primes: Vec<u128> = (2u128..)
            .filter(|n| (2..*n).all(|d| n % d != 0))
            .take(64)
            .collect();
        // The first 32 bits of the fractional parts of the square roots
        // of the first eight primes, and of the cube roots of the first
        // sixty-four.
        let mut state: Vec<u32> = primes[..8]
            .iter()
            .map(|&p| root(p << 64, 2) as u32)
            .collect();
        let round: Vec<u32> = primes.iter().map(|&p| root(p << 96, 3) as u32).collect();

        let mut message = data.to_vec();
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend((data.len() as u64 * 8).to_be_bytes());
        for block in message.chunks(64) {
            let mut w = [0u32; 64];
            for (word, bytes) in w.iter_mut().zip(block.chunks(4)) {
                *word = u32::from_be_bytes(bytes.try_into().unwrap());
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let mut v: [u32; 8] = state.clone().try_into().unwrap();
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let choose = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7]
                    .wrapping_add(s1)
                    .wrapping_add(choose)
                    .wrapping_add(round[i])
                    .wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let majority = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(majority);
                v = [
                    t1.wrapping_add(t2),
                    v[0],
                    v[1],
                    v[2],
                    v[3].wrapping_add(t1),
                    v[4],
                    v[5],
                    v[6],
                ];
            }
            for (held, value) in state.iter_mut().zip(v) {
                *held = held.wrapping_add(value);
            }
        }
        state.iter().map(|word| format!("{word:08x}")).collect()
    }

    #[test]
    fn the_checksum_is_the_standards() {
        // The standard's own examples.
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn every_font_file_is_the_one_that_was_recorded() {
        for font in &ALL {
            assert_eq!(
                sha256(font.bytes()),
                font.sha256,
                "{} is not the file that was recorded",
                font.file
            );
        }
    }

    #[test]
    fn every_font_is_under_the_open_font_license_and_says_so_itself() {
        assert_eq!(LICENSE_NAME, "SIL Open Font License 1.1");
        for bundled in &ALL {
            // The text that was published with the font.
            let text = bundled.license;
            assert!(
                text.contains("SIL OPEN FONT LICENSE Version 1.1"),
                "{}",
                bundled.id
            );
            assert!(text.contains("PERMISSION & CONDITIONS"), "{}", bundled.id);
            assert!(
                bundled.copyright().starts_with("Copyright"),
                "{}: {:?}",
                bundled.id,
                bundled.copyright()
            );
            // And the font file's own statement of its licence.
            let font = bundled.font().unwrap();
            let stated = font.info().license.clone().unwrap_or_default();
            assert!(
                stated.contains("SIL Open Font License, Version 1.1"),
                "{} states its licence as {stated:?}",
                bundled.id
            );
        }
    }

    #[test]
    fn the_document_records_every_font() {
        let document = include_str!("../fonts/README.md");
        for font in &ALL {
            for fact in [font.family, font.file, font.sha256, font.copyright()] {
                // The document's tables write a bar inside a cell with a
                // backslash before it.
                let escaped = fact.replace('|', "\\|");
                assert!(
                    document.contains(fact) || document.contains(&escaped),
                    "fonts/README.md does not mention {fact:?}"
                );
            }
        }
        // Nothing is listed there that is not bundled.
        let listed = document.matches(".ttf` |").count();
        assert_eq!(
            listed,
            ALL.len(),
            "fonts/README.md lists {listed} font files"
        );
    }

    #[test]
    fn a_font_is_found_by_its_id_or_its_family_however_it_is_written() {
        assert_eq!(default().id, "montserrat");
        for name in [
            "great-vibes",
            "Great Vibes",
            "greatvibes",
            "GREAT_VIBES",
            " great vibes",
        ] {
            assert_eq!(
                find(name).map(|font| font.id),
                Some("great-vibes"),
                "{name:?}"
            );
        }
        assert_eq!(
            find("Libre Baskerville").map(|font| font.id),
            Some("baskerville")
        );
        assert_eq!(
            find("baskerville").map(|font| font.family),
            Some("Libre Baskerville")
        );
        assert!(find("Helvetica").is_none());
        assert!(find("").is_none());
        // Ids are plain, and no two fonts answer to one name.
        for (index, font) in ALL.iter().enumerate() {
            assert!(
                font.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{}",
                font.id
            );
            for other in &ALL[..index] {
                assert_ne!(font.id, other.id);
                assert_ne!(font.family, other.family);
            }
            assert_eq!(find(font.id).map(|found| found.id), Some(font.id));
            assert_eq!(find(font.family).map(|found| found.id), Some(font.id));
        }
    }

    #[test]
    fn every_font_reads_and_has_the_letters_names_are_made_of() {
        let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let marks = " .,'-&!?()\u{2019}\u{2013}";
        let accented = "ÀÁÂÄÅÆÇÈÉÊËÍÎÏÑÓÔÖØÚÜàáâäåæçèéêëíîïñóôöøúüßŁłŠšŽžŐőĞğ";
        for bundled in &ALL {
            let font = bundled.font().unwrap();
            assert_eq!(font.family(), bundled.family);
            assert_eq!(font.info().kerning, Source::Positioning, "{}", bundled.id);
            let missing: String = letters
                .chars()
                .chain(marks.chars())
                .chain(accented.chars())
                .filter(|&character| !font.has(character))
                .collect();
            assert_eq!(missing, "", "{} lacks these", bundled.id);
            // A capital H stands on the baseline and has some height.
            let metrics = font.metrics();
            assert!(
                metrics.cap_height > 0.5 * metrics.units_per_em,
                "{}",
                bundled.id
            );
            assert!(!font.outline(font.glyph('H').unwrap()).is_empty());
        }
    }

    fn kerning(font: &Font, pair: &str) -> f64 {
        let kerned = shape(font, pair, &Spacing::default()).unwrap().advance;
        let plain = Spacing {
            kerning: false,
            ..Spacing::default()
        };
        kerned - shape(font, pair, &plain).unwrap().advance
    }

    /// The kerning read from the bundled fonts, pinned. These are the
    /// fonts' own values as this crate reads them, in font units of a
    /// thousand to the em; a change here means the reading has changed.
    #[test]
    fn the_fonts_own_kerning_is_read() {
        let font = |id: &str| find(id).unwrap().font().unwrap();
        assert_eq!(kerning(&font("montserrat"), "AV"), -37.0);
        assert_eq!(kerning(&font("montserrat"), "To"), -55.0);
        assert_eq!(kerning(&font("baskerville"), "To"), -111.0);
        assert_eq!(kerning(&font("bebas"), "LT"), -78.0);
        assert_eq!(kerning(&font("alfa-slab"), "AV"), -110.0);
        assert_eq!(kerning(&font("cinzel"), "AV"), -105.0);
        assert_eq!(kerning(&font("pacifico"), "To"), -90.0);
        assert_eq!(kerning(&font("great-vibes"), "To"), -23.0);
        // Every upright face draws an A and a V together, and leaves two
        // figures alone or apart.
        for id in ["montserrat", "baskerville", "bebas", "alfa-slab", "cinzel"] {
            assert!(kerning(&font(id), "AV") < 0.0, "{id}");
            assert!(kerning(&font(id), "11") >= 0.0, "{id}");
        }
    }

    #[test]
    fn a_family_with_a_range_of_weights_can_be_set_in_any_of_them() {
        // Montserrat's file is thin by default; here it is semibold.
        let bundled = find("montserrat").unwrap();
        let font = bundled.font().unwrap();
        assert_eq!(font.weight(), 600.0);
        assert_eq!(font.label(), "Montserrat SemiBold");
        let axis = font.axis("wght").unwrap();
        assert_eq!(
            (axis.min, axis.default, axis.max, axis.value),
            (100.0, 100.0, 900.0, 600.0)
        );
        assert_eq!(axis.name, "Weight");

        // A heavier weight has a wider stem, a wider letter, a taller x,
        // and tighter kerning.
        let stem = |font: &Font| {
            let outline = font.outline(font.glyph('I').unwrap());
            let bounds = outline
                .iter()
                .map(|contour| contour.bounds())
                .reduce(|a, b| a.union(b))
                .unwrap();
            bounds.width()
        };
        let light = bundled.font().unwrap().with_weight(300.0).unwrap();
        let black = bundled.font().unwrap().with_weight(900.0).unwrap();
        assert_eq!(black.label(), "Montserrat Black");
        assert!(stem(&light) < stem(&font) && stem(&font) < stem(&black));
        let a = |font: &Font| font.advance(font.glyph('A').unwrap());
        assert!(a(&light) < a(&font) && a(&font) < a(&black));
        assert!(light.metrics().x_height < black.metrics().x_height);
        assert_eq!(
            kerning(&bundled.font().unwrap().with_weight(100.0).unwrap(), "AV"),
            -35.0
        );
        assert_eq!(kerning(&black, "AV"), -40.0);
        // A weight between the named ones is as good as any.
        let between = bundled.font().unwrap().with_weight(650.0).unwrap();
        assert_eq!(between.label(), "Montserrat weight 650");
        assert!(stem(&font) < stem(&between) && stem(&between) < stem(&black));

        // The other two families with a range.
        let range = |id: &str| {
            let font = find(id).unwrap().font().unwrap();
            let axis = font.axis("wght").unwrap();
            (axis.min, axis.max, axis.value)
        };
        assert_eq!(range("baskerville"), (400.0, 700.0, 400.0));
        assert_eq!(range("cinzel"), (400.0, 900.0, 400.0));
        assert_eq!(
            kerning(
                &find("cinzel")
                    .unwrap()
                    .font()
                    .unwrap()
                    .with_weight(900.0)
                    .unwrap(),
                "AV"
            ),
            -125.0
        );
    }

    #[test]
    fn a_weight_outside_the_range_or_of_a_one_weight_font_is_refused() {
        let error = find("montserrat")
            .unwrap()
            .font()
            .unwrap()
            .with_weight(950.0)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid font: axis wght: 950 is outside what Montserrat takes, which is 100 to 900"
        );
        let error = find("pacifico")
            .unwrap()
            .font()
            .unwrap()
            .with_weight(700.0)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid font: weight: Pacifico comes in one weight, Regular"
        );
        // Every family's own default weight is one it has.
        for bundled in &ALL {
            let font = bundled.font().unwrap();
            assert_eq!(
                bundled.weight.is_some(),
                font.axis("wght").is_some(),
                "{}",
                bundled.id
            );
        }
    }
}
