//! The edge of the subject, refined: from a hard cut on a small picture to
//! a soft edge that follows the picture, fine strands included.
//!
//! The cut says of each pixel of a small picture whether it is subject. An
//! engraving needs more: an edge that lies where the picture's own edge
//! lies, a pixel or two from where the small picture could put it, and
//! pixels that are partly subject, as at the rim of hair or fur, kept in
//! part.
//!
//! Both come from the guided filter of He, Sun and Tang ("Guided Image
//! Filtering", European Conference on Computer Vision, 2010; IEEE
//! Transactions on Pattern Analysis and Machine Intelligence, 2013), with
//! the picture in colour as the guide (their section 3.5) and the cut as
//! the image filtered, which is the use their section 4 calls feathering.
//! Round every pixel, over a small square, it finds the straight-line rule
//! from colour to "how much subject" that best fits the cut there, and
//! applies the rule to the pixel's own colour. Where the square lies wholly
//! in or out of the subject the rule is flat and nothing changes. Where it
//! lies across the edge the rule says "this colour is subject, that one is
//! background", so the edge moves to where the colours change, and a strand
//! of the subject's colour beyond the cut is found.
//!
//! GrabCut's own answer to this, border matting (its section 4), fits one
//! smooth profile along the whole outline; it cannot follow a strand of
//! hair, which is what a portrait most needs.

use super::area::box_mean;
use super::small::Small;

/// How far the filter looks round each pixel, as a share of the picture's
/// longer side: ten pixels in a thousand.
const REACH: f64 = 0.01;

/// The filter's `epsilon`, with colour from 0 to 1: how much the colours in
/// a square must vary before the rule follows them. Below it, variation is
/// taken for noise and the edge is left smooth.
const EPSILON: f64 = 2e-4;

/// How much of an edge's two ends is given up: what the filter leaves below
/// this is background, and above one less this is subject. It keeps a faint
/// veil of background from being engraved round the subject.
const TOE: f32 = 0.08;

