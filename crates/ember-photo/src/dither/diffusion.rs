//! Error diffusion: each pixel is decided against one half, and what it was
//! thereby given too much or too little of is passed on to neighbours that
//! have not been decided yet, in fixed shares. Five sets of shares are here,
//! each from its published table.
//!
//! # How the rows are walked
//!
//! Back and forth: one row left to right, the next right to left, with the
//! shares mirrored. Walking every row the same way lets the error drift to
//! one side and draws the dots out into slanting chains; turning at each row
//! end stops that (Ulichney, "Digital Halftoning", 1987, calls it a
//! serpentine raster). What is owed past either end of a row is not lost: it
//! is given to the pixel at that end, in the same row or the next.
//!
//! # A run-in above every top edge
//!
//! Error diffusion takes a while to get going. Starting from nothing, a
//! light tone has to be added up over several rows before the first dot
//! falls, which would leave a bare strip along the top of the picture, and
//! along the top of anything that follows a blank part: a cut-out, or a
//! picture that does not fill its page.
//!
//! So the diffusion is started early. For [`RUN_IN`] rows above the first
//! pixel of every column that asks for burn, whether above the picture or
//! in a blank part of it, the diffusion runs as if that pixel's tone went
//! on upwards. Nothing is burned there; only the error is carried. By the
//! time the real pixel is reached the error is what it would be in the
//! middle of a picture, and the dots fall at their proper density from the
//! first row. The first row of each run-in is given a random start, fixed
//! by the pixel's place and the seed, so that the columns do not all fire
//! together; a different seed gives a different, equally good, arrangement
//! of dots.
//!
//! A pixel that asks for no burn is never burned. It passes on what
//! reaches it untouched, so no tone is lost in a part that is nearly, but
//! not everywhere, white.

use ember_core::raster::LinearImage;

use super::{Method, decide};

/// One share of the error: how many pixels ahead in the direction the row
/// is walked (negative for behind), how many rows down, and its weight.
type Share = (isize, usize, f32);

/// A set of shares, with the number their weights are parts of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kernel {
    shares: &'static [Share],
    parts: f32,
}

/// Floyd and Steinberg, "An adaptive algorithm for spatial grey scale"
/// (1976). Parts of 16.
const FLOYD_STEINBERG: &[Share] = &[(1, 0, 7.0), (-1, 1, 3.0), (0, 1, 5.0), (1, 1, 1.0)];

/// Jarvis, Judice and Ninke, "A survey of techniques for the display of
/// continuous tone pictures on bilevel displays" (1976). Parts of 48.
const JARVIS_JUDICE_NINKE: &[Share] = &[
    (1, 0, 7.0),
    (2, 0, 5.0),
    (-2, 1, 3.0),
    (-1, 1, 5.0),
    (0, 1, 7.0),
    (1, 1, 5.0),
    (2, 1, 3.0),
    (-2, 2, 1.0),
    (-1, 2, 3.0),
    (0, 2, 5.0),
    (1, 2, 3.0),
    (2, 2, 1.0),
];

/// Stucki, "MECCA: a multiple-error correcting computation algorithm for
/// bilevel image hardcopy reproduction" (1981). Parts of 42.
const STUCKI: &[Share] = &[
    (1, 0, 8.0),
    (2, 0, 4.0),
    (-2, 1, 2.0),
    (-1, 1, 4.0),
    (0, 1, 8.0),
    (1, 1, 4.0),
    (2, 1, 2.0),
    (-2, 2, 1.0),
    (-1, 2, 2.0),
    (0, 2, 4.0),
    (1, 2, 2.0),
    (2, 2, 1.0),
];

/// Atkinson's kernel, from the first Macintosh: six shares of an eighth
/// each, so a quarter of the error is not passed on at all.
const ATKINSON: &[Share] = &[
    (1, 0, 1.0),
    (2, 0, 1.0),
    (-1, 1, 1.0),
    (0, 1, 1.0),
    (1, 1, 1.0),
    (0, 2, 1.0),
];

/// Sierra's three-row kernel (1989). Parts of 32.
const SIERRA: &[Share] = &[
    (1, 0, 5.0),
    (2, 0, 3.0),
    (-2, 1, 2.0),
    (-1, 1, 4.0),
    (0, 1, 5.0),
    (1, 1, 4.0),
    (2, 1, 2.0),
    (-1, 2, 2.0),
    (0, 2, 3.0),
    (1, 2, 2.0),
];

