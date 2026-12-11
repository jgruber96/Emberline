//! The subject of a photo separated from its background (brief section
//! 4.2), so that only the subject is engraved.
//!
//! [`isolate`] takes the picture, and optionally a box round the subject and
//! marks of what to keep and what to remove, and returns a mask: for every
//! pixel, how much of it is subject. [`crate::Source::with_mask`] takes the
//! mask, and what it leaves out is never burned.
//!
//! Nothing here was learned from other pictures: there is no model and
//! nothing to download. It is published methods, each written in this crate
//! from its paper:
//!
//! 1. **A first guess**, when no box is given (`guess.rs`): the border of the
//!    picture is taken for background and colours that keep together for
//!    subject, after Wei and others (2012), Zhu and others (2014), Perazzi
//!    and others (2012), Cheng and others (2011) and Otsu (1979).
//! 2. **The cut** (`cut.rs`): GrabCut, by Rother, Kolmogorov and Blake
//!    (2004). The colours of subject and background are each kept as a
//!    mixture, and the picture is divided so that every pixel's colour fits
//!    its side and the border between the sides runs where the picture
//!    changes; then the mixtures are learned again from the division, and
//!    so on by turns.
//! 3. **The division itself** (`maxflow.rs`): a minimum cut, by the
//!    algorithm of Boykov and Kolmogorov (2004).
//! 4. **The cut again, larger**: the border is cut once more at twice the
//!    size, in a band along where the small cut put it, after Lombaert, Sun,
//!    Grady and Xu (2005).
//! 5. **The edge** (`edge.rs`): the guided filter of He, Sun and Tang (2010),
//!    which makes the border soft where the picture's is, and keeps fine
//!    strands, such as hair, in part.
//!
//! Each of those files gives its paper in full and says what it takes from
//! it; the crate's README lists them all.
//!
//! # What to expect of it
//!
//! It tells subject from background by colour, and by where the picture
//! changes. So it does well where the two differ in colour or brightness,
//! at whatever is in the picture, and it has no idea what a person or a dog
//! is: where the subject and what is behind it are the same colour it puts
//! the edge where it is cheapest, and may be wrong. That is what the box
//! and the marks are for. A box is the surest help: everything outside it
//! is background. A mark is not open to question either, and the colours
//! under it teach the cut what its side looks like.
//!
//! Measured on pictures drawn with a known subject (`ember_fixtures::subject`,
//! and this module's tests):
//!
//! - **With no box**, a subject against a plain background is found whole.
//!   In front of a crowded background, or one of nearly its own colour, the
//!   guess finds part of it, or takes some of the background with it, or
//!   finds nothing; it does not return the surroundings in place of the
//!   subject. [`Found::guessed`] says that the box was a guess, and
//!   [`Found::is_empty`] that nothing was found.
//! - **With a box**, the subject is kept whole in all of them. In front of
//!   a crowded background something beside it of nearly its own colour may
//!   be let in with it.
//! - **With marks as well**, a stroke through what is wrong puts it right;
//!   the crowded pictures took between one stroke and six.
//!
//! Where the picture is already clear (an alpha below a half) there is no
//! subject, whatever the box and the marks say elsewhere, and the colours
//! the file holds there are not looked at.
//!
//! A box is a limit: nothing outside it is subject, so a box drawn through
//! the subject cuts it off there. One case of that is common enough to be
//! met here. A subject that runs off the bottom of the picture, as the
//! shoulders of a portrait do, is boxed nearly to the bottom, and the
//! sliver of it left below the box would be taken for what the background
//! looks like. Below a box that stops within a twentieth of the picture's
//! height of its bottom, nothing is learnt (`below_the_box`).
//!
//! # Sizes
//!
//! The cut is made on the picture reduced to [`CUT_PX`] on its longer side,
//! and the edge is refined at [`MASK_PX`], which is the size of the mask.
//! That is enough: engraved 200 mm wide at 125 lines to the centimetre, a
//! pixel of the mask is two and a half lines of the laser, and the mask is
//! stretched smoothly over the picture.
//!
//! The same picture and hints give the same mask on every platform and on
//! any number of threads.

