//! Holding a preview to a tone curve that was measured.
//!
//! The exposure model ([`super::model`]) predicts from geometry alone. A
//! tone curve from the logbook is a measurement of the same thing on the
//! real material: burned at this share of dots, or at this level of power,
//! a flat area came out this strongly marked. Where there is one, the
//! preview is held to it, so that a picture the photo pipeline has corrected
//! with the curve looks corrected, and one it has not looks as dark as the
//! card did.
//!
//! The curve speaks of areas, not of dots, so it is applied to areas: around
//! every pixel of the picture, the marks of the model are scaled until their
//! mean over the neighbourhood is what the curve gives for what was asked of
//! the laser there.
//!
//! - Where the model shows less mark than was measured, the difference is
//!   laid evenly over what the model left unmarked.
//! - Where it shows more, its marks are thinned evenly.
//!
//! The neighbourhood is about eight lines of the raster across, weighted
//! towards its middle. Once a pixel of the picture is itself that large,
//! which is any view of a whole job, it is the pixel: the preview then shows
//! exactly the curve's answer for the share of dots under each pixel. Closer
//! in, the dots of the model stay where they are and only their weight
//! changes.

use ember_core::tone::ToneCurve;

/// How many pixels of the picture either side of a pixel one pass of the
/// smoothing reaches, for a picture whose pixels are `step` cells across:
/// two cells' worth, so that the two passes together reach four.
pub(crate) fn radius(step: f64) -> usize {
    // Past a few hundred pixels the neighbourhood is the whole view anyway.
    (2.0 / step).round().min(512.0) as usize
}

/// Scales `mark`, a plane of `width` by `height` pixels, so that around each
/// pixel it averages what was measured.
///
/// `asked` is the mean over each pixel of what was asked of the laser. With
/// `curve`, it is the share of dots that are on, and the curve is applied to
/// its local mean: the measured mark for that share. Without, it already
/// holds the measured mark for each level of power, and is only smoothed.
pub(crate) fn hold(
    mark: &mut [f64],
    asked: &[f64],
    width: usize,
    height: usize,
    radius: usize,
    curve: Option<&ToneCurve>,
) {
    let model = smooth(mark, width, height, radius);
    let asked = smooth(asked, width, height, radius);
    for ((mark, &model), &asked) in mark.iter_mut().zip(&model).zip(&asked) {
        let measured = match curve {
            Some(curve) => curve.response(asked),
            None => asked.clamp(0.0, 1.0),
        };
        let here = mark.clamp(0.0, 1.0);
        let model = model.clamp(0.0, 1.0);
        *mark = if measured >= model {
            if model < 1.0 {
                here + (1.0 - here) * ((measured - model) / (1.0 - model))
            } else {
                here
            }
        } else {
            here * (measured / model)
        };
    }
}

/// The plane with every pixel replaced by a weighted mean of those around
/// it: a box of `2 * radius + 1` pixels run twice each way, which weights
/// the neighbourhood as a tent. At the edges of the plane the mean is taken
/// over what there is.
fn smooth(plane: &[f64], width: usize, height: usize, radius: usize) -> Vec<f64> {
    if radius == 0 {
        return plane.to_vec();
    }
    let mut current = plane.to_vec();
    let mut line = vec![0.0; width.max(height)];
    let mut out = vec![0.0; width.max(height)];
    for _ in 0..2 {
        for row in current.chunks_exact_mut(width) {
            boxed(row, &mut out[..width], radius);
            row.copy_from_slice(&out[..width]);
        }
        for column in 0..width {
            for (value, row) in line.iter_mut().zip(current.chunks_exact(width)) {
                *value = row[column];
            }
            boxed(&line[..height], &mut out[..height], radius);
            for (value, row) in out.iter().zip(current.chunks_exact_mut(width)) {
                row[column] = *value;
            }
        }
    }
    current
}

