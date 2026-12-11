//! The picture made small enough to work on: its colours averaged over
//! blocks of pixels.
//!
//! A subject is found on a picture a few hundred pixels across, and its edge
//! is refined on one of about a thousand; a camera's twelve or forty-five
//! million pixels are not needed for either, and would take minutes. The
//! averages are sums of whole numbers, so they are exact, and the same on
//! any number of threads.

use ember_core::geometry::PixelSize;
use ember_core::raster::{Picture, Raster};

use super::mixture::Colour;
use crate::threads;

/// A picture reduced: its colours, and how opaque each pixel is where the
/// picture has an alpha channel.
#[derive(Debug, Clone)]
pub(crate) struct Small {
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// Red, green and blue as the file stores them, 0 to 255, row by row.
    pub(crate) colours: Vec<Colour>,
    /// 0 clear to 1 opaque.
    pub(crate) alpha: Option<Vec<f32>>,
}

/// The size of a picture of `size` reduced so that its longer side is at
/// most `longest` pixels. A picture already that small keeps its size.
pub(crate) fn fitted(size: PixelSize, longest: u32) -> (usize, usize) {
    let longer = size.width.max(size.height).max(1);
    if longer <= longest {
        return (size.width as usize, size.height as usize);
    }
    let side = |pixels: u32| {
        let scaled =
            (u64::from(pixels) * u64::from(longest) + u64::from(longer) / 2) / u64::from(longer);
        scaled.max(1) as usize
    };
    (side(size.width), side(size.height))
}

/// Where block `index` of `blocks` begins, in a side of `pixels`.
fn edge(index: usize, blocks: usize, pixels: usize) -> usize {
    (index as u64 * pixels as u64 / blocks as u64) as usize
}

/// Averages `image` over blocks into `width` by `height` pixels. `rgba`
/// reads a pixel as red, green, blue and alpha, each from 0 to `most`.
fn average<P: Copy + Sync>(
    image: &Raster<P>,
    (width, height): (usize, usize),
    most: u32,
    with_alpha: bool,
    threads: usize,
    rgba: impl Fn(P) -> [u32; 4] + Sync,
) -> Small {
    let (from_w, from_h) = (image.width() as usize, image.height() as usize);
    let mut colours = vec![[0.0f32; 3]; width * height];
    let mut alpha = with_alpha.then(|| vec![0.0f32; width * height]);
    let columns: Vec<(usize, usize)> = (0..width)
        .map(|i| {
            let from = edge(i, width, from_w);
            (from, edge(i + 1, width, from_w).max(from + 1))
        })
        .collect();
    let pixels = image.as_slice();
    threads::each_band_of_two(
        &mut colours,
        alpha.as_deref_mut(),
        width,
        threads,
        |first, colours, mut alpha| {
            let mut sums = vec![[0u64; 4]; width];
            for (offset, row) in colours.chunks_exact_mut(width).enumerate() {
                let j = first + offset;
                let top = edge(j, height, from_h);
                let bottom = edge(j + 1, height, from_h).max(top + 1);
                sums.fill([0; 4]);
                for y in top..bottom {
                    let line = &pixels[y * from_w..(y + 1) * from_w];
                    for (sum, &(left, right)) in sums.iter_mut().zip(&columns) {
                        for &pixel in &line[left..right] {
                            let [r, g, b, a] = rgba(pixel);
                            sum[0] += u64::from(r);
                            sum[1] += u64::from(g);
                            sum[2] += u64::from(b);
                            sum[3] += u64::from(a);
                        }
                    }
                }
                let rows = (bottom - top) as f64;
                for (i, (colour, sum)) in row.iter_mut().zip(&sums).enumerate() {
                    let count = rows * (columns[i].1 - columns[i].0) as f64 * f64::from(most);
                    *colour = [sum[0], sum[1], sum[2]].map(|s| (s as f64 * 255.0 / count) as f32);
                    if let Some(alpha) = alpha.as_deref_mut() {
                        alpha[offset * width + i] = (sum[3] as f64 / count) as f32;
                    }
                }
            }
        },
    );
    Small {
        width,
        height,
        colours,
        alpha,
    }
}

