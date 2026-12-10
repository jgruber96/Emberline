//! Working on the rows of an image on several threads, with the same result
//! as on one.
//!
//! Every stage that uses this computes each row from data that no other row
//! writes, so the result does not depend on how the rows are shared out, or
//! on how many threads there are. The tests of each stage hold it to that by
//! comparing one thread with several.

use std::num::NonZeroUsize;
use std::ops::Range;

/// The most threads a stage is given, however many the machine has.
const MOST: usize = 32;

/// Below this many pixels a band is not worth a thread of its own.
const SMALLEST_BAND: usize = 1 << 16;

/// How many threads to work on: as many as the machine can run at once.
pub(crate) fn available() -> usize {
    std::thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1)
        .clamp(1, MOST)
}

/// The rows `0..height` shared out into at most `threads` runs of whole
/// rows, in order. Small images get fewer bands than there are threads.
pub(crate) fn bands(width: usize, height: usize, threads: usize) -> Vec<Range<usize>> {
    if height == 0 {
        return Vec::new();
    }
    let worth = (width.saturating_mul(height) / SMALLEST_BAND).max(1);
    let count = threads.clamp(1, MOST).min(worth).min(height);
    let rows = height.div_ceil(count);
    (0..height)
        .step_by(rows)
        .map(|first| first..(first + rows).min(height))
        .collect()
}

/// Runs `work` on every band of `plane`, an image `width` pixels wide stored
/// row by row, on up to `threads` threads. `work` is given the band's first
/// row and its pixels.
pub(crate) fn each_band<P: Send>(
    plane: &mut [P],
    width: usize,
    threads: usize,
    work: impl Fn(usize, &mut [P]) + Sync,
) {
    each_band_of_two(plane, None::<&mut [u8]>, width, threads, |first, a, _| {
        work(first, a);
    });
}

/// As [`each_band`], for two planes of the same size worked on together:
/// `work` is given the band's first row and its pixels in each plane. The
/// second plane may be absent.
pub(crate) fn each_band_of_two<A: Send, B: Send>(
    first_plane: &mut [A],
    second_plane: Option<&mut [B]>,
    width: usize,
    threads: usize,
    work: impl Fn(usize, &mut [A], Option<&mut [B]>) + Sync,
) {
    if width == 0 {
        return;
    }
    let height = first_plane.len() / width;
    let bands = bands(width, height, threads);
    let work = &work;
    std::thread::scope(|scope| {
        let mut rest_a = first_plane;
        let mut rest_b = second_plane;
        let last = bands.len().saturating_sub(1);
        for (index, band) in bands.into_iter().enumerate() {
            let pixels = band.len() * width;
            let (band_a, after_a) = rest_a.split_at_mut(pixels);
            rest_a = after_a;
            let band_b = match rest_b.take() {
                Some(plane) => {
                    let (band_b, after_b) = plane.split_at_mut(pixels);
                    rest_b = Some(after_b);
                    Some(band_b)
                }
                None => None,
            };
            if index == last {
                // The last band is this thread's own share.
                work(band.start, band_a, band_b);
            } else {
                scope.spawn(move || work(band.start, band_a, band_b));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_cover_every_row_once_and_in_order() {
        for (width, height, threads) in [
            (1000, 1000, 1),
            (1000, 1000, 7),
            (1000, 1001, 8),
            (4000, 3, 16),
            (1, 1, 32),
            (8192, 5464, 32),
            (10, 100_000, 5),
        ] {
            let bands = bands(width, height, threads);
            assert!(!bands.is_empty());
            assert!(bands.len() <= threads, "{bands:?}");
            assert_eq!(bands[0].start, 0);
            assert_eq!(bands.last().unwrap().end, height);
            for pair in bands.windows(2) {
                assert_eq!(pair[0].end, pair[1].start);
            }
            assert!(bands.iter().all(|band| !band.is_empty()));
        }
        assert!(bands(100, 0, 4).is_empty());
    }

    #[test]
    fn a_small_image_is_not_cut_into_slivers() {
        assert_eq!(bands(100, 100, 32).len(), 1);
        assert_eq!(bands(1000, 1000, 32).len(), 15);
        // More threads than the machine could use are not asked for.
        assert!(bands(8192, 5464, 1000).len() <= MOST);
    }

    #[test]
    fn every_band_is_worked_on_with_its_first_row() {
        let (width, height) = (300, 700);
        let mut plane = vec![0u32; width * height];
        each_band_of_two(&mut plane, None::<&mut [u8]>, width, 8, |first, band, _| {
            for (offset, row) in band.chunks_exact_mut(width).enumerate() {
                row.fill((first + offset) as u32);
            }
        });
        for (y, row) in plane.chunks_exact(width).enumerate() {
            assert!(row.iter().all(|&value| value == y as u32), "row {y}");
        }
    }

    #[test]
    fn two_planes_are_cut_at_the_same_rows() {
        let (width, height) = (512, 600);
        let mut a = vec![0u16; width * height];
        let mut b = vec![0u8; width * height];
        each_band_of_two(&mut a, Some(&mut b[..]), width, 6, |first, a, b| {
            let b = b.expect("the second plane was given");
            assert_eq!(a.len(), b.len());
            a.fill(first as u16);
            b.fill((first % 251) as u8);
        });
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(usize::from(*a) % 251, usize::from(*b));
        }
        // Without a second plane the work is told so.
        each_band_of_two(&mut a, None::<&mut [u8]>, width, 6, |_, _, b| {
            assert!(b.is_none());
        });
    }

    #[test]
    fn there_is_always_at_least_one_thread() {
        assert!((1..=MOST).contains(&available()));
    }
}
