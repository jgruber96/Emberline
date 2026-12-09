//! Which way up a stored picture is, and turning it the right way.
//!
//! A camera or a phone held sideways stores the picture as its sensor saw it
//! and adds a tag that says how to turn it for viewing. Software that ignores
//! the tag shows the picture lying on its side. Emberline applies it once,
//! here, so that nothing downstream ever sees a picture that is not upright.

use serde::Serialize;

use ember_core::error::{Error, Result};
use ember_core::raster::Raster;

/// What has to be done to a stored picture to stand it the right way up: the
/// eight values of the Exif orientation tag (Exif 2.3, tag 274).
///
/// A turn is clockwise, as the picture is seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    /// Stored upright; nothing to do. Tag value 1, and what a file with no
    /// tag, or with a tag that means nothing, is taken to be.
    #[default]
    Upright,
    /// Mirrored left to right. Tag value 2.
    Mirrored,
    /// Upside down: a half turn. Tag value 3.
    HalfTurn,
    /// Mirrored top to bottom. Tag value 4.
    MirroredHalfTurn,
    /// Mirrored, then a quarter turn anticlockwise: flipped about the
    /// diagonal from top left to bottom right. Tag value 5.
    MirroredQuarterTurnLeft,
    /// A quarter turn clockwise stands it upright: what a phone held upright
    /// usually writes. Tag value 6.
    QuarterTurnRight,
    /// Mirrored, then a quarter turn clockwise: flipped about the other
    /// diagonal. Tag value 7.
    MirroredQuarterTurnRight,
    /// A quarter turn anticlockwise stands it upright. Tag value 8.
    QuarterTurnLeft,
}

impl Orientation {
    /// Every orientation, in the order of the tag's values 1 to 8.
    pub const ALL: [Orientation; 8] = [
        Orientation::Upright,
        Orientation::Mirrored,
        Orientation::HalfTurn,
        Orientation::MirroredHalfTurn,
        Orientation::MirroredQuarterTurnLeft,
        Orientation::QuarterTurnRight,
        Orientation::MirroredQuarterTurnRight,
        Orientation::QuarterTurnLeft,
    ];

    /// The orientation a tag value stands for, or `None` for a value that is
    /// not one of the eight.
    pub fn from_tag(value: u16) -> Option<Self> {
        let index = usize::from(value).checked_sub(1)?;
        Self::ALL.get(index).copied()
    }

    /// The tag value, 1 to 8.
    pub fn tag(self) -> u16 {
        // The position in `ALL` is the tag value less one.
        Self::ALL
            .iter()
            .position(|&orientation| orientation == self)
            .map_or(1, |index| index as u16 + 1)
    }

    /// Whether standing the picture upright exchanges its width and height.
    pub const fn swaps_sides(self) -> bool {
        matches!(
            self,
            Orientation::MirroredQuarterTurnLeft
                | Orientation::QuarterTurnRight
                | Orientation::MirroredQuarterTurnRight
                | Orientation::QuarterTurnLeft
        )
    }

    /// What was done to the stored picture, in words for a person; empty for
    /// [`Orientation::Upright`].
    pub const fn label(self) -> &'static str {
        match self {
            Orientation::Upright => "",
            Orientation::Mirrored => "mirrored left to right",
            Orientation::HalfTurn => "turned upside down",
            Orientation::MirroredHalfTurn => "mirrored top to bottom",
            Orientation::MirroredQuarterTurnLeft => {
                "mirrored and turned a quarter turn anticlockwise"
            }
            Orientation::QuarterTurnRight => "turned a quarter turn clockwise",
            Orientation::MirroredQuarterTurnRight => "mirrored and turned a quarter turn clockwise",
            Orientation::QuarterTurnLeft => "turned a quarter turn anticlockwise",
        }
    }

    /// Where the stored pixel `(x, y)` of a `width` by `height` picture goes
    /// in the upright one.
    fn place(self, x: u32, y: u32, width: u32, height: u32) -> (u32, u32) {
        // The tag says where the stored picture's first row and first column
        // lie in the upright picture; each line below is that statement
        // turned into coordinates.
        match self {
            Orientation::Upright => (x, y),
            Orientation::Mirrored => (width - 1 - x, y),
            Orientation::HalfTurn => (width - 1 - x, height - 1 - y),
            Orientation::MirroredHalfTurn => (x, height - 1 - y),
            Orientation::MirroredQuarterTurnLeft => (y, x),
            Orientation::QuarterTurnRight => (height - 1 - y, x),
            Orientation::MirroredQuarterTurnRight => (height - 1 - y, width - 1 - x),
            Orientation::QuarterTurnLeft => (y, width - 1 - x),
        }
    }
}

