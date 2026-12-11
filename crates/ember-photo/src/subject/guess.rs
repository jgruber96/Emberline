//! A first guess at the subject, when nobody has said where it is.
//!
//! GrabCut starts from a box drawn round the subject. Without one, the box
//! has to be guessed, and the guess is made from what holds of most
//! pictures of a person, a pet or an object:
//!
//! - **the border of the picture is mostly background** (Wei, Wen, Zhu and
//!   Sun, "Geodesic Saliency Using Background Priors", European Conference
//!   on Computer Vision, 2012). A colour found at the border as often as
//!   anywhere else is background; one found there less than its share may
//!   be subject, even if the subject touches the border somewhere (the
//!   measure of a region's share of the border against its size is that of
//!   Zhu, Liang, Wei and Sun, "Saliency Optimization from Robust Background
//!   Detection", Conference on Computer Vision and Pattern Recognition,
//!   2014). The border meant here is the top and the two sides. The bottom
//!   is left out, which is this module's own choice and from none of the
//!   papers: a picture's bottom edge is where a subject is cut off, a
//!   person at the chest, a pet lying down, a thing standing on a table,
//!   and a picture arrives here the right way up;
//! - **the subject's colours lie together, and the background's are spread
//!   about** (the "distribution" measure of Perazzi, Krähenbühl, Pritch and
//!   Hornung, "Saliency Filters: Contrast Based Filtering for Salient Region
//!   Detection", Conference on Computer Vision and Pattern Recognition,
//!   2012);
//! - **the subject is nearer the middle than the corners.**
//!
//! Those papers measure regions of the picture. Here the measures are taken
//! of colours instead, as Cheng, Zhang, Mitra, Huang and Hu take their
//! contrast of a reduced set of colours ("Global Contrast Based Salient
//! Region Detection", Conference on Computer Vision and Pattern
//! Recognition, 2011): the picture's colours are divided into a few groups
//! ([`super::mixture::divide`]), each group is scored, the groups are parted
//! into likely subject and likely background where the scores divide best
//! (Otsu, "A Threshold Selection Method from Gray-Level Histograms", IEEE
//! Transactions on Systems, Man, and Cybernetics, 1979), and the largest
//! patch of likely subject is the guess.
//!
//! It is a guess. It gives GrabCut a box and a first division to improve
//! on, and the person a result to correct.

use super::area::{Pieces, box_mean};
use super::mixture::divide;
use super::small::Small;

/// How many groups the picture's colours are divided into.
const GROUPS: usize = 16;

/// The border of the picture, as a share of its shorter side.
const BORDER: f64 = 0.04;

/// A patch of likely subject counts with the largest if it is at least this
/// share of it.
const WITH_THE_LARGEST: f64 = 0.25;

/// The room left round the guess, as a share of each side of the picture.
const ROOM: f64 = 0.06;

/// The least and the most of the picture a guess may take: less is a
/// speck, and more is no subject but the whole picture.
const LEAST: f64 = 0.004;
const MOST: f64 = 0.85;

/// The most of the picture's border, bottom left out, that a subject may
/// lie along: more, and what was found is the background.
const MOST_OF_BORDER: f64 = 0.3;

/// How wide the border of a picture `width` by `height` is, in pixels.
fn border_of(width: usize, height: usize) -> usize {
    ((width.min(height) as f64 * BORDER).round() as usize).max(1)
}

/// Whether `subject` lies along so much of the picture's border, the bottom
/// left out, that it cannot be a subject: it is what the subject stands in
/// front of.
pub(crate) fn is_surroundings(subject: &[bool], width: usize) -> bool {
    let height = subject.len() / width.max(1);
    let border = border_of(width, height);
    let (mut along, mut all) = (0usize, 0usize);
    for y in 0..height {
        for x in 0..width {
            if x < border || y < border || x >= width - border.min(width) {
                all += 1;
                along += usize::from(subject[y * width + x]);
            }
        }
    }
    along as f64 > MOST_OF_BORDER * all as f64
}

/// A box of pixels: `left..right` across and `top..bottom` down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) left: usize,
    pub(crate) top: usize,
    pub(crate) right: usize,
    pub(crate) bottom: usize,
}