/// `picture` reduced so that its longer side is at most `longest` pixels.
pub(crate) fn reduce(picture: &Picture, longest: u32, threads: usize) -> Small {
    let size = fitted(picture.size(), longest);
    let with_alpha = picture.has_alpha();
    const EIGHT: u32 = u8::MAX as u32;
    const SIXTEEN: u32 = u16::MAX as u32;
    let wide = u32::from;
    match picture {
        Picture::Gray8(image) => average(image, size, EIGHT, with_alpha, threads, |v| {
            [wide(v), wide(v), wide(v), EIGHT]
        }),
        Picture::GrayAlpha8(image) => average(image, size, EIGHT, with_alpha, threads, |p| {
            [wide(p[0]), wide(p[0]), wide(p[0]), wide(p[1])]
        }),
        Picture::Rgb8(image) => average(image, size, EIGHT, with_alpha, threads, |p| {
            [wide(p[0]), wide(p[1]), wide(p[2]), EIGHT]
        }),
        Picture::Rgba8(image) => average(image, size, EIGHT, with_alpha, threads, |p| p.map(wide)),
        Picture::Gray16(image) => average(image, size, SIXTEEN, with_alpha, threads, |v| {
            [u32::from(v), u32::from(v), u32::from(v), SIXTEEN]
        }),
        Picture::GrayAlpha16(image) => average(image, size, SIXTEEN, with_alpha, threads, |p| {
            [
                u32::from(p[0]),
                u32::from(p[0]),
                u32::from(p[0]),
                u32::from(p[1]),
            ]
        }),
        Picture::Rgb16(image) => average(image, size, SIXTEEN, with_alpha, threads, |p| {
            [u32::from(p[0]), u32::from(p[1]), u32::from(p[2]), SIXTEEN]
        }),
        Picture::Rgba16(image) => average(image, size, SIXTEEN, with_alpha, threads, |p| {
            p.map(u32::from)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_core::raster::{GrayImage, RgbImage};

    #[test]
    fn a_picture_is_fitted_within_the_longest_side() {
        assert_eq!(fitted(PixelSize::new(4000, 3000), 512), (512, 384));
        assert_eq!(fitted(PixelSize::new(3000, 4000), 512), (384, 512));
        assert_eq!(fitted(PixelSize::new(300, 200), 512), (300, 200));
        assert_eq!(fitted(PixelSize::new(10_000, 3), 512), (512, 1));
        assert_eq!(fitted(PixelSize::new(1, 1), 512), (1, 1));
    }

    #[test]
    fn a_small_picture_keeps_its_own_colours() {
        let image = RgbImage::from_fn(5, 4, |x, y| [x as u8 * 10, y as u8 * 20, 7]).unwrap();
        let small = reduce(&Picture::Rgb8(image.clone()), 512, 4);
        assert_eq!((small.width, small.height), (5, 4));
        assert!(small.alpha.is_none());
        for (colour, pixel) in small.colours.iter().zip(image.as_slice()) {
            assert_eq!(*colour, pixel.map(f32::from));
        }
    }

    #[test]
    fn a_large_picture_is_averaged_over_blocks() {
        // Columns of 0 and 200 by turns: each block of four holds two of
        // each, whichever rows it takes.
        let image = GrayImage::from_fn(400, 300, |x, _| if x % 2 == 0 { 0 } else { 200 }).unwrap();
        let small = reduce(&Picture::Gray8(image), 100, 1);
        assert_eq!((small.width, small.height), (100, 75));
        assert!(small.colours.iter().all(|c| *c == [100.0, 100.0, 100.0]));
    }

    #[test]
    fn sixteen_bits_and_alpha_come_to_the_same_scale() {
        let image = Raster::from_fn(8, 8, |x, _| {
            if x < 4 {
                [u16::MAX, 0, 0, u16::MAX]
            } else {
                [0, u16::MAX, 0, 0]
            }
        })
        .unwrap();
        let small = reduce(&Picture::Rgba16(image), 2, 1);
        let (red, green) = ([255.0, 0.0, 0.0], [0.0, 255.0, 0.0]);
        assert_eq!(small.colours, vec![red, green, red, green]);
        assert_eq!(small.alpha, Some(vec![1.0, 0.0, 1.0, 0.0]));
    }

    #[test]
    fn the_average_is_the_same_on_any_number_of_threads() {
        let image = RgbImage::from_fn(1700, 1300, |x, y| {
            let hash = (x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B)) >> 8;
            [hash as u8, (hash >> 8) as u8, (hash >> 16) as u8]
        })
        .unwrap();
        let picture = Picture::Rgb8(image);
        let one = reduce(&picture, 700, 1);
        let many = reduce(&picture, 700, 7);
        assert_eq!(one.colours, many.colours);
    }
}
