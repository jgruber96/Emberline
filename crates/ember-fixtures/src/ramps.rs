//! Tone fixtures: ramps, step wedges, patches and a synthetic photograph.
//!
//! These are what the dither property tests run on. Wherever an image has
//! flat regions, the function also returns them as [`Patch`]es with their
//! exact values, so a test can check that the mean tone of each region is
//! kept.

use ember_core::error::Result;
use ember_core::raster::GrayImage;

use crate::rng::Rng;

/// A rectangular region of an image that holds one flat grey level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    /// Left edge, in pixels.
    pub x: u32,
    /// Top edge, in pixels.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The grey level of every pixel in the region, 0 black to 255 white.
    pub value: u8,
}

/// The grey level a fraction `numerator / denominator` of the way from black
/// to white, rounded to the nearest level. Integer arithmetic, so it is exact
/// and the same everywhere.
fn level(numerator: u32, denominator: u32) -> u8 {
    let scaled =
        (u64::from(numerator) * 255 * 2 + u64::from(denominator)) / (u64::from(denominator) * 2);
    scaled.min(255) as u8
}

/// A smooth horizontal ramp from black at the left edge to white at the
/// right, the same on every row.
pub fn gradient(width: u32, height: u32) -> Result<GrayImage> {
    let last = width.saturating_sub(1).max(1);
    GrayImage::from_fn(width, height, |x, _| level(x.min(last), last))
}

/// A step wedge: `steps` vertical bands of equal width, running from black to
/// white in equal steps of tone. Returns the image and its bands.
///
/// The width is rounded down to a whole number of bands.
///
/// # Panics
///
/// Panics if `steps` is less than two or wider than `width`.
pub fn step_wedge(width: u32, height: u32, steps: u32) -> Result<(GrayImage, Vec<Patch>)> {
    assert!(
        steps >= 2,
        "a step wedge needs at least two steps, got {steps}"
    );
    assert!(steps <= width, "{steps} steps do not fit in {width} pixels");
    let band = width / steps;
    let patches: Vec<Patch> = (0..steps)
        .map(|index| Patch {
            x: index * band,
            y: 0,
            width: band,
            height,
            value: level(index, steps - 1),
        })
        .collect();
    let image = GrayImage::from_fn(band * steps, height, |x, _| {
        patches[(x / band) as usize].value
    })?;
    Ok((image, patches))
}

/// A row of square patches, one for each of `percents` (0 is black, 100 is
/// white), each `size` pixels square, with no gaps. Returns the image and its
/// patches.
///
/// # Panics
///
/// Panics if `percents` is empty or holds a value above 100.
pub fn tone_patches(size: u32, percents: &[u32]) -> Result<(GrayImage, Vec<Patch>)> {
    assert!(!percents.is_empty(), "at least one patch is needed");
    assert!(
        percents.iter().all(|&percent| percent <= 100),
        "a percentage is at most 100"
    );
    let patches: Vec<Patch> = percents
        .iter()
        .zip(0u32..)
        .map(|(&percent, index)| Patch {
            x: index * size,
            y: 0,
            width: size,
            height: size,
            value: level(percent, 100),
        })
        .collect();
    let width = size * percents.len() as u32;
    let image = GrayImage::from_fn(width, size, |x, _| patches[(x / size) as usize].value)?;
    Ok((image, patches))
}

/// A radial ramp: white at the centre, falling evenly to black at the
/// distance of the nearest edge. It has no preferred direction, so it shows
/// up a dither that has one.
pub fn radial(size: u32) -> Result<GrayImage> {
    let centre = f64::from(size) / 2.0;
    GrayImage::from_fn(size, size, |x, y| {
        let dx = f64::from(x) + 0.5 - centre;
        let dy = f64::from(y) + 0.5 - centre;
        let distance = (dx * dx + dy * dy).sqrt();
        let tone = (1.0 - distance / centre).clamp(0.0, 1.0);
        (tone * 255.0 + 0.5).floor() as u8
    })
}

