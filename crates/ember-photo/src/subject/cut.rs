//! The subject cut from its background: GrabCut (Rother, Kolmogorov and
//! Blake, "GrabCut: Interactive Foreground Extraction using Iterated Graph
//! Cuts", ACM Transactions on Graphics, 2004), sections 2 and 3.
//!
//! Every pixel is given to the subject or to the background so that two
//! things together cost as little as they can:
//!
//! - **each pixel's colour fits its side.** The colours of each side are
//!   kept as a mixture ([`super::mixture`]), and a pixel costs how
//!   surprising its colour is in the mixture of the side it is given to;
//! - **the border between the sides runs where the picture changes.** Two
//!   neighbouring pixels given to different sides cost more the more alike
//!   their colours are: `gamma * exp(-beta * difference^2) / distance`, with
//!   `gamma` 50 as in the paper and `beta` set from the picture so that an
//!   average difference counts as one (the paper's equations 4, 5 and 11).
//!
//! The cheapest division for given mixtures is a minimum cut
//! ([`super::maxflow`]). The mixtures in turn are learned from the division,
//! so the two are repeated by turns, as the paper's figure 3 sets out, until
//! the division stops changing: each round can only make the whole cheaper.
//!
//! Some pixels are not open to question: what lies outside the box is
//! background, and what was marked by hand is what it was marked as. Those
//! are pulled to their side harder than all a pixel's neighbours together
//! could pull it away.
//!
//! # Twice, small and then large
//!
//! The rounds are run on a small picture ([`cut`]), where each takes a
//! fraction of a second. The division is then made once more on a picture
//! twice the size ([`recut`]), with the mixtures as they were learned and
//! only a band along the border open to question: everything further from
//! the border than the small picture could have misplaced it stays as it
//! was. That is the banded cut of Lombaert, Sun, Grady and Xu ("A Multilevel
//! Banded Graph Cuts Method for Fast Image Segmentation", International
//! Conference on Computer Vision, 2005): the border is found to the pixel
//! of the larger picture at a small part of the work of cutting it whole.

use super::maxflow::{Grid, HALF};
use super::mixture::{Colour, Mixture, PARTS, divide};
use super::small::Small;
use crate::threads;

/// What is known of a pixel before the cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Known {
    /// Nothing: the cut decides.
    Open,
    /// It is subject.
    Subject,
    /// It is background.
    Background,
    /// It is background, and neither side learns its colours from it. A
    /// place where the picture is clear, where whatever colour the file
    /// gives it means nothing; and the sliver below a box drawn nearly to
    /// the bottom of the picture, which may well be subject that the box
    /// left out (`below_the_box` in `mod.rs`).
    Clear,
}

/// The paper's `gamma`: what it costs to part two neighbours of the same
/// colour.
const GAMMA: f64 = 50.0;

/// Costs are whole numbers of hundredths.
const SCALE: f64 = 100.0;

/// The pull of a pixel that is not open to question: more than its eight
/// links together.
const CERTAIN: i32 = 8 * (GAMMA * SCALE) as i32 + 1;

/// The most rounds of learning and cutting. The division has nearly always
/// stopped changing by then.
const MOST_ROUNDS: usize = 8;

/// The neighbour of a pixel in each of [`HALF`]'s directions, as steps
/// across and down, and how far away its centre is.
const NEIGHBOURS: [(isize, isize, f64); 4] = [
    (1, 0, 1.0),
    (1, 1, std::f64::consts::SQRT_2),
    (0, 1, 1.0),
    (-1, 1, std::f64::consts::SQRT_2),
];

