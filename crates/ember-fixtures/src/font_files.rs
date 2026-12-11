//! Font files put together for tests: a collection made of single fonts.
//!
//! The repository holds no font but the bundled ones (brief section 7), and
//! none of those is a collection. A collection (`.ttc`, `.otc`) is several
//! fonts in one file, sharing a header that lists where each begins; that
//! is all [`collection`] adds. Its layout is the OpenType specification's
//! "Font Collections" (TTC header version 1.0).

use ember_core::error::{Error, Result};

/// Reads a big-endian `u16` at `at`.
fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// Reads a big-endian `u32` at `at`.
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn not_a_font(index: usize) -> Error {
    Error::format(
        "font file",
        format!("font {index} is not a single TrueType or OpenType font"),
    )
}

/// One file holding every font of `fonts`, in order, as a collection.
///
/// Each font is copied whole after the collection's header, and the
/// offsets of its tables, which count from the start of the file, are
/// moved on by where it now begins. Tables are not shared between fonts.
pub fn collection(fonts: &[&[u8]]) -> Result<Vec<u8>> {
    let count = u32::try_from(fonts.len()).map_err(|_| not_a_font(0))?;
    let header = 12 + 4 * fonts.len();
    let mut starts = Vec::with_capacity(fonts.len());
    let mut at = header;
    for font in fonts {
        starts.push(at);
        at = (at + font.len()).next_multiple_of(4);
    }
    let mut file = Vec::with_capacity(at);
    file.extend_from_slice(b"ttcf");
    file.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    file.extend_from_slice(&count.to_be_bytes());
    for start in &starts {
        let start = u32::try_from(*start).map_err(|_| not_a_font(0))?;
        file.extend_from_slice(&start.to_be_bytes());
    }
    for (index, (font, start)) in fonts.iter().zip(&starts).enumerate() {
        let version = u32_at(font, 0).ok_or_else(|| not_a_font(index))?;
        if version != 0x0001_0000 && version != u32::from_be_bytes(*b"OTTO") {
            return Err(not_a_font(index));
        }
        let tables = usize::from(u16_at(font, 4).ok_or_else(|| not_a_font(index))?);
        let mut copy = font.to_vec();
        for table in 0..tables {
            // A table record: tag, checksum, offset, length.
            let record = 12 + 16 * table + 8;
            let offset = u32_at(font, record).ok_or_else(|| not_a_font(index))?;
            let moved = u32::try_from(*start)
                .ok()
                .and_then(|start| offset.checked_add(start))
                .ok_or_else(|| not_a_font(index))?;
            copy[record..record + 4].copy_from_slice(&moved.to_be_bytes());
        }
        file.resize(*start, 0);
        file.extend_from_slice(&copy);
    }
    file.resize(at, 0);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font with no glyphs, only a table directory and two small tables.
    fn tiny(tag: u8) -> Vec<u8> {
        let mut font = Vec::new();
        font.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        font.extend_from_slice(&2u16.to_be_bytes());
        font.extend_from_slice(&[0; 6]);
        for (index, name) in [b"aaaa", b"bbbb"].iter().enumerate() {
            font.extend_from_slice(*name);
            font.extend_from_slice(&0u32.to_be_bytes());
            font.extend_from_slice(&(44 + 4 * index as u32).to_be_bytes());
            font.extend_from_slice(&4u32.to_be_bytes());
        }
        font.extend_from_slice(&[tag; 4]);
        font.extend_from_slice(&[tag + 1; 4]);
        font
    }

    #[test]
    fn each_font_is_listed_and_its_tables_are_found_where_they_now_are() {
        let (first, second) = (tiny(1), tiny(7));
        let file = collection(&[&first, &second]).unwrap();
        assert_eq!(&file[..4], b"ttcf");
        assert_eq!(u32_at(&file, 8), Some(2));
        for (index, tag) in [1u8, 7].into_iter().enumerate() {
            let start = u32_at(&file, 12 + 4 * index).unwrap() as usize;
            assert_eq!(start % 4, 0);
            // The second table of each font is where its record says.
            let offset = u32_at(&file, start + 12 + 16 + 8).unwrap() as usize;
            assert_eq!(&file[offset..offset + 4], &[tag + 1; 4]);
        }
    }

    #[test]
    fn what_is_not_a_single_font_is_refused() {
        assert!(collection(&[b"ttcf\0\0\0\0"]).is_err());
        assert!(collection(&[&[0, 1, 0, 0]]).is_err());
    }
}
