//! The two things Emberline takes from a photo's Exif block: which way up
//! the picture is, and which colour space the camera says it used.
//!
//! An Exif block is a small TIFF file: a header that gives the byte order,
//! then directories of twelve-byte entries, some of which point to further
//! directories. Only three tags are looked for, and everything is read with
//! bounds checks, because the block comes from a file and may say anything.
//! A block that cannot be followed is treated as saying nothing.
//!
//! Written from the Exif standard (CIPA DC-008, "Exif 2.3") and the TIFF 6.0
//! specification.

/// The colour space a camera recorded in a photo's Exif block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExifColor {
    /// The ColorSpace tag says sRGB.
    Srgb,
    /// The tags say Adobe RGB: either ColorSpace says so outright, which
    /// some cameras write, or it says "uncalibrated" and the
    /// interoperability index is `R03`, which is how the standard has a
    /// camera say it.
    AdobeRgb,
    /// ColorSpace says "uncalibrated" and nothing says what that means.
    Uncalibrated,
}

/// What was found in an Exif block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Exif {
    /// The value of the Orientation tag, if there is one. It may be any
    /// number; only 1 to 8 mean something.
    pub orientation: Option<u16>,
    /// The colour space, if the block states one.
    pub color: Option<ExifColor>,
}

const ORIENTATION: u16 = 0x0112;
const EXIF_DIRECTORY: u16 = 0x8769;
const COLOR_SPACE: u16 = 0xA001;
const INTEROPERABILITY_DIRECTORY: u16 = 0xA005;
const INTEROPERABILITY_INDEX: u16 = 0x0001;

/// Field types of TIFF 6.0 that the three tags may have.
const ASCII: u16 = 2;
const SHORT: u16 = 3;
const LONG: u16 = 4;

/// The most entries read from one directory. A real one has a few dozen; the
/// limit only stops a damaged count from costing time.
const MOST_ENTRIES: usize = 1_000;

/// A TIFF file's bytes, read in the byte order its header declares.
struct Tiff<'a> {
    bytes: &'a [u8],
    little_endian: bool,
}

/// One directory entry: the tag, the type and count of its value, and the
/// four bytes that hold the value itself when it is small enough.
struct Entry<'a> {
    tag: u16,
    kind: u16,
    count: u32,
    value: &'a [u8],
}