/// The mean of `line` over `radius` values either side of each, taken over
/// as many as there are near the ends.
fn boxed(line: &[f64], out: &mut [f64], radius: usize) {
    let length = line.len();
    // Running totals up to each value; `f64` holds a sum of marks exactly
    // enough that their differences lose nothing that shows.
    let mut total = 0.0;
    let mut totals = Vec::with_capacity(length + 1);
    totals.push(0.0);
    for value in line {
        total += value;
        totals.push(total);
    }
    for (index, value) in out.iter_mut().enumerate() {
        let from = index.saturating_sub(radius);
        let to = (index + radius + 1).min(length);
        *value = (totals[to] - totals[from]) / (to - from) as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain() -> ToneCurve {
        ToneCurve::from_points([(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)]).unwrap()
    }

    #[test]
    fn the_neighbourhood_is_four_lines_either_way_and_a_pixel_when_zoomed_out() {
        assert_eq!(radius(1.0), 2);
        assert_eq!(radius(0.1), 20);
        assert_eq!(radius(2.0), 1);
        assert_eq!(radius(4.0), 1);
        assert_eq!(radius(4.5), 0);
        assert_eq!(radius(40.0), 0);
        assert_eq!(radius(1e-6), 512);
    }

    #[test]
    fn smoothing_keeps_a_flat_plane_flat_and_spreads_a_point_as_a_tent() {
        let flat = vec![0.3; 7 * 5];
        for value in smooth(&flat, 7, 5, 2) {
            assert!((value - 0.3).abs() < 1e-12);
        }
        // One bright value in a long line: two passes of a box of three
        // make the weights 1, 2, 3, 2, 1 over nine.
        let mut line = vec![0.0; 11];
        line[5] = 9.0;
        let smoothed = smooth(&line, 11, 1, 1);
        let expected = [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 2.0, 1.0, 0.0, 0.0, 0.0];
        for (value, expected) in smoothed.iter().zip(expected) {
            assert!((value - expected).abs() < 1e-12, "{smoothed:?}");
        }
        assert_eq!(smooth(&line, 11, 1, 0), line);
    }

    /// Zoomed out, the pixel is the neighbourhood, and the result is the
    /// curve's answer whatever the model said.
    #[test]
    fn a_pixel_that_is_its_own_neighbourhood_shows_what_was_measured() {
        let curve = gain();
        for asked in [0.0, 0.1, 0.25, 0.5, 0.8, 1.0] {
            for model in [0.0, 0.2, 0.5, 0.9, 1.0] {
                // The model cannot show a mark where nothing was asked,
                // nor less than all where everything was.
                if (asked == 0.0 && model > 0.0) || (asked == 1.0 && model < 1.0) {
                    continue;
                }
                let mut mark = vec![model];
                hold(&mut mark, &[asked], 1, 1, 0, Some(&curve));
                let expected = curve.response(asked);
                assert!(
                    (mark[0] - expected).abs() < 1e-12,
                    "asked {asked}, model {model}: {} not {expected}",
                    mark[0]
                );
            }
        }
    }

    /// Closer in, dots stay dots: a flat field of dots keeps its pattern,
    /// and its mean becomes what was measured.
    #[test]
    fn a_field_of_dots_keeps_its_pattern_and_takes_the_measured_mean() {
        let (width, height) = (40, 40);
        // A chequer: half the pixels fully marked, and the laser asked for
        // just that.
        let chequer: Vec<f64> = (0..width * height)
            .map(|index| f64::from(u8::from((index % width + index / width) % 2 == 0)))
            .collect();
        for (curve, expected) in [
            (gain(), 0.7),
            (ToneCurve::identity(), 0.5),
            (
                ToneCurve::from_points([(0.0, 0.0), (0.5, 0.3), (1.0, 1.0)]).unwrap(),
                0.3,
            ),
        ] {
            let mut mark = chequer.clone();
            hold(&mut mark, &chequer, width, height, 3, Some(&curve));
            // Away from the edges, where the neighbourhood is whole.
            let inner: Vec<f64> = (10..30)
                .flat_map(|y| (10..30).map(move |x| (x, y)))
                .map(|(x, y)| mark[y * width + x])
                .collect();
            let mean = inner.iter().sum::<f64>() / inner.len() as f64;
            assert!((mean - expected).abs() < 0.01, "{expected}: mean {mean}");
            // Marked pixels are still the stronger ones.
            let (on, off) = (mark[11 * width + 11], mark[11 * width + 12]);
            assert!(on > off, "{on} and {off}");
            assert!(mark.iter().all(|value| (0.0..=1.0).contains(value)));
        }
    }

    #[test]
    fn solid_and_blank_areas_are_left_as_they_are() {
        let curve = gain();
        let (width, height) = (30, 6);
        // Left half fully on, right half off.
        let field: Vec<f64> = (0..width * height)
            .map(|index| f64::from(u8::from(index % width < 15)))
            .collect();
        let mut mark = field.clone();
        hold(&mut mark, &field, width, height, 2, Some(&curve));
        assert_eq!(mark[3 * width + 2], 1.0);
        assert_eq!(mark[3 * width + 27], 0.0);
        // At the edge between them the measured gain shows as a little
        // mark just outside the solid.
        assert!(mark[3 * width + 15] > 0.0 && mark[3 * width + 15] < 0.5);
        assert_eq!(mark[3 * width + 14], 1.0);
    }

    /// For a raster that varies power the measured mark of each level is
    /// what `asked` already holds; it is only smoothed.
    #[test]
    fn without_a_curve_the_asked_plane_is_the_measure() {
        let mut mark = vec![0.9; 4];
        hold(&mut mark, &[0.4; 4], 2, 2, 0, None);
        for value in mark {
            assert!((value - 0.4).abs() < 1e-12);
        }
        let mut mark = vec![0.1; 4];
        hold(&mut mark, &[0.4; 4], 2, 2, 1, None);
        for value in mark {
            assert!((value - 0.4).abs() < 1e-12);
        }
    }
}