impl Frame {
    pub(crate) fn holds(&self, x: usize, y: usize) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// The smallest box that holds this one and `other`.
    pub(crate) fn with(&self, other: &Frame) -> Frame {
        Frame {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// The box grown by `by` pixels each way, within a picture of `width`
    /// by `height`.
    pub(crate) fn grown(&self, by: (usize, usize), width: usize, height: usize) -> Frame {
        Frame {
            left: self.left.saturating_sub(by.0),
            top: self.top.saturating_sub(by.1),
            right: (self.right + by.0).min(width),
            bottom: (self.bottom + by.1).min(height),
        }
    }
}

/// A guess at the subject.
#[derive(Debug, Clone)]
pub(crate) struct Guess {
    /// The box to look for the subject in.
    pub(crate) frame: Frame,
    /// Which pixels are likely subject.
    pub(crate) subject: Vec<bool>,
}

/// What is measured of one group of colours.
#[derive(Debug, Clone, Copy, Default)]
struct Measured {
    count: f64,
    at_border: f64,
    /// Sums of the pixels' places, each side of the picture counted from 0
    /// to 1, and of their squares.
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
}

/// How likely a group is to be subject, from 0 to 1. `border_share` is the
/// share of the whole picture that is border.
fn score(group: &Measured, border_share: f64) -> f64 {
    if group.count == 0.0 {
        return 0.0;
    }
    // Found at the border as often as anywhere: background.
    let border = (group.at_border / group.count / border_share).min(1.0);
    let (mx, my) = (group.x / group.count, group.y / group.count);
    // A colour spread evenly over the picture varies by a twelfth each way.
    let varies = (group.xx / group.count - mx * mx) + (group.yy / group.count - my * my);
    let spread = (varies * 6.0).clamp(0.0, 1.0);
    // 0 in the middle of the picture, 1 in a corner.
    let off_centre = (((mx - 0.5) * (mx - 0.5) + (my - 0.5) * (my - 0.5)) * 2.0).sqrt();
    (1.0 - border) * (1.0 - 0.5 * spread) * (1.0 - 0.5 * off_centre.min(1.0))
}

/// The score that parts the groups best into two: the one for which the
/// two sides, each taken as a whole, differ most (Otsu's criterion). `None`
/// if the groups all score alike.
fn parting(groups: &[(f64, f64)]) -> Option<f64> {
    let mut sorted: Vec<(f64, f64)> = groups.iter().copied().filter(|g| g.1 > 0.0).collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all: f64 = sorted.iter().map(|g| g.1).sum();
    let weighed: f64 = sorted.iter().map(|g| g.0 * g.1).sum();
    let mut best: Option<(f64, f64)> = None;
    let (mut below, mut below_weighed) = (0.0, 0.0);
    for pair in sorted.windows(2) {
        below += pair[0].1;
        below_weighed += pair[0].0 * pair[0].1;
        let above = all - below;
        let apart = below_weighed / below - (weighed - below_weighed) / above;
        let between = below * above * apart * apart;
        if pair[1].0 > pair[0].0 && best.is_none_or(|(_, most)| between > most) {
            best = Some(((pair[0].0 + pair[1].0) / 2.0, between));
        }
    }
    // Scores within a twentieth of each other, all in all, part nothing.
    best.filter(|&(_, between)| between / (all * all) > 0.0025 * 0.25)
        .map(|(level, _)| level)
}

/// Guesses where the subject of `picture` is. `None` if nothing in it
/// stands out from the rest.
pub(crate) fn guess(picture: &Small) -> Option<Guess> {
    let (width, height) = (picture.width, picture.height);
    if width < 8 || height < 8 {
        return None;
    }
    let groups = divide(&picture.colours, GROUPS);
    let border = border_of(width, height);
    // The bottom is left out: see the module's notes.
    let at_border = |x: usize, y: usize| x < border || y < border || x >= width - border;
    let mut measured = [Measured::default(); GROUPS];
    let mut border_pixels = 0.0;
    for y in 0..height {
        for x in 0..width {
            let group = &mut measured[usize::from(groups[y * width + x])];
            let (fx, fy) = (
                (x as f64 + 0.5) / width as f64,
                (y as f64 + 0.5) / height as f64,
            );
            group.count += 1.0;
            group.x += fx;
            group.y += fy;
            group.xx += fx * fx;
            group.yy += fy * fy;
            if at_border(x, y) {
                group.at_border += 1.0;
                border_pixels += 1.0;
            }
        }
    }
    let pixels = (width * height) as f64;
    let scores: Vec<f64> = measured
        .iter()
        .map(|group| score(group, border_pixels / pixels))
        .collect();
    let scored: Vec<(f64, f64)> = scores
        .iter()
        .zip(&measured)
        .map(|(&score, group)| (score, group.count))
        .collect();
    let level = parting(&scored)?;

    // Likely subject, with specks and threads of it smoothed away: a pixel
    // counts if most of the pixels round it do.
    let likely: Vec<f32> = groups
        .iter()
        .map(|&group| {
            if scores[usize::from(group)] > level {
                1.0
            } else {
                0.0
            }
        })
        .collect();
    let round = (width.min(height) / 40).max(1);
    let smooth = box_mean(&likely, width, round, &mut Vec::new());
    let likely: Vec<bool> = smooth.iter().map(|&share| share > 0.5).collect();

    let pieces = Pieces::of(&likely, width);
    let largest = pieces.largest();
    let counts = |piece: u32| {
        piece != 0 && pieces.sizes[piece as usize] as f64 >= WITH_THE_LARGEST * largest as f64
    };
    let subject: Vec<bool> = pieces.piece.iter().map(|&piece| counts(piece)).collect();
    let taken = subject.iter().filter(|&&is| is).count() as f64;
    if taken < LEAST * pixels || taken > MOST * pixels || is_surroundings(&subject, width) {
        return None;
    }
    let mut frame = Frame {
        left: width,
        top: height,
        right: 0,
        bottom: 0,
    };
    for (index, _) in subject.iter().enumerate().filter(|&(_, &is)| is) {
        let (x, y) = (index % width, index / width);
        frame = frame.with(&Frame {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        });
    }
    let room = (
        (width as f64 * ROOM).ceil() as usize,
        (height as f64 * ROOM).ceil() as usize,
    );
    let frame = frame.grown(room, width, height);
    // A box that is nearly the whole picture says nothing.
    let boxed = ((frame.right - frame.left) * (frame.bottom - frame.top)) as f64;
    if boxed > MOST * pixels {
        return None;
    }
    Some(Guess { frame, subject })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ember_fixtures::rng::Rng;

    /// A picture of `size` pixels square: a ground of two colours in
    /// stripes, and a disc of a third at `(cx, cy)`, in shares of the side.
    fn disc_on_stripes(size: usize, cx: f64, cy: f64, radius: f64) -> Small {
        let mut rng = Rng::new(2);
        let colours = (0..size * size)
            .map(|i| {
                let (x, y) = (
                    (i % size) as f64 / size as f64,
                    (i / size) as f64 / size as f64,
                );
                let away = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt();
                let base = if away < radius {
                    [190.0, 70.0, 60.0]
                } else if (i % size / 12).is_multiple_of(2) {
                    [70.0, 110.0, 150.0]
                } else {
                    [120.0, 150.0, 110.0]
                };
                base.map(|level: f64| (level + 6.0 * rng.normal()) as f32)
            })
            .collect();
        Small {
            width: size,
            height: size,
            colours,
            alpha: None,
        }
    }

    #[test]
    fn a_disc_on_a_striped_ground_is_guessed_with_room_round_it() {
        let picture = disc_on_stripes(120, 0.45, 0.55, 0.2);
        let guess = guess(&picture).expect("the disc stands out");
        // The disc spans 30..78 across and 42..90 down.
        let frame = guess.frame;
        assert!(frame.left <= 30 && frame.left >= 14, "{frame:?}");
        assert!(frame.right >= 78 && frame.right <= 94, "{frame:?}");
        assert!(frame.top <= 42 && frame.top >= 26, "{frame:?}");
        assert!(frame.bottom >= 90 && frame.bottom <= 106, "{frame:?}");
        assert!(guess.subject[66 * 120 + 54]);
        assert!(!guess.subject[5 * 120 + 5]);
    }

    #[test]
    fn a_subject_that_touches_the_border_is_still_guessed() {
        // A disc sunk a third into the bottom edge, as a portrait is.
        let picture = disc_on_stripes(120, 0.5, 0.9, 0.3);
        let guess = guess(&picture).expect("the disc stands out");
        assert_eq!(guess.frame.bottom, 120);
        assert!(guess.frame.top <= 72, "{:?}", guess.frame);
        assert!(guess.subject[100 * 120 + 60]);
    }

    #[test]
    fn a_picture_of_nothing_in_particular_gives_no_guess() {
        // Stripes alone, and one flat colour.
        let stripes = disc_on_stripes(120, 0.5, 0.5, 0.0);
        assert!(guess(&stripes).is_none());
        let flat = Small {
            width: 64,
            height: 64,
            colours: vec![[128.0; 3]; 64 * 64],
            alpha: None,
        };
        assert!(guess(&flat).is_none());
        let tiny = Small {
            width: 4,
            height: 4,
            colours: vec![[128.0; 3]; 16],
            alpha: None,
        };
        assert!(guess(&tiny).is_none());
    }

    #[test]
    fn scores_are_parted_where_they_divide_best() {
        // Two clumps of scores: the parting lies between them.
        let level = parting(&[(0.05, 400.0), (0.1, 300.0), (0.7, 100.0), (0.8, 150.0)]).unwrap();
        assert!((0.1..0.7).contains(&level), "{level}");
        // Scores all alike part nothing, and nor does a single group.
        assert!(parting(&[(0.5, 10.0), (0.5, 20.0), (0.51, 5.0)]).is_none());
        assert!(parting(&[(0.5, 10.0)]).is_none());
        assert!(parting(&[]).is_none());
    }

    #[test]
    fn a_frame_grows_within_the_picture_and_joins_another() {
        let frame = Frame {
            left: 2,
            top: 10,
            right: 20,
            bottom: 30,
        };
        assert!(frame.holds(2, 10) && !frame.holds(20, 10) && !frame.holds(2, 30));
        let grown = frame.grown((5, 5), 22, 100);
        assert_eq!(
            (grown.left, grown.top, grown.right, grown.bottom),
            (0, 5, 22, 35)
        );
        let other = Frame {
            left: 15,
            top: 0,
            right: 40,
            bottom: 12,
        };
        let both = frame.with(&other);
        assert_eq!(
            (both.left, both.top, both.right, both.bottom),
            (2, 0, 40, 30)
        );
    }
}