mod area;
mod cut;
mod edge;
mod guess;
mod maxflow;
mod mixture;
mod small;

use ember_core::error::{Error, Result};
use ember_core::raster::{GrayImage, LinearImage, Picture, Raster};

use self::area::Pieces;
use self::cut::Known;
use self::guess::Frame;
use crate::threads;

/// The longer side of the picture the subject is cut from, in pixels.
pub const CUT_PX: u32 = 512;

/// The longer side of the mask, in pixels. A smaller picture has a mask of
/// its own size.
pub const MASK_PX: u32 = 1024;

/// A piece of subject apart from the rest is kept if it is at least this
/// share of the largest piece; smaller, it is a fleck of background that
/// happens to be the subject's colour.
const FLECK: f64 = 0.03;

/// How far from the border of the small cut the larger picture is cut
/// again, in pixels of the small one, to either side.
const BAND: usize = 6;

/// A hole in the subject is filled if it is smaller than this share of the
/// largest piece: the gap between an arm and a body is a hole to keep, and
/// a fleck of the background's colour on a shirt is not.
const PINHOLE: f64 = 0.002;

/// A box round the subject, in fractions of the picture's width and
/// height, from its top left corner. It may reach past the picture; the
/// part inside counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width.
    pub width: f64,
    /// The height.
    pub height: f64,
}

impl Region {
    /// The whole picture.
    pub const WHOLE: Region = Region {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    /// Checks that the box is one: its numbers finite, its sides above
    /// zero, and some of it inside the picture.
    pub fn check(&self) -> Result<()> {
        let invalid = |message: &str| Err(Error::invalid("subject", "region", message));
        if ![self.x, self.y, self.width, self.height]
            .iter()
            .all(|value| value.is_finite())
        {
            return invalid("the box round the subject must be four finite numbers");
        }
        if self.width <= 0.0 || self.height <= 0.0 {
            return invalid("the box round the subject must have a width and a height above zero");
        }
        if self.x >= 1.0
            || self.y >= 1.0
            || self.x + self.width <= 0.0
            || self.y + self.height <= 0.0
        {
            return invalid("the box round the subject lies outside the picture");
        }
        Ok(())
    }

    /// The pixels of the box in a picture of `width` by `height`: every
    /// pixel the box touches.
    ///
    /// An edge that lies on a pixel's edge to within [`ON_AN_EDGE`] of a
    /// pixel is taken to lie on it. A box that was found is reported in
    /// fractions of the picture ([`Region::of`]) and may be handed back to
    /// look again, after a stroke of the brush; without this the rounding
    /// of those fractions could move an edge out by a pixel each time.
    fn frame(&self, width: usize, height: usize) -> Frame {
        let side = |from: f64, length: f64, pixels: usize| {
            let first = ((from.clamp(0.0, 1.0) * pixels as f64 + ON_AN_EDGE).floor() as usize)
                .min(pixels - 1);
            let end =
                ((from + length).clamp(0.0, 1.0) * pixels as f64 - ON_AN_EDGE).ceil() as usize;
            (first, end.clamp(first + 1, pixels))
        };
        let (left, right) = side(self.x, self.width, width);
        let (top, bottom) = side(self.y, self.height, height);
        Frame {
            left,
            top,
            right,
            bottom,
        }
    }

    fn of(frame: &Frame, width: usize, height: usize) -> Self {
        Region {
            x: frame.left as f64 / width as f64,
            y: frame.top as f64 / height as f64,
            width: (frame.right - frame.left) as f64 / width as f64,
            height: (frame.bottom - frame.top) as f64 / height as f64,
        }
    }
}

/// How near a pixel's edge, in pixels, an edge of a box counts as on it.
const ON_AN_EDGE: f64 = 1e-6;

/// How near the bottom of the picture the bottom of a box that was given
/// may lie for what is below it to be left out of what the background is
/// learnt from, as a share of the picture's height.
const NEAR_THE_BOTTOM: f64 = 0.05;

/// Whether pixel `(x, y)` is in the sliver below `frame`, a box that was
/// given, where that box stops within [`NEAR_THE_BOTTOM`] of the bottom of a
/// picture `height` tall.
///
/// A subject often runs off the bottom of a photograph, as the shoulders
/// of a portrait do, and a box drawn round it by hand is rarely drawn all
/// the way down. The sliver left below the box is then subject. Everything
/// outside the box is background, and what the background looks like is
/// learnt from it; learnt from that sliver, it is that the subject's
/// colours are the background's. A box that stopped a fiftieth of the
/// picture short of its bottom lost a portrait its whole jacket that way.
///
/// So the sliver stays outside the subject, as the person drew it, and
/// teaches nothing. Where it was background after all, the floor a figure
/// stands on, the same floor to the left and right of the box still says
/// so.
///
/// Only the bottom is treated so, for the reason the first guess leaves the
/// bottom out of what it takes for surroundings (`guess.rs`): it is where
/// subjects leave the picture. This is a choice made here, not part of
/// GrabCut. (Moving the box down to the picture's edge instead, and its
/// other sides out likewise, was tried: the strips it gave up are most of
/// what the cut is told of the background, and the scored scenes were all
/// the worse for it.)
fn below_the_box(frame: &Frame, x: usize, y: usize, height: usize) -> bool {
    let near = (height as f64 * NEAR_THE_BOTTOM).floor() as usize;
    frame.bottom < height
        && height - frame.bottom <= near
        && y >= frame.bottom
        && (frame.left..frame.right).contains(&x)
}

/// What a person has marked a place as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    /// Nothing.
    #[default]
    None,
    /// Subject: keep it.
    Keep,
    /// Background: remove it.
    Remove,
}