impl<'a> Tiff<'a> {
    fn new(bytes: &'a [u8]) -> Option<Self> {
        let little_endian = match bytes.get(..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let tiff = Self {
            bytes,
            little_endian,
        };
        (tiff.u16_at(2)? == 42).then_some(tiff)
    }

    fn u16_in(&self, bytes: &[u8]) -> Option<u16> {
        let pair: [u8; 2] = bytes.get(..2)?.try_into().ok()?;
        Some(if self.little_endian {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    }

    fn u32_in(&self, bytes: &[u8]) -> Option<u32> {
        let four: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(if self.little_endian {
            u32::from_le_bytes(four)
        } else {
            u32::from_be_bytes(four)
        })
    }

    fn u16_at(&self, offset: usize) -> Option<u16> {
        self.u16_in(self.bytes.get(offset..)?)
    }

    fn u32_at(&self, offset: usize) -> Option<u32> {
        self.u32_in(self.bytes.get(offset..)?)
    }

    /// The entries of the directory at `offset`; none if it cannot be read.
    fn directory(&self, offset: u32) -> Vec<Entry<'a>> {
        let Ok(start) = usize::try_from(offset) else {
            return Vec::new();
        };
        let Some(count) = self.u16_at(start) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for index in 0..usize::from(count).min(MOST_ENTRIES) {
            let at = start + 2 + index * 12;
            let Some(entry) = self.bytes.get(at..at + 12) else {
                break;
            };
            let (Some(tag), Some(kind), Some(count)) = (
                self.u16_in(entry),
                self.u16_in(&entry[2..]),
                self.u32_in(&entry[4..]),
            ) else {
                break;
            };
            entries.push(Entry {
                tag,
                kind,
                count,
                value: &entry[8..12],
            });
        }
        entries
    }

    /// The value of an entry that holds one whole number, as cameras write
    /// these tags: a 16-bit number, or now and then a 32-bit one.
    fn number(&self, entry: &Entry<'_>) -> Option<u32> {
        if entry.count != 1 {
            return None;
        }
        match entry.kind {
            SHORT => self.u16_in(entry.value).map(u32::from),
            LONG => self.u32_in(entry.value),
            _ => None,
        }
    }
}

/// Reads what Emberline needs from an Exif block, given from its TIFF header
/// on (after the `Exif\0\0` that precedes it in a JPEG). Never fails: a block
/// that makes no sense says nothing.
pub(crate) fn parse(block: &[u8]) -> Exif {
    let mut found = Exif::default();
    let Some(tiff) = Tiff::new(block) else {
        return found;
    };
    let Some(first) = tiff.u32_at(4) else {
        return found;
    };

    let mut exif_directory = None;
    for entry in tiff.directory(first) {
        match entry.tag {
            ORIENTATION => {
                found.orientation = tiff
                    .number(&entry)
                    .and_then(|value| u16::try_from(value).ok());
            }
            EXIF_DIRECTORY => exif_directory = tiff.number(&entry),
            _ => {}
        }
    }

    let Some(exif_directory) = exif_directory else {
        return found;
    };
    let mut color_space = None;
    let mut interoperability = None;
    for entry in tiff.directory(exif_directory) {
        match entry.tag {
            COLOR_SPACE => color_space = tiff.number(&entry),
            INTEROPERABILITY_DIRECTORY => interoperability = tiff.number(&entry),
            _ => {}
        }
    }
    // The index is four characters held in the entry itself: "R98" for
    // sRGB, "R03" for Adobe RGB, each followed by a zero.
    let adobe_by_index = interoperability.is_some_and(|offset| {
        tiff.directory(offset).iter().any(|entry| {
            entry.tag == INTEROPERABILITY_INDEX
                && entry.kind == ASCII
                && entry.value.starts_with(b"R03")
        })
    });
    found.color = match color_space {
        Some(1) => Some(ExifColor::Srgb),
        Some(2) => Some(ExifColor::AdobeRgb),
        Some(0xFFFF) if adobe_by_index => Some(ExifColor::AdobeRgb),
        Some(0xFFFF) => Some(ExifColor::Uncalibrated),
        _ => None,
    };
    found
}

#[cfg(test)]
pub(crate) mod testing {
    //! Exif blocks built by hand, for this module's tests and for the tests
    //! of the readers that use it.

    /// One directory entry to write: tag, type, count and the four value
    /// bytes, already in the block's byte order.
    pub(crate) type Field = (u16, u16, u32, [u8; 4]);

    /// A 16-bit value as the four value bytes of an entry.
    pub(crate) fn short(value: u16, little_endian: bool) -> [u8; 4] {
        let pair = if little_endian {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        };
        [pair[0], pair[1], 0, 0]
    }

    /// A 32-bit value as the four value bytes of an entry.
    pub(crate) fn long(value: u32, little_endian: bool) -> [u8; 4] {
        if little_endian {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    }

    /// A TIFF block made of the given directories, laid out one after the
    /// other from byte 8. `directories[0]` is the first; an entry points at
    /// another directory with [`offset_of`].
    pub(crate) fn block(little_endian: bool, directories: &[Vec<Field>]) -> Vec<u8> {
        let put16 = |out: &mut Vec<u8>, value: u16| {
            out.extend_from_slice(&if little_endian {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            });
        };
        let put32 = |out: &mut Vec<u8>, value: u32| {
            out.extend_from_slice(&if little_endian {
                value.to_le_bytes()
            } else {
                value.to_be_bytes()
            });
        };
        let mut out = Vec::new();
        out.extend_from_slice(if little_endian { b"II" } else { b"MM" });
        put16(&mut out, 42);
        put32(&mut out, 8);
        for directory in directories {
            put16(&mut out, directory.len() as u16);
            for &(tag, kind, count, value) in directory {
                put16(&mut out, tag);
                put16(&mut out, kind);
                put32(&mut out, count);
                out.extend_from_slice(&value);
            }
            put32(&mut out, 0);
        }
        out
    }

    /// Where directory number `index` of [`block`] starts.
    pub(crate) fn offset_of(directories: &[Vec<Field>], index: usize) -> u32 {
        8 + directories[..index]
            .iter()
            .map(|directory| 2 + 12 * directory.len() as u32 + 4)
            .sum::<u32>()
    }

    /// A block that holds an orientation and, in its Exif directory, a
    /// colour space; with `interoperability`, that directory's index too.
    pub(crate) fn photo(
        little_endian: bool,
        orientation: Option<u16>,
        color_space: Option<u16>,
        interoperability: Option<&[u8; 4]>,
    ) -> Vec<u8> {
        // Sizes first, so that the offsets are known; then the same
        // directories again with the offsets filled in.
        let build = |exif_at: u32, interoperability_at: u32| {
            let mut first = Vec::new();
            // A tag that is not looked for, before the one that is.
            first.push((0x010F, 2, 4, *b"Cam\0"));
            if let Some(value) = orientation {
                first.push((0x0112, 3, 1, short(value, little_endian)));
            }
            let mut exif = Vec::new();
            if let Some(value) = color_space {
                exif.push((0xA001, 3, 1, short(value, little_endian)));
            }
            let mut directories = Vec::new();
            if color_space.is_some() || interoperability.is_some() {
                first.push((0x8769, 4, 1, long(exif_at, little_endian)));
            }
            if let Some(index) = interoperability {
                exif.push((0xA005, 4, 1, long(interoperability_at, little_endian)));
                directories.push(first);
                directories.push(exif);
                directories.push(vec![(0x0001, 2, 4, *index)]);
            } else {
                directories.push(first);
                directories.push(exif);
            }
            directories
        };
        let sizes = build(0, 0);
        let exif_at = offset_of(&sizes, 1);
        let interoperability_at = if sizes.len() > 2 {
            offset_of(&sizes, 2)
        } else {
            0
        };
        block(little_endian, &build(exif_at, interoperability_at))
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{block, long, photo, short};
    use super::*;

    #[test]
    fn the_orientation_is_read_in_either_byte_order() {
        for little_endian in [true, false] {
            for value in [1u16, 3, 6, 8] {
                let exif = parse(&photo(little_endian, Some(value), None, None));
                assert_eq!(
                    exif.orientation,
                    Some(value),
                    "little endian: {little_endian}"
                );
                assert_eq!(exif.color, None);
            }
        }
    }

    #[test]
    fn a_number_that_is_not_an_orientation_is_reported_as_it_is() {
        // The reader decides what a value means; this only finds it.
        assert_eq!(
            parse(&photo(true, Some(0), None, None)).orientation,
            Some(0)
        );
        assert_eq!(
            parse(&photo(true, Some(99), None, None)).orientation,
            Some(99)
        );
    }

    #[test]
    fn an_orientation_written_as_a_32_bit_number_is_read_too() {
        for little_endian in [true, false] {
            let bytes = block(
                little_endian,
                &[vec![(0x0112, 4, 1, long(6, little_endian))]],
            );
            assert_eq!(parse(&bytes).orientation, Some(6));
        }
        // A value too large for an orientation is not one.
        let bytes = block(true, &[vec![(0x0112, 4, 1, long(70_000, true))]]);
        assert_eq!(parse(&bytes).orientation, None);
    }

    #[test]
    fn an_orientation_of_another_type_or_count_is_ignored() {
        // A count of two, and a type that is not a whole number.
        let two = block(true, &[vec![(0x0112, 3, 2, short(6, true))]]);
        assert_eq!(parse(&two).orientation, None);
        let text = block(true, &[vec![(0x0112, 2, 1, short(6, true))]]);
        assert_eq!(parse(&text).orientation, None);
    }

    #[test]
    fn the_colour_space_is_read_from_the_exif_directory() {
        for little_endian in [true, false] {
            let srgb = parse(&photo(little_endian, Some(1), Some(1), Some(b"R98\0")));
            assert_eq!(srgb.color, Some(ExifColor::Srgb));
            assert_eq!(srgb.orientation, Some(1));

            // How the standard has a camera say Adobe RGB.
            let adobe = parse(&photo(little_endian, None, Some(0xFFFF), Some(b"R03\0")));
            assert_eq!(adobe.color, Some(ExifColor::AdobeRgb));
            assert_eq!(adobe.orientation, None);

            // How some cameras say it instead.
            let adobe = parse(&photo(little_endian, None, Some(2), None));
            assert_eq!(adobe.color, Some(ExifColor::AdobeRgb));

            let unknown = parse(&photo(little_endian, Some(6), Some(0xFFFF), None));
            assert_eq!(unknown.color, Some(ExifColor::Uncalibrated));
            assert_eq!(unknown.orientation, Some(6));

            // Uncalibrated with an index that is not Adobe RGB's.
            let unknown = parse(&photo(little_endian, None, Some(0xFFFF), Some(b"R98\0")));
            assert_eq!(unknown.color, Some(ExifColor::Uncalibrated));

            // A value the standard does not define says nothing.
            let odd = parse(&photo(little_endian, None, Some(7), None));
            assert_eq!(odd.color, None);
        }
    }

    #[test]
    fn a_block_that_makes_no_sense_says_nothing() {
        let nothing = Exif::default();
        assert_eq!(parse(b""), nothing);
        assert_eq!(parse(b"II"), nothing);
        assert_eq!(parse(b"XX*\0\x08\0\0\0"), nothing);
        // The right byte order, the wrong magic number.
        assert_eq!(parse(b"II+\0\x08\0\0\0"), nothing);
        // A directory offset past the end.
        assert_eq!(parse(b"II*\0\xFF\xFF\xFF\x7F"), nothing);
        // A directory that claims more entries than there are bytes for:
        // what is there is read, and the rest is not missed.
        let mut cut = photo(true, Some(6), None, None);
        cut[8] = 200;
        assert_eq!(parse(&cut).orientation, Some(6));
        cut.truncate(12);
        assert_eq!(parse(&cut), nothing);
    }

    #[test]
    fn every_truncation_of_a_block_is_read_without_trouble() {
        let whole = photo(false, Some(8), Some(0xFFFF), Some(b"R03\0"));
        assert_eq!(
            parse(&whole),
            Exif {
                orientation: Some(8),
                color: Some(ExifColor::AdobeRgb)
            }
        );
        for length in 0..whole.len() {
            // Whatever is found in a cut-off block, finding it must not
            // panic, and must not invent an orientation.
            let found = parse(&whole[..length]);
            assert!(
                matches!(found.orientation, None | Some(8)),
                "{length} bytes"
            );
        }
    }

    #[test]
    fn a_directory_that_points_at_itself_is_read_once() {
        // The Exif directory pointer of the first directory points back at
        // the first directory.
        let bytes = block(
            true,
            &[vec![
                (0x0112, 3, 1, short(3, true)),
                (0x8769, 4, 1, long(8, true)),
            ]],
        );
        let found = parse(&bytes);
        assert_eq!(found.orientation, Some(3));
        assert_eq!(found.color, None);
    }
}