fn difference(a: Colour, b: Colour) -> f64 {
    let d = [
        f64::from(a[0]) - f64::from(b[0]),
        f64::from(a[1]) - f64::from(b[1]),
        f64::from(a[2]) - f64::from(b[2]),
    ];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

/// Calls `each` with every pair of neighbours: the pixel, the direction of
/// [`HALF`], and the neighbour's index.
fn each_pair(width: usize, height: usize, mut each: impl FnMut(usize, usize, usize)) {
    for y in 0..height {
        for x in 0..width {
            for (direction, &(dx, dy, _)) in NEIGHBOURS.iter().enumerate() {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx < 0 || nx >= width as isize || ny >= height as isize {
                    continue;
                }
                each(y * width + x, direction, ny as usize * width + nx as usize);
            }
        }
    }
}

/// The grid of `picture` with every link given its cost.
fn linked(picture: &Small) -> Grid {
    let (width, height) = (picture.width, picture.height);
    let colours = &picture.colours;
    // The paper's beta: one over twice the average squared difference
    // between neighbours.
    let (mut sum, mut pairs) = (0.0f64, 0u64);
    each_pair(width, height, |here, _, there| {
        sum += difference(colours[here], colours[there]);
        pairs += 1;
    });
    let beta = if sum > 0.0 {
        pairs as f64 / (2.0 * sum)
    } else {
        0.0
    };
    let mut grid = Grid::new(width, height);
    each_pair(width, height, |here, direction, there| {
        let alike = libm::exp(-beta * difference(colours[here], colours[there]));
        let cost = GAMMA * alike / NEIGHBOURS[direction].2;
        grid.set_link(
            here % width,
            here / width,
            HALF[direction],
            (cost * SCALE).round() as i32,
        );
    });
    grid
}

/// The mixtures of the two sides, learned from the division: each pixel
/// goes to the cloud of its own side that it fits best, and the clouds are
/// made again from the pixels they were given (steps 1 and 2 of the
/// paper's figure 3).
fn learn(
    picture: &Small,
    subject: &[bool],
    known: &[Known],
    mixtures: &(Mixture, Mixture),
    threads: usize,
) -> (Mixture, Mixture) {
    let mut groups = vec![0u8; subject.len()];
    let width = picture.width;
    threads::each_band(&mut groups, width, threads, |first, band| {
        let start = first * width;
        for (offset, group) in band.iter_mut().enumerate() {
            let side = if subject[start + offset] {
                &mixtures.0
            } else {
                &mixtures.1
            };
            *group = side.group(picture.colours[start + offset]);
        }
    });
    let side = |wanted: bool| {
        Mixture::learn(
            picture
                .colours
                .iter()
                .zip(&groups)
                .zip(subject.iter().zip(known))
                .filter(move |&(_, (&is, &known))| is == wanted && known != Known::Clear)
                .map(|((&colour, &group), _)| (colour, group)),
        )
    };
    (side(true), side(false))
}

/// The mixtures to begin with: the colours of each side divided into
/// groups.
fn begin(picture: &Small, subject: &[bool], known: &[Known]) -> (Mixture, Mixture) {
    let side = |wanted: bool| {
        let colours: Vec<Colour> = picture
            .colours
            .iter()
            .zip(subject.iter().zip(known))
            .filter(|&(_, (&is, &known))| is == wanted && known != Known::Clear)
            .map(|(&colour, _)| colour)
            .collect();
        let groups = divide(&colours, PARTS);
        Mixture::learn(colours.into_iter().zip(groups))
    };
    (side(true), side(false))
}

/// A picture divided.
#[derive(Debug, Clone)]
pub(crate) struct Divided {
    /// Which pixels are subject.
    pub(crate) subject: Vec<bool>,
    /// The colours of the subject and of the background, as they were last
    /// learned; `None` where one side had nothing to learn from.
    pub(crate) mixtures: Option<(Mixture, Mixture)>,
}

/// How hard each pixel is pulled to the subject: by how much more
/// surprising its colour would be as background, or beyond question where
/// it is known.
fn pulls(
    picture: &Small,
    known: &[Known],
    mixtures: &(Mixture, Mixture),
    threads: usize,
) -> Vec<i32> {
    let width = picture.width;
    let mut pulls = vec![0i32; known.len()];
    threads::each_band(&mut pulls, width, threads, |first, band| {
        let start = first * width;
        for (offset, pull) in band.iter_mut().enumerate() {
            *pull = match known[start + offset] {
                Known::Subject => CERTAIN,
                Known::Background | Known::Clear => -CERTAIN,
                Known::Open => {
                    let colour = picture.colours[start + offset];
                    let by = mixtures.1.surprise(colour) - mixtures.0.surprise(colour);
                    let most = f64::from(CERTAIN - 1);
                    (by * SCALE).round().clamp(-most, most) as i32
                }
            };
        }
    });
    pulls
}

/// Cuts `grid` with the pulls given, and returns which pixels are left
/// with the subject.
fn divide_by(grid: &mut Grid, pulls: &[i32], width: usize) -> Vec<bool> {
    let height = pulls.len() / width.max(1);
    for y in 0..height {
        for x in 0..width {
            grid.set_terminal(x, y, pulls[y * width + x]);
        }
    }
    grid.solve();
    (0..pulls.len())
        .map(|i| grid.with_source(i % width, i / width))
        .collect()
}

/// Divides `picture` once, with `mixtures` as they stand: what
/// [`cut`] learned on a smaller picture, applied to a larger one. `known`
/// says which pixels are not open to question; it is the band along the
/// border that is.
pub(crate) fn recut(
    picture: &Small,
    known: &[Known],
    mixtures: &(Mixture, Mixture),
    threads: usize,
) -> Vec<bool> {
    let mut grid = linked(picture);
    divide_by(
        &mut grid,
        &pulls(picture, known, mixtures, threads),
        picture.width,
    )
}

/// Divides `picture` into subject and background. `known` says which pixels
/// are not open to question, and `start` is a first division to learn the
/// colours of each side from; it should agree with `known`.
///
/// With nothing on one side to learn from, the first division is returned
/// as it is.
pub(crate) fn cut(picture: &Small, known: &[Known], start: &[bool], threads: usize) -> Divided {
    let mut subject: Vec<bool> = start
        .iter()
        .zip(known)
        .map(|(&guess, &known)| match known {
            Known::Open => guess,
            Known::Subject => true,
            Known::Background | Known::Clear => false,
        })
        .collect();
    let mut mixtures = begin(picture, &subject, known);
    if mixtures.0.is_empty() || mixtures.1.is_empty() {
        return Divided {
            subject,
            mixtures: None,
        };
    }
    let mut grid = linked(picture);
    let open = known.iter().filter(|&&k| k == Known::Open).count();
    for _ in 0..MOST_ROUNDS {
        let learned = learn(picture, &subject, known, &mixtures, threads);
        if learned.0.is_empty() || learned.1.is_empty() {
            break;
        }
        mixtures = learned;
        let now = divide_by(
            &mut grid,
            &pulls(picture, known, &mixtures, threads),
            picture.width,
        );
        let changed = now.iter().zip(&subject).filter(|(a, b)| a != b).count();
        subject = now;
        // Settled: fewer than one open pixel in two thousand moved.
        if changed * 2000 <= open {
            break;
        }
    }
    Divided {
        subject,
        mixtures: Some(mixtures),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_fixtures::rng::Rng;

    /// A disc of one noisy colour on a ground of another.
    fn disc(size: usize, inside: Colour, outside: Colour, noise: f64) -> (Small, Vec<bool>) {
        let mut rng = Rng::new(5);
        let centre = size as f64 / 2.0;
        let mut truth = Vec::new();
        let mut colours = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let (dx, dy) = (x as f64 + 0.5 - centre, y as f64 + 0.5 - centre);
                let is = (dx * dx + dy * dy).sqrt() < size as f64 * 0.3;
                truth.push(is);
                let base = if is { inside } else { outside };
                colours.push(base.map(|level| {
                    (f64::from(level) + noise * rng.normal()).clamp(0.0, 255.0) as f32
                }));
            }
        }
        (
            Small {
                width: size,
                height: size,
                colours,
                alpha: None,
            },
            truth,
        )
    }

    /// Everything open and taken for subject inside the middle of the
    /// picture, background outside it.
    fn boxed(size: usize) -> (Vec<Known>, Vec<bool>) {
        let inside = |i: usize| {
            let (x, y) = (i % size, i / size);
            let margin = size / 10;
            (margin..size - margin).contains(&x) && (margin..size - margin).contains(&y)
        };
        let known = (0..size * size)
            .map(|i| {
                if inside(i) {
                    Known::Open
                } else {
                    Known::Background
                }
            })
            .collect();
        (known, (0..size * size).map(inside).collect())
    }

    fn wrong(found: &[bool], truth: &[bool]) -> usize {
        found.iter().zip(truth).filter(|(a, b)| a != b).count()
    }

    #[test]
    fn a_disc_is_cut_from_its_ground_inside_a_box() {
        let (picture, truth) = disc(96, [200.0, 60.0, 50.0], [60.0, 120.0, 190.0], 12.0);
        let (known, start) = boxed(96);
        let found = cut(&picture, &known, &start, 1).subject;
        // Only pixels on the rim, where the disc's edge crosses them.
        assert!(
            wrong(&found, &truth) < 60,
            "{} wrong",
            wrong(&found, &truth)
        );
    }

    #[test]
    fn grain_does_not_break_up_a_cut_between_colours_that_are_close() {
        // The sides differ by 36 levels at most and each pixel wanders by
        // 12, so that many a pixel looks more like the other side than its
        // own; the cut still follows the disc.
        let (picture, truth) = disc(96, [146.0, 140.0, 134.0], [110.0, 110.0, 110.0], 12.0);
        let (known, start) = boxed(96);
        let found = cut(&picture, &known, &start, 1).subject;
        let wrong = wrong(&found, &truth);
        assert!(wrong < 300, "{wrong} wrong of {}", truth.len());
    }

    #[test]
    fn what_is_known_is_kept_whatever_its_colour() {
        let (picture, _) = disc(64, [200.0, 60.0, 50.0], [60.0, 120.0, 190.0], 8.0);
        let (mut known, start) = boxed(64);
        // A patch of the ground marked subject, and the disc's middle marked
        // background.
        for y in 8..14 {
            for x in 8..14 {
                known[y * 64 + x] = Known::Subject;
            }
        }
        for y in 30..34 {
            for x in 30..34 {
                known[y * 64 + x] = Known::Background;
            }
        }
        let found = cut(&picture, &known, &start, 1).subject;
        for (index, &known) in known.iter().enumerate() {
            match known {
                Known::Subject => assert!(found[index]),
                Known::Background | Known::Clear => assert!(!found[index]),
                Known::Open => {}
            }
        }
    }

    #[test]
    fn with_nothing_to_learn_one_side_from_the_start_is_returned() {
        let (picture, _) = disc(32, [200.0, 60.0, 50.0], [60.0, 120.0, 190.0], 8.0);
        let known = vec![Known::Open; 32 * 32];
        let all = vec![true; 32 * 32];
        let divided = cut(&picture, &known, &all, 1);
        assert_eq!(divided.subject, all);
        assert!(divided.mixtures.is_none());
        let none = vec![false; 32 * 32];
        assert_eq!(cut(&picture, &known, &none, 1).subject, none);
    }

    #[test]
    fn the_cut_is_the_same_on_any_number_of_threads() {
        let (picture, _) = disc(300, [150.0, 120.0, 100.0], [100.0, 110.0, 130.0], 15.0);
        let (known, start) = boxed(300);
        let one = cut(&picture, &known, &start, 1);
        let many = cut(&picture, &known, &start, 6);
        assert_eq!(one.subject, many.subject);
        let mixtures = one.mixtures.unwrap();
        assert_eq!(
            recut(&picture, &known, &mixtures, 1),
            recut(&picture, &known, &mixtures, 6)
        );
    }

    #[test]
    fn a_band_is_cut_again_on_a_larger_picture_with_what_was_learned() {
        // Learned on a disc; applied to the same disc with only a band
        // round its rim open, and the band misplaced by three pixels.
        let (picture, truth) = disc(128, [200.0, 60.0, 50.0], [60.0, 120.0, 190.0], 10.0);
        let (known, start) = boxed(128);
        let mixtures = cut(&picture, &known, &start, 1).mixtures.unwrap();
        let band: Vec<Known> = (0..128 * 128)
            .map(|i| {
                let (dx, dy) = ((i % 128) as f64 - 60.5, (i / 128) as f64 - 63.5);
                let away = (dx * dx + dy * dy).sqrt() - 128.0 * 0.3;
                if away < -8.0 {
                    Known::Subject
                } else if away > 8.0 {
                    Known::Background
                } else {
                    Known::Open
                }
            })
            .collect();
        let found = recut(&picture, &band, &mixtures, 1);
        assert!(
            wrong(&found, &truth) < 80,
            "{} wrong",
            wrong(&found, &truth)
        );
    }
}
