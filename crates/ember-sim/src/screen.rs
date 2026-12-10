//! The ordered screen that fills the patches of the calibration cards.
//!
//! A calibration patch has to hold a known share of dots, spread evenly, so
//! that what is measured off it can be put against what was asked. An
//! ordered screen does that exactly: each of the 256 places of a 16 by 16
//! tile has a rank, and a patch asked for `n` dots in 256 has on the places
//! whose rank is below `n`. The ranks are Bayer's (B. E. Bayer, "An optimum
//! method for two-level rendition of continuous-tone pictures", 1973): at
//! every share the dots that are on lie as far from each other as they can.
//!
//! This is the cards' own screen and nothing else's. The dithers a job is
//! made with are `ember-photo`'s; the dither-comparison card takes rasters
//! that crate made.

/// The side of the screen's tile, in pixels.
pub const TILE: u32 = 16;

/// The number of places in a tile, and so the number of shares the screen
/// tells apart.
pub const PLACES: u32 = TILE * TILE;

/// The rank of the place at `(x, y)`, from 0 to 255: the order in which
/// places come on as the share rises. The screen repeats every [`TILE`]
/// pixels each way.
pub fn rank(x: u32, y: u32) -> u32 {
    // Each bit of the position chooses one of four quarters, and the
    // quarters are taken in the order of the 2 by 2 screen: top left,
    // bottom right, top right, bottom left. The lowest bit matters most, so
    // that neighbours are as far apart in rank as can be.
    const BITS: u32 = TILE.trailing_zeros();
    let mut rank = 0;
    for bit in 0..BITS {
        let quarter = match ((x >> bit) & 1, (y >> bit) & 1) {
            (0, 0) => 0,
            (1, 1) => 1,
            (1, 0) => 2,
            _ => 3,
        };
        rank |= quarter << (2 * (BITS - 1 - bit));
    }
    rank
}

/// How many of a tile's 256 places are on for a share of `share`, from 0 to
/// 1: the nearest whole number.
pub fn dots_for(share: f64) -> u32 {
    if share.is_nan() {
        return 0;
    }
    // A whole number from 0 to 256 after the clamp.
    (share.clamp(0.0, 1.0) * f64::from(PLACES)).round() as u32
}

/// Whether the pixel at `(x, y)` is on when `dots` of every 256 places are.
pub fn is_on(x: u32, y: u32, dots: u32) -> bool {
    rank(x, y) < dots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_of_the_tile_has_a_rank_of_its_own() {
        let mut seen = [false; PLACES as usize];
        for y in 0..TILE {
            for x in 0..TILE {
                let rank = rank(x, y) as usize;
                assert!(!seen[rank], "rank {rank} twice");
                seen[rank] = true;
            }
        }
        assert!(seen.iter().all(|&seen| seen));
        // And the screen repeats.
        assert_eq!(rank(3, 5), rank(3 + TILE, 5 + 3 * TILE));
    }

    #[test]
    fn the_smallest_screen_within_it_is_bayers_two_by_two() {
        // The top two bits of the rank are the 2 by 2 screen: 0 2 over 3 1.
        let quarter = |x, y| rank(x, y) >> 6;
        assert_eq!(
            [quarter(0, 0), quarter(1, 0), quarter(0, 1), quarter(1, 1)],
            [0, 2, 3, 1]
        );
    }

    #[test]
    fn a_share_puts_on_exactly_that_many_places() {
        for dots in 0..=PLACES {
            let on = (0..PLACES)
                .filter(|place| is_on(place % TILE, place / TILE, dots))
                .count();
            assert_eq!(on as u32, dots);
        }
        assert_eq!(dots_for(0.0), 0);
        assert_eq!(dots_for(1.0), 256);
        assert_eq!(dots_for(0.5), 128);
        assert_eq!(dots_for(0.05), 13);
        assert_eq!(dots_for(-1.0), 0);
        assert_eq!(dots_for(9.0), 256);
        assert_eq!(dots_for(f64::NAN), 0);
    }

    #[test]
    fn dots_that_are_on_stay_on_and_lie_apart() {
        // Raising the share only ever adds dots.
        for dots in 0..PLACES {
            for place in 0..PLACES {
                let (x, y) = (place % TILE, place / TILE);
                assert!(!is_on(x, y, dots) || is_on(x, y, dots + 1));
            }
        }
        // Half is a chequer.
        for place in 0..PLACES {
            let (x, y) = (place % TILE, place / TILE);
            assert_eq!(is_on(x, y, 128), (x + y) % 2 == 0);
        }
        // A quarter is every other pixel of every other row; a sixteenth,
        // every fourth of every fourth.
        for place in 0..PLACES {
            let (x, y) = (place % TILE, place / TILE);
            assert_eq!(is_on(x, y, 64), x % 2 == 0 && y % 2 == 0);
            assert_eq!(is_on(x, y, 16), x % 4 == 0 && y % 4 == 0);
        }
    }
}