impl Kernel {
    /// The kernel of an error-diffusion method; `None` for any other
    /// method.
    pub fn of(method: Method) -> Option<Self> {
        let (shares, parts) = match method {
            Method::FloydSteinberg => (FLOYD_STEINBERG, 16.0),
            Method::JarvisJudiceNinke => (JARVIS_JUDICE_NINKE, 48.0),
            Method::Stucki => (STUCKI, 42.0),
            Method::Atkinson => (ATKINSON, 8.0),
            Method::Sierra => (SIERRA, 32.0),
            _ => return None,
        };
        Some(Self { shares, parts })
    }

    /// How much of the error is passed on: 1 for every kernel but
    /// Atkinson's, which passes on three quarters.
    pub fn passed_on(&self) -> f32 {
        self.shares.iter().map(|share| share.2).sum::<f32>() / self.parts
    }
}

/// How far a share reaches sideways, and so how many spare columns each row
/// of carried error has at either end.
const REACH: usize = 2;

/// How many rows above a top edge the diffusion is started.
pub const RUN_IN: usize = 32;

/// A repeatable number from -0.5 up to 0.5 for the pixel at `(x, y)`, where
/// `y` may be a row above the picture.
fn random_start(x: usize, y: isize, seed: u64) -> f32 {
    // The position and the seed mixed by the finishing steps of SplitMix64
    // (Steele, Lea and Flood, 2014).
    let mut z = seed
        .wrapping_add((x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // The top 24 bits fill a single-precision number exactly.
    (z >> 40) as f32 / (1u32 << 24) as f32 - 0.5
}

/// The burn a pixel asks for, kept to 0..=1; anything that is not a number
/// asks for none.
fn asked(value: f32) -> f32 {
    if value > 0.0 { value.min(1.0) } else { 0.0 }
}

/// Dithers `burn` by error diffusion with `kernel`: `true` where the laser
/// fires, row by row.
pub fn diffuse(burn: &LinearImage, kernel: Kernel, seed: u64) -> Vec<bool> {
    let (width, height) = (burn.width() as usize, burn.height() as usize);
    let values = burn.as_slice();
    let stride = width + 2 * REACH;
    let mut fired = vec![false; width * height];

    // The error carried into this row, the next and the one after, each
    // with spare columns at either end; `order` says which is which.
    let mut carried = vec![0.0f32; 3 * stride];
    let mut order = [0, stride, 2 * stride];
    // For each column, how far down it has been searched for a pixel that
    // asks for burn: every row from the current one up to this one asks for
    // none.
    let mut searched = vec![0usize; width];

    for y in -(RUN_IN as isize)..height as isize {
        let forward = y.rem_euclid(2) == 0;
        // The first row of the picture at or below this one, and the last
        // row a run-in starting here could be for.
        let top = y.max(0) as usize;
        let within = ((y + RUN_IN as isize) as usize).min(height - 1);

        // What earlier rows owed past either end of this one goes to the
        // pixel at that end.
        let here = order[0];
        let (left, right) = (here + REACH, here + REACH + width - 1);
        for spare in 0..REACH {
            carried[left] += std::mem::take(&mut carried[here + spare]);
            carried[right] += std::mem::take(&mut carried[right + 1 + spare]);
        }

        for step in 0..width {
            let x = if forward { step } else { width - 1 - step };
            // The nearest pixel of this column, at or below this row, that
            // asks for burn, if it is within the run-in.
            let mut row = searched[x].max(top);
            while row <= within && asked(values[row * width + x]) == 0.0 {
                row += 1;
            }
            searched[x] = row;
            let incoming = carried[here + REACH + x];
            let (on, error) = if row > within {
                // Nothing to burn here or soon below: what reaches this
                // pixel passes on untouched.
                (false, incoming)
            } else {
                let wanted = asked(values[row * width + x]);
                let mut value = wanted + incoming;
                let ahead = row as isize - y;
                if ahead == RUN_IN as isize {
                    value += random_start(x, y, seed);
                }
                let on = decide(wanted, value >= 0.5);
                // In a run-in the dot is not burned, only reckoned with.
                (on && ahead == 0, value - f32::from(u8::from(on)))
            };
            if on {
                fired[top * width + x] = true;
            }
            let part = error / kernel.parts;
            for &(ahead, down, weight) in kernel.shares {
                let column = (REACH + x).wrapping_add_signed(if forward { ahead } else { -ahead });
                carried[order[down] + column] += part * weight;
            }
        }

        // What this row owed past its own ends goes to the pixel at that
        // end of the next row, which is where the next row begins or ends.
        let next = order[1];
        for spare in 0..REACH {
            carried[next + REACH] += std::mem::take(&mut carried[here + spare]);
            carried[next + REACH + width - 1] += std::mem::take(&mut carried[right + 1 + spare]);
        }
        // This row's carried error is spent; its space serves the row two
        // below the next.
        carried[here..here + stride].fill(0.0);
        order.rotate_left(1);
    }
    fired
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::Raster;

    fn flat(width: u32, height: u32, tone: f32) -> LinearImage {
        Raster::new(width, height, tone).unwrap()
    }

    fn share_burned(fired: &[bool]) -> f64 {
        fired.iter().filter(|&&on| on).count() as f64 / fired.len() as f64
    }

    const METHODS: [Method; 5] = [
        Method::FloydSteinberg,
        Method::JarvisJudiceNinke,
        Method::Stucki,
        Method::Atkinson,
        Method::Sierra,
    ];

    #[test]
    fn each_kernel_is_its_published_table() {
        let parts = |method| {
            let kernel = Kernel::of(method).unwrap();
            let total: f32 = kernel.shares.iter().map(|share| share.2).sum();
            (kernel.shares.len(), total, kernel.parts)
        };
        assert_eq!(parts(Method::FloydSteinberg), (4, 16.0, 16.0));
        assert_eq!(parts(Method::JarvisJudiceNinke), (12, 48.0, 48.0));
        assert_eq!(parts(Method::Stucki), (12, 42.0, 42.0));
        // Atkinson passes on six eighths.
        assert_eq!(parts(Method::Atkinson), (6, 6.0, 8.0));
        assert_eq!(parts(Method::Sierra), (10, 32.0, 32.0));
        assert_eq!(Kernel::of(Method::Atkinson).unwrap().passed_on(), 0.75);
        assert_eq!(Kernel::of(Method::Stucki).unwrap().passed_on(), 1.0);
        // No share reaches a pixel already decided, or beyond the spare
        // columns.
        for method in METHODS {
            for &(ahead, down, weight) in Kernel::of(method).unwrap().shares {
                assert!(down <= 2 && ahead.unsigned_abs() <= REACH);
                assert!(down > 0 || ahead > 0, "{method}: a share goes backwards");
                assert!(weight > 0.0);
            }
        }
        for method in [Method::Bayer, Method::BlueNoise, Method::Threshold] {
            assert!(Kernel::of(method).is_none());
        }
    }

    #[test]
    fn no_burn_gives_no_dots_and_full_burn_gives_all() {
        for method in METHODS {
            let kernel = Kernel::of(method).unwrap();
            assert!(diffuse(&flat(64, 48, 0.0), kernel, 3).iter().all(|&on| !on));
            assert!(diffuse(&flat(64, 48, 1.0), kernel, 3).iter().all(|&on| on));
        }
    }

    #[test]
    fn a_flat_tone_is_burned_in_that_share_of_pixels() {
        for method in METHODS {
            let kernel = Kernel::of(method).unwrap();
            // Atkinson drops a quarter of the error, and so is only held
            // to the middle of the scale here.
            let tones: &[f32] = if method == Method::Atkinson {
                &[0.5]
            } else {
                &[0.02, 0.1, 0.25, 0.5, 0.75, 0.9, 0.98]
            };
            for &tone in tones {
                let fired = diffuse(&flat(240, 200, tone), kernel, 1);
                let share = share_burned(&fired);
                assert!(
                    (share - f64::from(tone)).abs() < 0.003,
                    "{method} at {tone}: {share}"
                );
            }
        }
    }

    #[test]
    fn the_dots_begin_at_the_first_row() {
        // A light tone: without a start, the first dot would fall many
        // rows down.
        for method in METHODS {
            let kernel = Kernel::of(method).unwrap();
            let tone = if method == Method::Atkinson {
                0.3
            } else {
                0.05
            };
            let (width, rows) = (2000usize, 6usize);
            let fired = diffuse(&flat(width as u32, 60, tone), kernel, 7);
            let top = share_burned(&fired[..width * rows]);
            let rest = share_burned(&fired[width * rows..]);
            assert!(
                top > 0.6 * rest && top < 1.4 * rest,
                "{method}: {top} in the first rows, {rest} below"
            );
        }
    }

    #[test]
    fn the_dots_begin_at_once_below_a_blank_part() {
        // A blank band above a light tone, as above a cut-out.
        let kernel = Kernel::of(Method::FloydSteinberg).unwrap();
        let (width, height, band) = (2000usize, 80usize, 30usize);
        let burn = Raster::from_fn(width as u32, height as u32, |_, y| {
            if (y as usize) < band { 0.0 } else { 0.05 }
        })
        .unwrap();
        let fired = diffuse(&burn, kernel, 5);
        // Nothing is ever burned in the blank band.
        assert!(fired[..width * band].iter().all(|&on| !on));
        let top = share_burned(&fired[width * band..width * (band + 6)]);
        let rest = share_burned(&fired[width * (band + 6)..]);
        assert!(top > 0.6 * rest && top < 1.4 * rest, "{top} against {rest}");
    }

    #[test]
    fn nothing_is_burned_where_no_burn_is_asked_however_near_the_picture() {
        // A dark block in a blank field: no dot may stray out of it.
        let burn = Raster::from_fn(120, 90, |x, y| {
            if (40..80).contains(&x) && (30..60).contains(&y) {
                0.7
            } else {
                0.0
            }
        })
        .unwrap();
        for method in METHODS {
            let fired = diffuse(&burn, Kernel::of(method).unwrap(), 9);
            for y in 0..90usize {
                for x in 0..120usize {
                    let inside = (40..80).contains(&x) && (30..60).contains(&y);
                    assert!(
                        inside || !fired[y * 120 + x],
                        "{method}: a dot at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_part_that_is_nearly_white_keeps_its_tone() {
        // Every other pixel asks for nothing, the rest for a little: the
        // pixels that ask for nothing must pass the error on, not drop it.
        let burn =
            Raster::from_fn(400, 300, |x, y| if (x + y) % 2 == 0 { 0.0 } else { 0.08 }).unwrap();
        for method in [
            Method::FloydSteinberg,
            Method::JarvisJudiceNinke,
            Method::Sierra,
        ] {
            let fired = diffuse(&burn, Kernel::of(method).unwrap(), 2);
            let share = share_burned(&fired);
            assert!((share - 0.04).abs() < 0.003, "{method}: {share}");
            // And no pixel that asked for nothing was burned.
            for y in 0..300usize {
                for x in 0..400usize {
                    assert!((x + y) % 2 == 1 || !fired[y * 400 + x]);
                }
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_dots_and_another_seed_others() {
        let burn = Raster::from_fn(200, 150, |x, y| ((x + 2 * y) % 150) as f32 / 150.0).unwrap();
        for method in METHODS {
            let kernel = Kernel::of(method).unwrap();
            let first = diffuse(&burn, kernel, 42);
            assert_eq!(first, diffuse(&burn, kernel, 42), "{method}");
            assert_ne!(first, diffuse(&burn, kernel, 43), "{method}");
        }
    }

    #[test]
    fn values_that_are_not_tones_do_no_harm() {
        let burn = Raster::from_vec(
            4,
            2,
            vec![
                f32::NAN,
                -3.0,
                7.0,
                f32::INFINITY,
                0.5,
                0.5,
                f32::NEG_INFINITY,
                0.5,
            ],
        )
        .unwrap();
        let fired = diffuse(&burn, Kernel::of(Method::Stucki).unwrap(), 0);
        // Not a number and below nothing: no burn. Above full: burned.
        assert_eq!(&fired[..4], &[false, false, true, true]);
        assert!(!fired[6]);
    }

    #[test]
    fn a_picture_one_pixel_wide_or_high_is_dithered_too() {
        for method in METHODS {
            let kernel = Kernel::of(method).unwrap();
            let tall = diffuse(&flat(1, 400, 0.5), kernel, 1);
            let wide = diffuse(&flat(400, 1, 0.5), kernel, 1);
            // Atkinson drops a quarter of what it owes; in one column or
            // one row it has few places to send the rest.
            let slack = if method == Method::Atkinson {
                0.2
            } else {
                0.05
            };
            assert!(
                (share_burned(&tall) - 0.5).abs() < slack,
                "{method}: {}",
                share_burned(&tall)
            );
            assert!(
                (share_burned(&wide) - 0.5).abs() < slack,
                "{method}: {}",
                share_burned(&wide)
            );
        }
        let kernel = Kernel::of(Method::FloydSteinberg).unwrap();
        assert_eq!(diffuse(&flat(1, 1, 1.0), kernel, 0), [true]);
        assert_eq!(diffuse(&flat(1, 1, 0.0), kernel, 0), [false]);
    }

    #[test]
    fn the_random_start_is_evenly_spread_about_nothing() {
        let (mut sum, mut low, mut high) = (0.0f64, 0.0f32, 0.0f32);
        let count = 200_000;
        for index in 0..count {
            let value = random_start(index % 500, (index / 500) as isize - 2, 11);
            sum += f64::from(value);
            low = low.min(value);
            high = high.max(value);
        }
        assert!((sum / count as f64).abs() < 0.002);
        assert!(
            (-0.5..-0.49).contains(&low) && (0.49..0.5).contains(&high),
            "{low} to {high}"
        );
        assert_eq!(random_start(3, 9, 77), random_start(3, 9, 77));
        assert_ne!(random_start(3, 9, 77), random_start(9, 3, 77));
        assert_ne!(random_start(3, 9, 77), random_start(3, 9, 78));
    }
}