/// How many pixels a side the picture is worked through at a time when it is
/// turned. A turn reads the stored picture along its rows and writes the
/// upright one along its columns; in squares this small both stay in the
/// processor's cache, which makes turning a 45-megapixel photo several times
/// quicker than going straight through it.
const TILE: u32 = 64;

/// Builds the upright picture from a decoder's output: `bytes` holds `width`
/// by `height` stored pixels of `N` bytes each, row by row; `pixel` turns one
/// pixel's bytes into the pixel type; and each pixel is put where
/// `orientation` says it belongs.
///
/// This is the one copy the reader makes of a decoded picture: the bytes
/// become pixels and the picture is stood upright in the same pass.
pub(crate) fn upright<P: Copy, const N: usize>(
    bytes: &[u8],
    width: u32,
    height: u32,
    orientation: Orientation,
    pixel: impl Fn(&[u8; N]) -> P,
) -> Result<Raster<P>> {
    let (stored, rest) = bytes.as_chunks::<N>();
    let count = u64::from(width) * u64::from(height);
    if !rest.is_empty() || stored.len() as u64 != count || count == 0 {
        return Err(Error::other(
            "reading an image",
            format!(
                "the decoder gave {} bytes for {width} x {height} pixels of {N} bytes",
                bytes.len()
            ),
        ));
    }
    let (new_width, new_height) = if orientation.swaps_sides() {
        (height, width)
    } else {
        (width, height)
    };

    let mut pixels: Vec<P> = Vec::new();
    pixels.try_reserve_exact(stored.len()).map_err(|_| {
        Error::format(
            "image",
            format!("there is not enough memory for its {width} x {height} pixels"),
        )
    })?;

    if orientation == Orientation::Upright {
        pixels.extend(stored.iter().map(pixel));
        return Raster::from_vec(new_width, new_height, pixels);
    }

    // Every place is written exactly once below, so what the picture is
    // filled with first never shows.
    pixels.resize(stored.len(), pixel(&stored[0]));
    let (row_length, new_row_length) = (width as usize, new_width as usize);
    for tile_y in (0..height).step_by(TILE as usize) {
        for tile_x in (0..width).step_by(TILE as usize) {
            for y in tile_y..(tile_y + TILE).min(height) {
                let row = &stored[y as usize * row_length..][..row_length];
                for x in tile_x..(tile_x + TILE).min(width) {
                    let (new_x, new_y) = orientation.place(x, y, width, height);
                    pixels[new_y as usize * new_row_length + new_x as usize] =
                        pixel(&row[x as usize]);
                }
            }
        }
    }
    Raster::from_vec(new_width, new_height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::geometry::PixelSize;

    /// A 3 x 2 picture whose pixels are numbered row by row:
    ///
    /// ```text
    /// 1 2 3
    /// 4 5 6
    /// ```
    const STORED: [u8; 6] = [1, 2, 3, 4, 5, 6];

    fn turned(orientation: Orientation) -> Raster<u8> {
        upright(&STORED, 3, 2, orientation, |&[value]| value).unwrap()
    }

    #[test]
    fn tag_values_are_one_to_eight() {
        for (index, orientation) in Orientation::ALL.into_iter().enumerate() {
            let tag = index as u16 + 1;
            assert_eq!(Orientation::from_tag(tag), Some(orientation));
            assert_eq!(orientation.tag(), tag);
        }
        for meaningless in [0, 9, 10, 255, 0xFFFF] {
            assert_eq!(Orientation::from_tag(meaningless), None);
        }
        assert_eq!(Orientation::default(), Orientation::Upright);
    }

    /// Each orientation by what the standard says of it: where the stored
    /// picture's first row and first column are in the upright picture.
    #[test]
    fn each_orientation_puts_the_first_row_and_column_where_the_standard_says() {
        // Tag 1: row 0 at the top, column 0 at the left.
        assert_eq!(turned(Orientation::Upright).as_slice(), &[1, 2, 3, 4, 5, 6]);
        // Tag 2: row 0 at the top, column 0 at the right.
        assert_eq!(
            turned(Orientation::Mirrored).as_slice(),
            &[3, 2, 1, 6, 5, 4]
        );
        // Tag 3: row 0 at the bottom, column 0 at the right.
        assert_eq!(
            turned(Orientation::HalfTurn).as_slice(),
            &[6, 5, 4, 3, 2, 1]
        );
        // Tag 4: row 0 at the bottom, column 0 at the left.
        assert_eq!(
            turned(Orientation::MirroredHalfTurn).as_slice(),
            &[4, 5, 6, 1, 2, 3]
        );
        // The other four exchange the sides: the result is 2 wide, 3 high.
        // Tag 5: row 0 at the left, column 0 at the top.
        assert_eq!(
            turned(Orientation::MirroredQuarterTurnLeft).as_slice(),
            &[1, 4, 2, 5, 3, 6]
        );
        // Tag 6: row 0 at the right, column 0 at the top.
        assert_eq!(
            turned(Orientation::QuarterTurnRight).as_slice(),
            &[4, 1, 5, 2, 6, 3]
        );
        // Tag 7: row 0 at the right, column 0 at the bottom.
        assert_eq!(
            turned(Orientation::MirroredQuarterTurnRight).as_slice(),
            &[6, 3, 5, 2, 4, 1]
        );
        // Tag 8: row 0 at the left, column 0 at the bottom.
        assert_eq!(
            turned(Orientation::QuarterTurnLeft).as_slice(),
            &[3, 6, 2, 5, 1, 4]
        );
    }

    #[test]
    fn a_quarter_turn_exchanges_the_sides() {
        for orientation in Orientation::ALL {
            let size = turned(orientation).size();
            let expected = if orientation.swaps_sides() {
                PixelSize::new(2, 3)
            } else {
                PixelSize::new(3, 2)
            };
            assert_eq!(size, expected, "{orientation:?}");
        }
        let swapping: Vec<u16> = Orientation::ALL
            .into_iter()
            .filter(|orientation| orientation.swaps_sides())
            .map(Orientation::tag)
            .collect();
        assert_eq!(swapping, [5, 6, 7, 8]);
    }

    /// The eight orientations are the symmetries of a rectangle, so they
    /// combine as those do. Checking the combinations checks each against
    /// the others, on a picture larger than one tile so that the tiled loop
    /// is the one being exercised.
    #[test]
    fn the_orientations_combine_as_turns_and_mirrors_do() {
        let (width, height) = (150u32, 97u32);
        let stored: Vec<u8> = (0..width * height)
            .flat_map(|index| (index as u16).to_be_bytes())
            .collect();
        let read = |&bytes: &[u8; 2]| u16::from_be_bytes(bytes);
        let apply = |orientation: Orientation, image: &Raster<u16>| {
            let bytes: Vec<u8> = image
                .as_slice()
                .iter()
                .flat_map(|value| value.to_be_bytes())
                .collect();
            upright(&bytes, image.width(), image.height(), orientation, read).unwrap()
        };
        let original = upright(&stored, width, height, Orientation::Upright, read).unwrap();

        use Orientation::*;
        // A quarter turn four times, a half turn twice, and each mirror
        // twice, all come back to the start.
        let mut image = original.clone();
        for _ in 0..4 {
            image = apply(QuarterTurnRight, &image);
        }
        assert_eq!(image, original);
        for twice in [
            Mirrored,
            HalfTurn,
            MirroredHalfTurn,
            MirroredQuarterTurnLeft,
            MirroredQuarterTurnRight,
        ] {
            assert_eq!(
                apply(twice, &apply(twice, &original)),
                original,
                "{twice:?}"
            );
        }
        // Left undoes right.
        assert_eq!(
            apply(QuarterTurnLeft, &apply(QuarterTurnRight, &original)),
            original
        );
        // Two quarter turns are a half turn; both mirrors are one too.
        assert_eq!(
            apply(QuarterTurnRight, &apply(QuarterTurnRight, &original)),
            apply(HalfTurn, &original)
        );
        assert_eq!(
            apply(MirroredHalfTurn, &apply(Mirrored, &original)),
            apply(HalfTurn, &original)
        );
        // A mirror and then a quarter turn is the mirrored quarter turn of
        // the same hand.
        assert_eq!(
            apply(QuarterTurnRight, &apply(Mirrored, &original)),
            apply(MirroredQuarterTurnRight, &original)
        );
        assert_eq!(
            apply(QuarterTurnLeft, &apply(Mirrored, &original)),
            apply(MirroredQuarterTurnLeft, &original)
        );
        // Every pixel is still there, once.
        for orientation in Orientation::ALL {
            let mut values = apply(orientation, &original).into_vec();
            values.sort_unstable();
            assert_eq!(values, original.as_slice(), "{orientation:?}");
        }
    }

    #[test]
    fn a_quarter_turn_clockwise_moves_the_top_left_corner_to_the_top_right() {
        // A 4 x 3 picture with one marked pixel at its top-left corner.
        let mut stored = [0u8; 12];
        stored[0] = 9;
        let turned = upright(&stored, 4, 3, Orientation::QuarterTurnRight, |&[v]| v).unwrap();
        assert_eq!(turned.size(), PixelSize::new(3, 4));
        assert_eq!(turned[(2, 0)], 9);
        let turned = upright(&stored, 4, 3, Orientation::QuarterTurnLeft, |&[v]| v).unwrap();
        assert_eq!(turned[(0, 3)], 9);
    }

    #[test]
    fn pixels_of_several_bytes_keep_their_bytes_together() {
        let stored = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let image = upright(&stored, 2, 2, Orientation::HalfTurn, |&rgb: &[u8; 3]| rgb).unwrap();
        assert_eq!(
            image.as_slice(),
            &[[10, 11, 12], [7, 8, 9], [4, 5, 6], [1, 2, 3]]
        );
    }

    #[test]
    fn bytes_that_do_not_make_the_picture_are_refused() {
        for (bytes, width, height) in [(5usize, 3u32, 2u32), (7, 3, 2), (0, 0, 0), (6, 3, 3)] {
            let result = upright(
                &vec![0u8; bytes],
                width,
                height,
                Orientation::Upright,
                |&[v]| v,
            );
            assert!(result.is_err(), "{bytes} bytes for {width} x {height}");
        }
    }

    #[test]
    fn labels_say_what_was_done() {
        assert_eq!(Orientation::Upright.label(), "");
        assert_eq!(
            Orientation::QuarterTurnRight.label(),
            "turned a quarter turn clockwise"
        );
        for orientation in Orientation::ALL.into_iter().skip(1) {
            assert!(!orientation.label().is_empty(), "{orientation:?}");
        }
        assert_eq!(
            serde_json::to_string(&Orientation::QuarterTurnRight).unwrap(),
            "\"quarter_turn_right\""
        );
    }
}