/// What is known of the subject before it is looked for.
#[derive(Debug, Clone, Copy, Default)]
pub struct Hints<'a> {
    /// A box the subject lies inside. Everything outside it is background.
    /// `None` leaves the box to be guessed.
    pub region: Option<Region>,
    /// Places marked by hand, as a raster of any size laid over the whole
    /// picture. A place marked to keep outside the box makes the box larger.
    pub marks: Option<&'a Raster<Mark>>,
}

/// A subject, found.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// How much of each pixel is subject: 255 all of it, 0 none. It is the
    /// picture's shape, at most [`MASK_PX`] on its longer side, and is laid
    /// over the whole picture.
    pub mask: GrayImage,
    /// The box the subject was looked for in.
    pub region: Region,
    /// Whether the box was guessed, rather than given.
    pub guessed: bool,
    /// How much of the picture is subject, from 0 to 1.
    pub share: f64,
}

impl Found {
    /// Whether no subject was found at all.
    pub fn is_empty(&self) -> bool {
        self.share == 0.0
    }

    /// The mask as [`crate::Source::with_mask`] takes it: 1 subject, 0
    /// background.
    pub fn coverage(&self) -> LinearImage {
        coverage(&self.mask)
    }
}

/// A mask of the kind [`Found`] holds, as [`crate::Source::with_mask`]
/// takes it: 1 where it is 255, 0 where it is 0.
pub fn coverage(mask: &GrayImage) -> LinearImage {
    mask.map(|&value| f32::from(value) / 255.0)
}

/// Finds the subject of `picture`: a person, a pet or an object, apart from
/// what is behind it.
///
/// With a box in `hints`, the subject is looked for inside it; without, the
/// box is guessed. Marks are kept as they were made. The module's
/// documentation says how it is done and what to expect.
///
/// # Errors
///
/// [`Error::Invalid`] for a box that is not one ([`Region::check`]).
pub fn isolate(picture: &Picture, hints: &Hints<'_>) -> Result<Found> {
    isolate_on(picture, hints, threads::available())
}

/// The mark laid over pixel `(x, y)` of a picture `width` by `height`.
fn mark_at(marks: Option<&Raster<Mark>>, x: usize, y: usize, width: usize, height: usize) -> Mark {
    let Some(marks) = marks else {
        return Mark::None;
    };
    let across = (2 * x as u64 + 1) * u64::from(marks.width()) / (2 * width as u64);
    let down = (2 * y as u64 + 1) * u64::from(marks.height()) / (2 * height as u64);
    marks
        .get(across as u32, down as u32)
        .copied()
        .unwrap_or_default()
}