/// A soft bump: 1 at its centre, falling smoothly to nothing, about `spread`
/// wide. A rational function rather than a Gaussian, so no exponential is
/// needed.
fn bump(dx: f64, dy: f64, spread: f64) -> f64 {
    let q = 1.0 + (dx * dx + dy * dy) / (spread * spread);
    1.0 / (q * q)
}

/// A synthetic photograph, the same for the same `seed` at any size: soft
/// light and dark masses, a diagonal sweep of tone, one hard edge and fine
/// grain. It has the mix of smooth tone and detail that a real photo has,
/// without being one.
///
/// The picture is defined on the unit square and sampled at whatever size is
/// asked for, so a 45-megapixel version for a performance test shows the same
/// scene as the small one in `testdata/`. Rows are independent and need
/// nothing but arithmetic, so it is quick to make.
pub fn synthetic_photo(width: u32, height: u32, seed: u64) -> Result<GrayImage> {
    let mut rng = Rng::new(seed);
    // Masses of light and dark: (centre x, centre y, spread, strength).
    let masses: Vec<(f64, f64, f64, f64)> = (0..9)
        .map(|index| {
            let strength = if index % 2 == 0 { 0.55 } else { -0.45 };
            (
                rng.uniform(),
                rng.uniform(),
                rng.range(0.08, 0.3),
                strength * rng.range(0.6, 1.0),
            )
        })
        .collect();
    // The hard edge: everything on one side of a slanted line is darker.
    let (edge_x, edge_slope) = (rng.range(0.55, 0.8), rng.range(-0.4, 0.4));
    let grain_seed = rng.next_u64();

    let (w, h) = (f64::from(width), f64::from(height));
    GrayImage::from_fn(width, height, |x, y| {
        let u = (f64::from(x) + 0.5) / w;
        let v = (f64::from(y) + 0.5) / h;
        let mut tone = 0.42 + 0.22 * (u - v);
        for &(cx, cy, spread, strength) in &masses {
            tone += strength * bump(u - cx, v - cy, spread);
        }
        if u > edge_x + edge_slope * (v - 0.5) {
            tone -= 0.18;
        }
        tone += 0.03 * grain(x, y, grain_seed);
        (tone.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8
    })
}

/// A repeatable number from -1 to 1 for the pixel at `(x, y)`, by hashing the
/// coordinates. Unlike a running generator it does not depend on the order
/// pixels are visited in.
fn grain(x: u32, y: u32, seed: u64) -> f64 {
    let mut state = Rng::new(seed ^ (u64::from(x) << 32) ^ u64::from(y));
    state.uniform() * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(image: &GrayImage) -> f64 {
        image
            .as_slice()
            .iter()
            .map(|&value| f64::from(value))
            .sum::<f64>()
            / image.as_slice().len() as f64
    }

    #[test]
    fn levels_round_to_nearest() {
        assert_eq!(level(0, 100), 0);
        assert_eq!(level(100, 100), 255);
        assert_eq!(level(50, 100), 128); // 127.5 rounds up
        assert_eq!(level(10, 100), 26); // 25.5 rounds up
        assert_eq!(level(25, 100), 64); // 63.75
        assert_eq!(level(1, 3), 85);
        assert_eq!(level(7, 15), 119);
    }

    #[test]
    fn gradient_runs_black_to_white_without_reversing() {
        let image = gradient(1024, 4).unwrap();
        let row = image.row(0);
        assert_eq!(row[0], 0);
        assert_eq!(row[1023], 255);
        assert!(
            row.windows(2)
                .all(|pair| pair[1] >= pair[0] && pair[1] - pair[0] <= 1)
        );
        // Every level appears, and every row is the same.
        let mut seen = [false; 256];
        for &value in row {
            seen[value as usize] = true;
        }
        assert!(seen.iter().all(|&seen| seen));
        assert_eq!(image.row(3), row);
        assert!((mean(&image) - 127.5).abs() < 0.01);
    }

    #[test]
    fn a_gradient_one_pixel_wide_does_not_divide_by_zero() {
        assert_eq!(gradient(1, 2).unwrap().as_slice(), &[0, 0]);
        assert_eq!(gradient(2, 1).unwrap().as_slice(), &[0, 255]);
    }

    #[test]
    fn step_wedge_bands_are_flat_and_evenly_spaced() {
        let (image, patches) = step_wedge(512, 8, 16).unwrap();
        assert_eq!((image.width(), image.height()), (512, 8));
        assert_eq!(patches.len(), 16);
        assert_eq!(patches[0].value, 0);
        assert_eq!(patches[15].value, 255);
        for (index, patch) in patches.iter().enumerate() {
            assert_eq!(patch.value, (index as u8) * 17, "255 / 15 is exactly 17");
            assert_eq!((patch.width, patch.height), (32, 8));
            for y in patch.y..patch.y + patch.height {
                for x in patch.x..patch.x + patch.width {
                    assert_eq!(image[(x, y)], patch.value);
                }
            }
        }
    }

    #[test]
    fn step_wedge_width_is_cut_to_whole_bands() {
        let (image, patches) = step_wedge(100, 2, 8).unwrap();
        assert_eq!(image.width(), 96);
        assert_eq!(
            patches.last().unwrap().x + patches.last().unwrap().width,
            96
        );
    }

    #[test]
    fn tone_patches_hold_the_requested_tones() {
        let (image, patches) = tone_patches(16, &[0, 10, 25, 50, 75, 90, 100]).unwrap();
        assert_eq!((image.width(), image.height()), (112, 16));
        let values: Vec<u8> = patches.iter().map(|patch| patch.value).collect();
        assert_eq!(values, [0, 26, 64, 128, 191, 230, 255]);
        assert_eq!(image[(0, 0)], 0);
        assert_eq!(image[(111, 15)], 255);
        assert_eq!(image[(48, 8)], 128);
    }

    #[test]
    fn radial_is_bright_in_the_middle_and_symmetric() {
        let image = radial(64).unwrap();
        assert!(image[(32, 32)] > 245);
        assert_eq!(image[(0, 0)], 0);
        assert_eq!(image[(0, 32)], 4, "half a pixel in from the edge");
        for y in 0..64 {
            for x in 0..64 {
                let value = image[(x, y)];
                assert_eq!(value, image[(63 - x, y)]);
                assert_eq!(value, image[(x, 63 - y)]);
                assert_eq!(value, image[(y, x)]);
            }
        }
    }

    #[test]
    fn synthetic_photo_is_repeatable_and_varied() {
        let photo = synthetic_photo(160, 120, 1).unwrap();
        assert_eq!(photo, synthetic_photo(160, 120, 1).unwrap());
        assert_ne!(photo, synthetic_photo(160, 120, 2).unwrap());

        // It uses most of the tonal range and is neither blown out nor
        // crushed.
        let (darkest, lightest) = photo
            .as_slice()
            .iter()
            .fold((255u8, 0u8), |(low, high), &value| {
                (low.min(value), high.max(value))
            });
        assert!(darkest < 40, "darkest {darkest}");
        assert!(lightest > 215, "lightest {lightest}");
        let average = mean(&photo);
        assert!((70.0..=185.0).contains(&average), "mean {average}");
        let clipped = photo
            .as_slice()
            .iter()
            .filter(|&&value| value == 0 || value == 255)
            .count();
        assert!(
            clipped * 10 < photo.as_slice().len(),
            "{clipped} clipped pixels"
        );
    }

    #[test]
    fn synthetic_photo_shows_the_same_scene_at_any_size() {
        // The mean tone of a larger rendering matches the smaller one, grain
        // aside.
        let small = synthetic_photo(80, 60, 5).unwrap();
        let large = synthetic_photo(320, 240, 5).unwrap();
        assert!((mean(&small) - mean(&large)).abs() < 1.5);
    }

    #[test]
    fn grain_does_not_depend_on_visiting_order() {
        assert_eq!(grain(3, 9, 77), grain(3, 9, 77));
        assert_ne!(grain(3, 9, 77), grain(9, 3, 77));
        assert!((-1.0..=1.0).contains(&grain(12, 34, 56)));
    }
}
