//! The warp tried on a picture: the checkerboard fixture, which is there
//! "for checking warps".
//!
//! A warp is used two ways. Vector artwork goes from the design to the
//! output through `output_point`; a raster is made by asking `design_point`
//! where each output pixel comes from. These tests draw the same board both
//! ways and ask that the two pictures agree, and then take the warped
//! picture back through the warp and ask for the board again: brief section
//! 7's "forward warp followed by inverse warp returns the original within a
//! tenth of a pixel", on pixels.
//!
//! Where a picture is, is measured by where its edges are: along a row of
//! pixels, the place at which the ink passes half. A board moved by a
//! fraction of a pixel has every edge moved by that fraction. The edges are
//! softened first, evenly to both sides, which leaves them where they were
//! and lets them be found far more finely than a pixel: the edge of a crisp
//! square, resampled, can only be told to the nearest tenth or so.
//!
//! The resampling here is a plain one written for the test. The real one is
//! `ember-photo`'s.

use ember_core::geometry::Size;
use ember_core::units::Mm;
use ember_core::vector::{Point, VectorArt};
use ember_core::warp::Warp;
use ember_fixtures::catalog::{self, PIXELS_PER_MM};
use ember_fixtures::render::{Plane, RasterizeOptions, rasterize};
use ember_geom::vector::{WarpOptions, warp_art};
use ember_geom::{RotaryWarp, Turn, WarpParts};

/// A taper for a design the size of the board, 32 mm square, strong enough
/// to show: the bottom row is drawn a quarter wider than the top one, the
/// length along the object is shortened, and the whole is turned. The
/// output comes to 36 by 30.4 mm, a whole number of the fixtures' pixels, so
/// that no part of a pixel is cut off at its edge.
fn warp(turn: Turn) -> RotaryWarp {
    RotaryWarp::new(WarpParts {
        design: Size::new(32.0, 32.0),
        top_radius: Mm::new(30.0),
        bottom_radius: Mm::new(24.0),
        reference_radius: Mm::new(27.0),
        along_scale: 0.95,
        turn,
    })
    .unwrap()
}

/// How much of the pixel at `(x, y)` of `plane` is inked, with the pixels
/// between which the point lies blended, and nothing outside the plane.
fn sample(plane: &Plane, x: f64, y: f64) -> f64 {
    // The centre of pixel (0, 0) is at (0.5, 0.5).
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |column: f64, row: f64| -> f64 {
        if column < 0.0 || row < 0.0 {
            return 0.0;
        }
        plane.get(column as u32, row as u32).copied().unwrap_or(0.0)
    };
    let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1.0, y0) * tx;
    let bottom = at(x0, y0 + 1.0) * (1.0 - tx) + at(x0 + 1.0, y0 + 1.0) * tx;
    top * (1.0 - ty) + bottom * ty
}

/// A plane of `width` by `height` pixels in which each pixel is whatever
/// `ink` says of the point at its centre, in millimetres.
fn plane_from(width: u32, height: u32, mut ink: impl FnMut(Point) -> f64) -> Plane {
    Plane::from_fn(width, height, |x, y| {
        ink(Point::new(
            (f64::from(x) + 0.5) / PIXELS_PER_MM,
            (f64::from(y) + 0.5) / PIXELS_PER_MM,
        ))
    })
    .unwrap()
}

/// The middle of a plane: all but a border `margin` pixels wide. A picture
/// resampled twice loses a little ink at its very edge, where there is
/// nothing beyond to blend with; that is the resampler's doing, not the
/// warp's, and is left out of what is measured.
fn middle(plane: &Plane, margin: u32) -> Plane {
    Plane::from_fn(
        plane.width() - 2 * margin,
        plane.height() - 2 * margin,
        |x, y| plane[(x + margin, y + margin)],
    )
    .unwrap()
}

/// `plane` softened: each pixel becomes the mean of the five across it and
/// then of the five down it, twice over. Every edge becomes a ramp some
/// eight pixels wide, centred where the edge was.
fn soften(plane: &Plane) -> Plane {
    let (width, height) = (plane.width(), plane.height());
    let mut current = plane.clone();
    for _ in 0..2 {
        // Past the border the picture is taken to carry on as it ends.
        let across = Plane::from_fn(width, height, |x, y| {
            let sum: f64 = (-2i64..=2)
                .map(|step| {
                    let column = (i64::from(x) + step).clamp(0, i64::from(width) - 1);
                    current[(column as u32, y)]
                })
                .sum();
            sum / 5.0
        })
        .unwrap();
        current = Plane::from_fn(width, height, |x, y| {
            let sum: f64 = (-2i64..=2)
                .map(|step| {
                    let line = (i64::from(y) + step).clamp(0, i64::from(height) - 1);
                    across[(x, line as u32)]
                })
                .sum();
            sum / 5.0
        })
        .unwrap();
    }
    current
}