/// [`isolate`] on a given number of threads.
fn isolate_on(picture: &Picture, hints: &Hints<'_>, threads: usize) -> Result<Found> {
    if let Some(region) = &hints.region {
        region.check()?;
    }
    let small = small::reduce(picture, CUT_PX, threads);
    let (width, height) = (small.width, small.height);
    let pixels = width * height;
    let marks: Vec<Mark> = (0..pixels)
        .map(|i| mark_at(hints.marks, i % width, i / width, width, height))
        .collect();
    let clear = |i: usize| small.alpha.as_ref().is_some_and(|alpha| alpha[i] < 0.5);
    let whole = Frame {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };

    // The box, and a first division inside it. A box that is the whole
    // picture says nothing, unless a mark says what background looks like.
    let told_background = marks.contains(&Mark::Remove);
    let given = hints
        .region
        .map(|region| region.frame(width, height))
        .filter(|frame| *frame != whole || told_background);
    let (mut frame, mut start, guessed) = match given {
        Some(frame) => (frame, vec![true; pixels], false),
        None => match guess::guess(&small) {
            Some(guess) => (guess.frame, guess.subject, true),
            // Nothing stands out. A box is still needed for whatever was
            // marked by hand; with no marks either, nothing is found.
            None => (whole, vec![false; pixels], true),
        },
    };
    // What was marked to keep is subject wherever it is, so the box is made
    // to hold it, with room round it for the subject to continue.
    let room = (width.div_ceil(16), height.div_ceil(16));
    for i in (0..pixels).filter(|&i| marks[i] == Mark::Keep) {
        let (x, y) = (i % width, i / width);
        let here = Frame {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        };
        if !frame.holds(x, y) {
            frame = frame.with(&here.grown(room, width, height));
        }
    }
    let known: Vec<Known> = (0..pixels)
        .map(|i| match marks[i] {
            // Where the picture is clear there is nothing to keep, and
            // nothing to learn the look of either side from.
            _ if clear(i) => Known::Clear,
            Mark::Keep => Known::Subject,
            Mark::Remove => Known::Background,
            // Nor is anything learnt from the sliver below a box drawn
            // nearly to the bottom of the picture.
            Mark::None if !guessed && below_the_box(&frame, i % width, i / width, height) => {
                Known::Clear
            }
            Mark::None if !frame.holds(i % width, i / width) => Known::Background,
            Mark::None => Known::Open,
        })
        .collect();
    for (i, start) in start.iter_mut().enumerate() {
        *start &= frame.holds(i % width, i / width);
    }

    let divided = cut::cut(&small, &known, &start, threads);
    let mut subject = tidied(divided.subject, &known, width);
    // A guess can go wrong from the start, and the cut then finds the
    // background. Better nothing than that; a box will find the subject.
    let unaided = guessed && !marks.iter().any(|&mark| mark != Mark::None);
    if unaided && guess::is_surroundings(&subject, width) {
        subject.fill(false);
    }

    // The same at the size of the mask: the border cut again where the
    // small picture could have misplaced it, and then made soft.
    let (mask_w, mask_h) = small::fitted(picture.size(), MASK_PX);
    let fine = if (mask_w, mask_h) == (width, height) {
        small
    } else {
        let fine = small::reduce(picture, MASK_PX, threads);
        if let Some(mixtures) = &divided.mixtures {
            let known = banded(&subject, &known, (width, height), (mask_w, mask_h));
            subject = cut::recut(&fine, &known, mixtures, threads);
            subject = tidied(subject, &known, mask_w);
        } else {
            subject = banded(&subject, &known, (width, height), (mask_w, mask_h))
                .iter()
                .map(|&known| known == Known::Subject)
                .collect();
        }
        fine
    };
    let mut soft = if subject.iter().any(|&is| is) {
        let hard: Vec<f32> = subject.iter().map(|&is| f32::from(u8::from(is))).collect();
        edge::refine(&fine, &hard)
    } else {
        vec![0.0; mask_w * mask_h]
    };
    for (i, value) in soft.iter_mut().enumerate() {
        match mark_at(hints.marks, i % mask_w, i / mask_w, mask_w, mask_h) {
            Mark::Keep => *value = 1.0,
            Mark::Remove => *value = 0.0,
            Mark::None => {}
        }
        // The soft edge does not reach into what is clear.
        if fine.alpha.as_ref().is_some_and(|alpha| alpha[i] < 0.5) {
            *value = 0.0;
        }
    }
    let share = soft.iter().map(|&v| f64::from(v)).sum::<f64>() / soft.len() as f64;
    let mask = GrayImage::from_vec(
        mask_w as u32,
        mask_h as u32,
        soft.iter().map(|&v| (v * 255.0).round() as u8).collect(),
    )?;
    Ok(Found {
        mask,
        region: Region::of(&frame, width, height),
        guessed,
        share,
    })
}