/// The subject's edge refined. `cut` says how much of each pixel of
/// `picture` is subject, 0 to 1, as the hard cut has it; the result says
/// the same, by the picture's own edges.
pub(crate) fn refine(picture: &Small, cut: &[f32]) -> Vec<f32> {
    let (width, height) = (picture.width, picture.height);
    let pixels = width * height;
    let radius = ((width.max(height) as f64 * REACH).round() as usize).max(2);
    let mut table = Vec::new();
    let mut mean = |plane: &[f32]| box_mean(plane, width, radius, &mut table);

    // The guide, 0 to 1, and its averages.
    let channel = |c: usize| -> Vec<f32> {
        picture
            .colours
            .iter()
            .map(|colour| colour[c] / 255.0)
            .collect()
    };
    let guide = [channel(0), channel(1), channel(2)];
    let product =
        |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
    let mean_guide = [mean(&guide[0]), mean(&guide[1]), mean(&guide[2])];
    let mean_cut = mean(cut);
    let mean_guide_cut = [
        mean(&product(&guide[0], cut)),
        mean(&product(&guide[1], cut)),
        mean(&product(&guide[2], cut)),
    ];
    // The six products of the guide with itself: rr, rg, rb, gg, gb, bb.
    let pairs = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)];
    let mean_products = pairs.map(|(a, b)| mean(&product(&guide[a], &guide[b])));

    // The rule round every pixel: `cut = a . colour + b`.
    let mut a = [
        vec![0.0f32; pixels],
        vec![0.0f32; pixels],
        vec![0.0f32; pixels],
    ];
    let mut b = vec![0.0f32; pixels];
    for i in 0..pixels {
        let m = [
            f64::from(mean_guide[0][i]),
            f64::from(mean_guide[1][i]),
            f64::from(mean_guide[2][i]),
        ];
        let p = f64::from(mean_cut[i]);
        // How the colours vary in the square, and with the cut.
        let spread = |k: usize| {
            let (c, d) = pairs[k];
            f64::from(mean_products[k][i]) - m[c] * m[d]
        };
        let (xx, xy, xz) = (spread(0) + EPSILON, spread(1), spread(2));
        let (yy, yz, zz) = (spread(3) + EPSILON, spread(4), spread(5) + EPSILON);
        let with_cut = [0, 1, 2].map(|c| f64::from(mean_guide_cut[c][i]) - m[c] * p);
        // The inverse of the spread, by cofactors.
        let (cxx, cxy, cxz) = (yy * zz - yz * yz, xz * yz - xy * zz, xy * yz - xz * yy);
        let size = xx * cxx + xy * cxy + xz * cxz;
        let (cyy, cyz, czz) = (xx * zz - xz * xz, xy * xz - xx * yz, xx * yy - xy * xy);
        let rule = [
            (cxx * with_cut[0] + cxy * with_cut[1] + cxz * with_cut[2]) / size,
            (cxy * with_cut[0] + cyy * with_cut[1] + cyz * with_cut[2]) / size,
            (cxz * with_cut[0] + cyz * with_cut[1] + czz * with_cut[2]) / size,
        ];
        for c in 0..3 {
            a[c][i] = rule[c] as f32;
        }
        b[i] = (p - rule[0] * m[0] - rule[1] * m[1] - rule[2] * m[2]) as f32;
    }

    // Every square a pixel lies in has a rule for it; it gets their average.
    let mean_a = [mean(&a[0]), mean(&a[1]), mean(&a[2])];
    let mean_b = mean(&b);
    (0..pixels)
        .map(|i| {
            let soft = mean_a[0][i] * guide[0][i]
                + mean_a[1][i] * guide[1][i]
                + mean_a[2][i] * guide[2][i]
                + mean_b[i];
            ((soft - TOE) / (1.0 - 2.0 * TOE)).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: [f32; 3] = [40.0, 30.0, 20.0];
    const LIGHT: [f32; 3] = [210.0, 200.0, 190.0];

    /// A picture `size` pixels square, dark left of `edge` and light from
    /// it on.
    fn halves(size: usize, edge: usize) -> Small {
        Small {
            width: size,
            height: size,
            colours: (0..size * size)
                .map(|i| if i % size < edge { DARK } else { LIGHT })
                .collect(),
            alpha: None,
        }
    }

    /// A cut that takes every pixel left of `edge` for subject.
    fn left_of(size: usize, edge: usize) -> Vec<f32> {
        (0..size * size)
            .map(|i| if i % size < edge { 1.0 } else { 0.0 })
            .collect()
    }

    #[test]
    fn a_pixel_that_is_half_subject_is_kept_by_half() {
        // Between the dark and the light, one column half-way between them
        // in colour, as the rim of a subject is. The cut has to take it for
        // one side or the other.
        let mut picture = halves(400, 200);
        for y in 0..400 {
            picture.colours[y * 400 + 200] = [125.0, 115.0, 105.0];
        }
        for edge in [200, 201] {
            let refined = refine(&picture, &left_of(400, edge));
            for y in [20, 200, 380] {
                let row = &refined[y * 400..(y + 1) * 400];
                assert!(row[..200].iter().all(|&v| v > 0.97), "row {y}");
                assert!((0.2..0.8).contains(&row[200]), "row {y}: {}", row[200]);
                assert!(row[201..].iter().all(|&v| v < 0.03), "row {y}");
            }
        }
    }

    #[test]
    fn a_clean_edge_and_what_lies_far_from_it_are_left_as_they_were_cut() {
        let picture = halves(400, 200);
        let cut = left_of(400, 200);
        assert_eq!(refine(&picture, &cut), cut);
        // Nothing at all to refine: all subject, or none.
        let all = vec![1.0; 400 * 400];
        assert_eq!(refine(&picture, &all), all);
        let none = vec![0.0; 400 * 400];
        assert_eq!(refine(&picture, &none), none);
    }

    #[test]
    fn a_strand_of_the_subjects_colour_beyond_the_cut_is_found() {
        // Dark subject on the left, and one dark row reaching out of it
        // into the light, which the cut missed.
        let mut picture = halves(400, 160);
        for x in 160..172 {
            picture.colours[200 * 400 + x] = DARK;
        }
        let refined = refine(&picture, &left_of(400, 160));
        for x in 160..164 {
            let (strand, beside) = (refined[200 * 400 + x], refined[197 * 400 + x]);
            // The strand is kept, less the further out it is.
            assert!(strand > 0.4, "x {x}: {strand}");
            assert!(strand < refined[200 * 400 + x - 1], "x {x}: {strand}");
            // And the light beside the strand is still background.
            assert!(beside < 0.05, "x {x}: {beside}");
        }
        assert!(refined[200 * 400 + 160] > 0.75);
        // Further out than the filter looks, the strand is not found.
        assert!(refined[200 * 400 + 171] < 0.05);
    }
}