/// The mean difference between two planes of one size, pixel by pixel.
fn mean_difference(a: &Plane, b: &Plane) -> f64 {
    assert_eq!(a.size(), b.size());
    let total: f64 = a
        .as_slice()
        .iter()
        .zip(b.as_slice())
        .map(|(a, b)| (a - b).abs())
        .sum();
    total / a.as_slice().len() as f64
}

/// Where the edges are along a run of ink values: every place at which the
/// ink passes half, in pixels from the start of the run, found between the
/// centres of the two pixels it lies between.
fn edges(values: &[f64]) -> Vec<f64> {
    let mut found = Vec::new();
    for (index, pair) in values.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if (a < 0.5) != (b < 0.5) {
            found.push(index as f64 + 0.5 + (0.5 - a) / (b - a));
        }
    }
    found
}

fn row(plane: &Plane, y: u32) -> Vec<f64> {
    plane.row(y).to_vec()
}

fn column(plane: &Plane, x: u32) -> Vec<f64> {
    (0..plane.height()).map(|y| plane[(x, y)]).collect()
}

/// The furthest any edge of `a` is from the matching edge of `b`. The two
/// runs must have the same edges, one for one.
fn furthest_edge(a: &[f64], b: &[f64], what: &str) -> f64 {
    let (a, b) = (edges(a), edges(b));
    assert_eq!(a.len(), b.len(), "{what}: {a:?} against {b:?}");
    assert!(!a.is_empty(), "{what}: no edges to compare");
    a.iter()
        .zip(&b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
}

/// The board as the fixture drew it: its exact artwork, and its picture as
/// ink from 0 to 1.
fn board() -> (VectorArt, Plane) {
    let fixture = catalog::build("shapes/checkerboard").unwrap();
    let art = fixture.truth.art.clone().unwrap();
    let gray = fixture.pixels.as_gray().unwrap();
    let ink = gray.map(|&value| 1.0 - f64::from(value) / 255.0);
    assert_eq!((ink.width(), ink.height()), (320, 320));
    assert_eq!(art.size_mm, Size::new(32.0, 32.0));
    (art, ink)
}

fn draw(art: &VectorArt) -> Plane {
    rasterize(
        art,
        RasterizeOptions {
            pixels_per_mm: PIXELS_PER_MM,
            stroke_width_mm: 0.1,
        },
    )
    .unwrap()
}

/// The board's picture warped pixel by pixel through `warp`: each pixel of
/// the output takes the ink of the point of the design that lands there.
fn warp_pixels<W: Warp + ?Sized>(ink: &Plane, warp: &W) -> Plane {
    let page = warp.output_size();
    let size = |mm: Mm| (mm.get() * PIXELS_PER_MM).round() as u32;
    plane_from(size(page.width), size(page.height), |output| {
        let design = warp.design_point(output);
        // Where nothing of the design lands, the output is blank.
        let inside = design.x >= 0.0 && design.y >= 0.0 && design.x <= 32.0 && design.y <= 32.0;
        if inside {
            sample(ink, design.x * PIXELS_PER_MM, design.y * PIXELS_PER_MM)
        } else {
            0.0
        }
    })
}

/// A warped picture taken back: each pixel of the design takes the ink of
/// the place in the output where the warp draws it.
fn unwarp_pixels<W: Warp + ?Sized>(warped: &Plane, warp: &W) -> Plane {
    plane_from(320, 320, |design| {
        let output = warp.output_point(design);
        sample(warped, output.x * PIXELS_PER_MM, output.y * PIXELS_PER_MM)
    })
}

/// The board warped as paths and drawn, against the board's picture warped
/// pixel by pixel: the same picture in the same place.
#[test]
fn the_board_warped_as_paths_is_the_board_warped_as_pixels() {
    let (art, ink) = board();
    for turn in Turn::ALL {
        let warp = warp(turn);
        let as_paths = draw(&warp_art(&art, &warp, &WarpOptions::default()).unwrap());
        let as_pixels = warp_pixels(&ink, &warp);
        assert_eq!(as_paths.size(), as_pixels.size(), "{turn:?}");
        // The squares' edges are exact in one and a pixel of blur in the
        // other, and that is all the difference there is.
        let difference = mean_difference(&as_paths, &as_pixels);
        assert!(difference < 0.002, "{turn:?}: {difference}");
        // Half the board is inked, so about half of the 320 x 320 pixels'
        // worth of design is, however it is stretched.
        let inked: f64 = as_paths.as_slice().iter().sum();
        assert!(inked > 40_000.0, "{turn:?}: {inked}");
    }

    // Not turned, the rows of the board are rows of the output: 38 pixels
    // apart (4 mm, shortened by 0.95). Through the middle of each band of
    // squares, every edge is in the same place in the two pictures, to a
    // fiftieth of a pixel: two thousandths of a millimetre.
    let warp = warp(Turn::None);
    let as_paths = soften(&draw(
        &warp_art(&art, &warp, &WarpOptions::default()).unwrap(),
    ));
    let as_pixels = warp_pixels(&soften(&ink), &warp);
    let mut worst: f64 = 0.0;
    for band in 0..8u32 {
        let y = band * 38 + 19;
        // The part of this row of the output that the design covers, less
        // a few pixels at each end: there the board meets the blank output
        // beside it, an edge only one of the two pictures has softened.
        let down = (f64::from(y) + 0.5) / PIXELS_PER_MM / 0.95;
        let left = warp.output_point(Point::new(0.0, down)).x * PIXELS_PER_MM;
        let right = warp.output_point(Point::new(32.0, down)).x * PIXELS_PER_MM;
        let (from, to) = (left.ceil() as usize + 8, right.floor() as usize - 8);
        let what = format!("row {y}");
        let (paths, pixels) = (row(&as_paths, y), row(&as_pixels, y));
        // Eight squares across, black and white by turns: seven edges.
        assert_eq!(edges(&paths[from..to]).len(), 7, "{what}");
        let off = furthest_edge(&paths[from..to], &pixels[from..to], &what);
        worst = worst.max(off);
    }
    assert!(worst < 0.02, "an edge is {worst} of a pixel out");
}

/// Brief section 7: "Forward warp followed by inverse warp returns the
/// original within a tenth of a pixel." The board is warped to the output
/// and the output warped back; what comes back is the board, with every
/// edge where it was.
#[test]
fn forward_then_inverse_returns_the_board() {
    let (_, crisp) = board();
    let soft = soften(&crisp);
    for turn in Turn::ALL {
        let warp = warp(turn);

        // The crisp board comes back with its edges blurred by the two
        // resamplings and nothing else changed: the middles of the squares
        // are untouched.
        let back = unwarp_pixels(&warp_pixels(&crisp, &warp), &warp);
        let difference = mean_difference(&middle(&crisp, 10), &middle(&back, 10));
        assert!(difference < 0.012, "{turn:?}: {difference}");
        for (band_down, band_across, inked) in [
            (0u32, 0u32, true),
            (0, 1, false),
            (3, 4, false),
            (5, 5, true),
        ] {
            let (x, y) = (band_across * 40 + 20, band_down * 40 + 20);
            let value = back[(x, y)];
            assert!(
                if inked { value > 0.999 } else { value < 0.001 },
                "{turn:?}: square {band_down}, {band_across} came back as {value}"
            );
        }

        // The softened board comes back as it was.
        let back = unwarp_pixels(&warp_pixels(&soft, &warp), &warp);
        let difference = mean_difference(&middle(&soft, 10), &middle(&back, 10));
        assert!(difference < 0.004, "{turn:?}: {difference}");

        // And every edge of it, along the middle of every row and every
        // column of squares, is where it was. The brief asks for a tenth
        // of a pixel; this holds it to a fiftieth, and finds a hundredth.
        let mut worst: f64 = 0.0;
        for band in 0..8 {
            let middle_of_band = band * 40 + 20;
            let what = format!("{turn:?}, row {middle_of_band}");
            let across = furthest_edge(
                &row(&soft, middle_of_band)[4..316],
                &row(&back, middle_of_band)[4..316],
                &what,
            );
            let what = format!("{turn:?}, column {middle_of_band}");
            let down = furthest_edge(
                &column(&soft, middle_of_band)[4..316],
                &column(&back, middle_of_band)[4..316],
                &what,
            );
            worst = worst.max(across).max(down);
        }
        assert!(
            worst < 0.02,
            "{turn:?}: an edge came back {worst} of a pixel from where it was"
        );
    }
}

/// The check has teeth: a warp whose two directions disagree by a
/// twentieth of a millimetre, half a pixel, does not bring the board back,
/// and the measure says by how much.
#[test]
fn a_warp_whose_directions_disagree_does_not_return_the_board() {
    struct Off(RotaryWarp);
    impl Warp for Off {
        fn design_size(&self) -> Size {
            self.0.design_size()
        }
        fn output_size(&self) -> Size {
            self.0.output_size()
        }
        fn design_point(&self, output: Point) -> Point {
            self.0.design_point(output) + Point::new(0.05, 0.0)
        }
        fn output_point(&self, design: Point) -> Point {
            self.0.output_point(design)
        }
    }
    let (_, ink) = board();
    let ink = soften(&ink);
    let warp = Off(warp(Turn::None));
    let back = unwarp_pixels(&warp_pixels(&ink, &warp), &warp);
    // Along a row, every edge comes back half a pixel to one side.
    let off = furthest_edge(&row(&ink, 20)[4..316], &row(&back, 20)[4..316], "row 20");
    assert!((off - 0.5).abs() < 0.05, "{off}");
    // Down a column nothing has moved.
    let off = furthest_edge(
        &column(&ink, 20)[4..316],
        &column(&back, 20)[4..316],
        "column 20",
    );
    assert!(off < 0.02, "{off}");
}