/// The cut tidied: flecks of subject apart from the rest are dropped, and
/// pinholes in the subject are filled. Nothing that is known is changed.
fn tidied(mut subject: Vec<bool>, known: &[Known], width: usize) -> Vec<bool> {
    if width == 0 {
        return subject;
    }
    let height = subject.len() / width;
    let pieces = Pieces::of(&subject, width);
    let largest = pieces.largest();
    let mut marked = vec![false; pieces.sizes.len()];
    for (i, &piece) in pieces.piece.iter().enumerate() {
        if known[i] == Known::Subject {
            marked[piece as usize] = true;
        }
    }
    for (i, &piece) in pieces.piece.iter().enumerate() {
        let size = pieces.sizes[piece as usize] as f64;
        if piece != 0 && !marked[piece as usize] && size < FLECK * largest as f64 {
            subject[i] = false;
        }
    }

    let background: Vec<bool> = subject.iter().map(|&is| !is).collect();
    let holes = Pieces::of(&background, width);
    // A piece of background is no hole if it reaches the picture's edge, or
    // holds anything known to be background.
    let mut open = vec![false; holes.sizes.len()];
    for (i, &piece) in holes.piece.iter().enumerate() {
        let (x, y) = (i % width, i / width);
        let edge = x == 0 || y == 0 || x == width - 1 || y == height - 1;
        if edge || matches!(known[i], Known::Background | Known::Clear) {
            open[piece as usize] = true;
        }
    }
    for (i, &piece) in holes.piece.iter().enumerate() {
        let size = holes.sizes[piece as usize] as f64;
        if piece != 0 && !open[piece as usize] && size < PINHOLE * largest as f64 {
            subject[i] = true;
        }
    }
    subject
}

/// What is known of a larger picture from the division of a smaller one:
/// each pixel is what the pixel of the smaller picture it lies in was
/// found to be, except in a band along the border between subject and
/// background, [`BAND`] pixels of the smaller picture to either side, which
/// is open again. What was known of the smaller picture beforehand is
/// known of the larger one too, band or not.
fn banded(
    subject: &[bool],
    known: &[Known],
    from: (usize, usize),
    to: (usize, usize),
) -> Vec<Known> {
    // Near the border: not every pixel round about is of one kind.
    let plane: Vec<f32> = subject.iter().map(|&is| f32::from(u8::from(is))).collect();
    let share = area::box_mean(&plane, from.0, BAND, &mut Vec::new());
    let columns: Vec<usize> = (0..to.0).map(|x| x * from.0 / to.0).collect();
    let mut large = Vec::with_capacity(to.0 * to.1);
    for y in 0..to.1 {
        let row = (y * from.1 / to.1) * from.0;
        for &column in &columns {
            let at = row + column;
            large.push(match known[at] {
                Known::Open if share[at] > 0.0 && share[at] < 1.0 => Known::Open,
                Known::Open if subject[at] => Known::Subject,
                Known::Open => Known::Background,
                known => known,
            });
        }
    }
    large
}

#[cfg(test)]
mod tests;
