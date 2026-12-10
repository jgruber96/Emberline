//! Centreline tracing: single-stroke paths down the middle of pen lines, for
//! drawings and handwriting that should be scored, not filled (brief
//! section 4.1).
//!
//! # How
//!
//! 1. The picture is divided into ink and paper and cleaned of specks, as
//!    for an outline trace.
//! 2. The ink is **thinned** to lines one pixel wide that keep its
//!    connections: pixels are taken off its edge, layer by layer, wherever
//!    taking one neither breaks a line nor shortens it (Zhang and Suen, "A
//!    fast parallel algorithm for thinning digital patterns", 1984).
//! 3. The thin lines are read as a **graph**: ends, places where lines
//!    meet, and the strokes between them. Short spurs that thinning leaves
//!    on the side of a thick stroke are removed.
//! 4. Each point of a stroke is **moved to the middle** of the ink, to a
//!    fraction of a pixel: half-way between the nearest edge and the edge
//!    opposite it, both taken from the outline that an outline trace would
//!    follow. That also measures how wide the stroke is there.
//! 5. A path is **fitted** to each stroke ([`crate::fit`]).
//!
//! Where strokes meet, each ends at the meeting point; the paths are not
//! joined through it, because nothing in a picture says which stroke of a
//! crossing goes on as which.

use serde::{Deserialize, Serialize};

use ember_core::error::{Problems, Result};
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::vector::{Contour, Path, Point, Segment, VectorArt, VectorLayer};

use crate::contour::{Contours, follow};
use crate::field::Field;
use crate::fit::{FitOptions, fit_closed, fit_open};
use crate::outline::{CORNER_RADIUS_PX, point_mm, tolerance_for};
use crate::region::{Cleaned, clean};
use crate::source::Source;
use crate::threshold::{Threshold, threshold};

/// How a picture is traced to centrelines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CentrelineOptions {
    /// How ink is told from paper.
    pub threshold: Threshold,
    /// The size the whole picture is to have when engraved.
    pub size_mm: Size,
    /// The smallest thing worth keeping, in millimetres: specks of ink and
    /// pinholes that fit in a square of this side are removed before
    /// anything is traced. Zero keeps everything.
    pub min_feature_mm: f64,
    /// How far a traced line may stray from the middle of its stroke, in
    /// pixels. `None` chooses from the picture.
    pub tolerance_px: Option<f64>,
    /// The name of the layer the strokes go in.
    pub layer_name: String,
}

impl CentrelineOptions {
    /// The name the layer has unless another is given.
    pub const DEFAULT_LAYER: &'static str = "Centreline";

    /// Options for a picture engraved at `size_mm`, with everything else as
    /// it usually is.
    pub fn new(size_mm: Size) -> Self {
        Self {
            threshold: Threshold::Auto,
            size_mm,
            min_feature_mm: 0.0,
            tolerance_px: None,
            layer_name: Self::DEFAULT_LAYER.to_owned(),
        }
    }

    fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        problems.scope("size_mm", |p| {
            p.require_positive("width", self.size_mm.width.get());
            p.require_positive("height", self.size_mm.height.get());
        });
        problems.require_non_negative("min_feature_mm", self.min_feature_mm);
        if let Some(tolerance) = self.tolerance_px {
            problems.require_positive("tolerance_px", tolerance);
        }
        problems.require_text("layer_name", &self.layer_name);
        problems.finish("centreline options")
    }
}

/// What a centreline trace found, beside the artwork.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CentrelineReport {
    /// The lightness that divided ink from paper, when one level was used.
    pub level: Option<f64>,
    /// What the cleanup pass removed.
    pub cleaned: Cleaned,
    /// How many strokes there are.
    pub strokes: usize,
    /// How many of them are closed loops.
    pub loops: usize,
    /// How many lines and curves the artwork is made of: its node count.
    pub segments: usize,
    /// The tolerance that was used, in pixels.
    pub tolerance_px: f64,
    /// The size of one pixel of the picture when engraved, across and down.
    pub pixel_mm: [f64; 2],
    /// How wide the pen was: the middle value of the strokes' widths, in
    /// millimetres. `None` if nothing was traced.
    pub stroke_width_mm: Option<f64>,
}

/// The result of a centreline trace.
#[derive(Debug, Clone, PartialEq)]
pub struct Centreline {
    /// The strokes, in millimetres, in one scored layer, each a path of its
    /// own.
    pub art: VectorArt,
    /// What was found on the way.
    pub report: CentrelineReport,
}

/// Traces `source` to centrelines.
pub fn trace_centreline(source: &Source, options: &CentrelineOptions) -> Result<Centreline> {
    options.validate()?;
    let thresholded = threshold(source, options.threshold)?;
    let mut centreline = trace_field_centreline(thresholded.field, options)?;
    centreline.report.level = thresholded.level;
    Ok(centreline)
}

/// Traces the centrelines of a picture that has already been divided into
/// ink and paper. The threshold in `options` is not used.
pub fn trace_field_centreline(mut field: Field, options: &CentrelineOptions) -> Result<Centreline> {
    options.validate()?;
    let (width, height) = (f64::from(field.width()), f64::from(field.height()));
    let pixel_mm = [
        options.size_mm.width.get() / width,
        options.size_mm.height.get() / height,
    ];
    let speck_px = options.min_feature_mm / pixel_mm[0].min(pixel_mm[1]);
    let (regions, cleaned) = clean(&mut field, speck_px);
    let contours = follow(&field, &regions);
    let tolerance_px = options
        .tolerance_px
        .unwrap_or_else(|| tolerance_for(contours.softness));

    let strokes = strokes_of(&field, &contours);
    let width_px = median_width(&strokes);
    let fit = FitOptions {
        tolerance: tolerance_px,
        corner_radius: CORNER_RADIUS_PX,
    };
    let (page_width, page_height) = (options.size_mm.width.get(), options.size_mm.height.get());
    let place = |contour: Contour| {
        contour.map_points(|point| {
            let point = point_mm(point, pixel_mm);
            Point::new(
                point.x.clamp(0.0, page_width),
                point.y.clamp(0.0, page_height),
            )
        })
    };
    let mut paths = Vec::with_capacity(strokes.len());
    let mut loops = 0;
    for stroke in &strokes {
        let fitted = if stroke.closed {
            fit_closed(&stroke.points, &fit)
        } else {
            fit_open(&stroke.points, &fit)
        };
        if let Some(mut contour) = fitted {
            // A fitted path ends where its last stretch of points says the
            // line ends, which is within the tolerance of the last point
            // and not on it. Where strokes meet they must end at one point.
            if !stroke.closed {
                if stroke.joined[0] {
                    contour.start = stroke.points[0];
                }
                if stroke.joined[1]
                    && let Some(last) = contour.segments.last_mut()
                {
                    let end = stroke.points[stroke.points.len() - 1];
                    *last = match *last {
                        Segment::Line { .. } => Segment::Line { to: end },
                        Segment::Cubic { ctrl1, ctrl2, .. } => Segment::Cubic {
                            ctrl1,
                            ctrl2,
                            to: end,
                        },
                    };
                }
            }
            loops += usize::from(contour.closed);
            paths.push(Path::from(place(contour)));
        }
    }
    let report = CentrelineReport {
        level: None,
        cleaned,
        strokes: paths.len(),
        loops,
        segments: paths.iter().map(Path::segment_count).sum(),
        tolerance_px,
        pixel_mm,
        // A stroke's width is measured across it, which may be in any
        // direction; the two sides of a pixel are taken as one size.
        stroke_width_mm: width_px.map(|width| width * (pixel_mm[0] + pixel_mm[1]) / 2.0),
    };
    let art = VectorArt {
        size_mm: options.size_mm,
        layers: vec![VectorLayer {
            name: options.layer_name.clone(),
            operation: Operation::Score,
            paths,
        }],
    };
    art.validate()?;
    Ok(Centreline { art, report })
}

/// One stroke found in a picture: the points down its middle, in pixels,
/// about a pixel apart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    /// The points, in order along the stroke.
    pub points: Vec<Point>,
    /// The width of the ink at each point that could be measured.
    pub widths: Vec<f64>,
    /// Whether the stroke is a loop, its last point joining its first.
    pub closed: bool,
    /// Whether its first and its last point are places where strokes meet.
    pub joined: [bool; 2],
}

/// The middle value of all the widths measured along `strokes`.
pub(crate) fn median_width(strokes: &[Stroke]) -> Option<f64> {
    let mut widths: Vec<f64> = strokes
        .iter()
        .flat_map(|stroke| stroke.widths.iter().copied())
        .collect();
    if widths.is_empty() {
        return None;
    }
    widths.sort_by(f64::total_cmp);
    Some(widths[widths.len() / 2])
}

// ---- Thinning

/// The ink of a picture as a grid with a border of paper one pixel wide all
/// round, so that every pixel has eight neighbours.
struct Grid {
    stride: usize,
    height: usize,
    ink: Vec<bool>,
}

impl Grid {
    fn of(field: &Field) -> Self {
        let (width, height) = (field.width() as usize, field.height() as usize);
        let stride = width + 2;
        let mut ink = vec![false; stride * (height + 2)];
        for (y, row) in field.values().rows().enumerate() {
            let start = (y + 1) * stride + 1;
            for (cell, &value) in ink[start..start + width].iter_mut().zip(row) {
                *cell = value > 0.0;
            }
        }
        Self {
            stride,
            height,
            ink,
        }
    }

    /// The offsets of a pixel's eight neighbours, clockwise from the one
    /// above.
    fn around(&self) -> [isize; 8] {
        let s = self.stride as isize;
        [-s, -s + 1, 1, s + 1, s, s - 1, -1, -s - 1]
    }

    fn neighbours(&self, index: usize) -> [bool; 8] {
        self.around()
            .map(|offset| self.ink[(index as isize + offset) as usize])
    }

    /// The centre of the pixel at `index`, in the picture's coordinates.
    fn centre(&self, index: usize) -> Point {
        let (x, y) = (index % self.stride, index / self.stride);
        Point::new(x as f64 - 0.5, y as f64 - 0.5)
    }

    fn pixels(&self) -> impl Iterator<Item = usize> + '_ {
        let rows = self.stride..self.stride * (self.height + 1);
        rows.filter(|&index| self.ink[index])
    }
}

/// Thins the ink of `grid` to lines one pixel wide (Zhang and Suen's
/// method), then takes out the extra pixel their method leaves at each step
/// of a diagonal line, so that every pixel of a plain line has exactly two
/// neighbours.
fn thin(grid: &mut Grid) {
    let mut remaining: Vec<usize> = grid.pixels().collect();
    let mut doomed: Vec<usize> = Vec::new();
    loop {
        let mut changed = false;
        for pass in 0..2 {
            doomed.clear();
            for &index in &remaining {
                let n = grid.neighbours(index);
                let count = n.iter().filter(|&&ink| ink).count();
                if !(2..=6).contains(&count) {
                    continue;
                }
                // How many times, going round, paper is followed by ink:
                // once means the neighbours are in one piece, so taking the
                // pixel away breaks nothing.
                let changes = (0..8).filter(|&k| !n[k] && n[(k + 1) % 8]).count();
                if changes != 1 {
                    continue;
                }
                let (up, right, down, left) = (n[0], n[2], n[4], n[6]);
                let on_edge = if pass == 0 {
                    !(up && right && down) && !(right && down && left)
                } else {
                    !(up && right && left) && !(up && down && left)
                };
                if on_edge {
                    doomed.push(index);
                }
            }
            if !doomed.is_empty() {
                changed = true;
                for &index in &doomed {
                    grid.ink[index] = false;
                }
                remaining.retain(|&index| grid.ink[index]);
            }
        }
        if !changed {
            break;
        }
    }
    // A pixel with neighbours above and to one side, and nothing in the
    // opposite corner, is the inside of a step: the line passes it by.
    for index in remaining {
        let n = grid.neighbours(index);
        let (up, right, down, left) = (n[0], n[2], n[4], n[6]);
        let (up_right, down_right, down_left, up_left) = (n[1], n[3], n[5], n[7]);
        let step = (up && right && !down_left)
            || (right && down && !up_left)
            || (down && left && !up_right)
            || (left && up && !down_right);
        if step {
            grid.ink[index] = false;
        }
    }
}

// ---- The graph

/// The strokes of the thin lines in `grid`, as strings of pixel indices,
/// each with whether it is a loop. An open stroke runs from an end or a
/// meeting place to an end or a meeting place, and includes both.
///
/// A stroke that ends at a meeting place has, as its first or last entry, a
/// pixel of that place; `meetings` gives the place every such pixel belongs
/// to.
struct Graph {
    strokes: Vec<(Vec<usize>, bool)>,
    /// For each pixel that is part of a meeting place, the place.
    meeting_of: Vec<Option<usize>>,
    /// Where each meeting place is: the middle of its pixels.
    meetings: Vec<Point>,
}

fn graph_of(grid: &Grid) -> Graph {
    let around = grid.around();
    let degree = |index: usize| grid.neighbours(index).iter().filter(|&&ink| ink).count();
    let pixels: Vec<usize> = grid.pixels().collect();

    // Meeting places: pixels with three neighbours or more, gathered where
    // they touch.
    let mut meeting_of: Vec<Option<usize>> = vec![None; grid.ink.len()];
    let mut meetings: Vec<Point> = Vec::new();
    let mut stack = Vec::new();
    for &index in &pixels {
        if degree(index) < 3 || meeting_of[index].is_some() {
            continue;
        }
        let place = meetings.len();
        let (mut sum, mut count) = (Point::ZERO, 0.0);
        meeting_of[index] = Some(place);
        stack.push(index);
        while let Some(pixel) = stack.pop() {
            sum = sum + grid.centre(pixel);
            count += 1.0;
            for offset in around {
                let next = (pixel as isize + offset) as usize;
                if grid.ink[next] && meeting_of[next].is_none() && degree(next) >= 3 {
                    meeting_of[next] = Some(place);
                    stack.push(next);
                }
            }
        }
        meetings.push(sum * (1.0 / count));
    }

    let is_node = |index: usize| degree(index) != 2;
    let mut visited = vec![false; grid.ink.len()];
    let mut strokes: Vec<(Vec<usize>, bool)> = Vec::new();
    // Strokes that have no pixel between their two ends, by those ends, so
    // that each is taken once.
    let mut direct: Vec<(usize, usize)> = Vec::new();

    for &start in &pixels {
        if !is_node(start) {
            continue;
        }
        if degree(start) == 0 {
            // A lone pixel: a dot.
            strokes.push((vec![start], false));
            continue;
        }
        for offset in around {
            let first = (start as isize + offset) as usize;
            if !grid.ink[first] {
                continue;
            }
            if is_node(first) {
                // Two ends side by side. Within one meeting place that is
                // no stroke at all.
                let same_place =
                    meeting_of[start].is_some() && meeting_of[start] == meeting_of[first];
                let pair = (start.min(first), start.max(first));
                if !same_place && !direct.contains(&pair) {
                    direct.push(pair);
                    strokes.push((vec![start, first], false));
                }
                continue;
            }
            if visited[first] {
                continue;
            }
            let mut stroke = vec![start, first];
            let (mut previous, mut current) = (start, first);
            loop {
                visited[current] = true;
                // A pixel of a plain line has two neighbours: where the
                // walk came from, and where it goes.
                let next = around
                    .iter()
                    .map(|&offset| (current as isize + offset) as usize)
                    .find(|&next| grid.ink[next] && next != previous);
                let Some(next) = next else { break };
                stroke.push(next);
                if is_node(next) {
                    break;
                }
                (previous, current) = (current, next);
            }
            strokes.push((stroke, false));
        }
    }

    // What is left has no ends: loops.
    for &start in &pixels {
        if is_node(start) || visited[start] {
            continue;
        }
        let mut stroke = vec![start];
        visited[start] = true;
        let mut current = start;
        loop {
            let next = around
                .iter()
                .map(|&offset| (current as isize + offset) as usize)
                .find(|&next| grid.ink[next] && !visited[next]);
            let Some(next) = next else { break };
            visited[next] = true;
            stroke.push(next);
            current = next;
        }
        strokes.push((stroke, true));
    }

    Graph {
        strokes,
        meeting_of,
        meetings,
    }
}

/// The length of a string of pixels, in pixels.
fn length_of(grid: &Grid, stroke: &[usize]) -> f64 {
    stroke
        .windows(2)
        .map(|pair| grid.centre(pair[0]).distance(grid.centre(pair[1])))
        .sum()
}

/// How many times spurs are looked for: taking one away can leave another.
const PRUNINGS: usize = 4;

/// Removes from `grid` the spurs that thinning leaves: strokes that run from
/// a meeting place to a free end and are shorter than `shortest`.
fn prune(grid: &mut Grid, shortest: f64) {
    for _ in 0..PRUNINGS {
        let graph = graph_of(grid);
        let mut removed = false;
        for (stroke, closed) in &graph.strokes {
            if *closed || stroke.len() < 2 {
                continue;
            }
            let (first, last) = (stroke[0], stroke[stroke.len() - 1]);
            let meets = |index: usize| graph.meeting_of[index].is_some();
            // One end free and the other not.
            if meets(first) == meets(last) || length_of(grid, stroke) >= shortest {
                continue;
            }
            for &index in stroke {
                if !meets(index) {
                    grid.ink[index] = false;
                    removed = true;
                }
            }
        }
        if !removed {
            break;
        }
    }
}

// ---- The middle of the ink

/// The edge of the ink, as short straight pieces, sorted into squares so
/// that the pieces near a point are found without looking at them all.
struct Edge {
    pieces: Vec<(Point, Point)>,
    cells: Vec<Vec<u32>>,
    columns: usize,
    rows: usize,
}

/// The side of a square of the edge's sorting, in pixels.
const CELL: f64 = 8.0;

impl Edge {
    fn of(contours: &Contours, width: u32, height: u32) -> Self {
        let columns = (f64::from(width) / CELL).ceil() as usize + 1;
        let rows = (f64::from(height) / CELL).ceil() as usize + 1;
        let mut edge = Self {
            pieces: Vec::new(),
            cells: vec![Vec::new(); columns * rows],
            columns,
            rows,
        };
        for shape in &contours.shapes {
            for ring in std::iter::once(&shape.outline).chain(&shape.holes) {
                for (index, &from) in ring.iter().enumerate() {
                    edge.add(from, ring[(index + 1) % ring.len()]);
                }
            }
        }
        edge
    }

    fn cell_of(&self, value: f64, limit: usize) -> usize {
        ((value / CELL).floor().max(0.0) as usize).min(limit - 1)
    }

    fn add(&mut self, from: Point, to: Point) {
        let number = self.pieces.len() as u32;
        self.pieces.push((from, to));
        let (c0, c1) = (
            self.cell_of(from.x.min(to.x), self.columns),
            self.cell_of(from.x.max(to.x), self.columns),
        );
        let (r0, r1) = (
            self.cell_of(from.y.min(to.y), self.rows),
            self.cell_of(from.y.max(to.y), self.rows),
        );
        for row in r0..=r1 {
            for column in c0..=c1 {
                self.cells[row * self.columns + column].push(number);
            }
        }
    }

    /// The point of the edge nearest to `point` for which `wanted` holds,
    /// if there is one within `reach`.
    fn nearest(&self, point: Point, reach: f64, wanted: impl Fn(Point) -> bool) -> Option<Point> {
        let (column, row) = (
            self.cell_of(point.x, self.columns) as isize,
            self.cell_of(point.y, self.rows) as isize,
        );
        let mut best: Option<(f64, Point)> = None;
        let rings = (reach / CELL).ceil() as isize + 1;
        for ring in 0..=rings {
            // Nothing in this ring or beyond is nearer than the squares
            // inside it are wide.
            let floor = (ring - 1).max(0) as f64 * CELL;
            if best.is_some_and(|(distance, _)| distance <= floor) || floor > reach {
                break;
            }
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    let (c, r) = (column + dx, row + dy);
                    if c < 0 || r < 0 || c >= self.columns as isize || r >= self.rows as isize {
                        continue;
                    }
                    for &number in &self.cells[r as usize * self.columns + c as usize] {
                        let (from, to) = self.pieces[number as usize];
                        let along = to - from;
                        let length_squared = along.dot(along);
                        let t = if length_squared > 0.0 {
                            ((point - from).dot(along) / length_squared).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let foot = from + along * t;
                        let distance = point.distance(foot);
                        if distance <= reach
                            && best.is_none_or(|(least, _)| distance < least)
                            && wanted(foot)
                        {
                            best = Some((distance, foot));
                        }
                    }
                }
            }
        }
        best.map(|(_, foot)| foot)
    }
}

/// How far the edge is looked for from a pixel of a thin line, in pixels:
/// half the widest stroke that is measured.
const WIDEST_HALF: f64 = 256.0;

/// The middle of the ink at `pixel`, and how wide the ink is there: half-way
/// between the nearest point of the edge and the nearest point of the edge
/// on the other side.
fn middle(edge: &Edge, pixel: Point) -> Option<(Point, f64)> {
    let near = edge.nearest(pixel, WIDEST_HALF, |_| true)?;
    let towards = near - pixel;
    let distance = towards.length();
    if distance < 1e-9 {
        return None;
    }
    // The other side: an edge in the opposite direction, give or take sixty
    // degrees, and about as far away. A pixel of a thin line is within a
    // pixel of the middle.
    let far = edge.nearest(pixel, distance + 2.0, |foot| {
        let away = foot - pixel;
        away.dot(towards) < -0.5 * away.length() * distance
    })?;
    Some(((near + far) * 0.5, near.distance(far)))
}

/// A measured width more than this many times the usual one is not a
/// width: the pixel is where strokes meet, or at the end of one.
const WIDTH_OUTLIER: f64 = 1.5;

/// Thinning cuts across the inside of a bend in a thick stroke. A point of
/// a thin line may be this many stroke widths, and a pixel and a half,
/// from the middle it is moved to.
const CUT_CORNER: f64 = 0.35;

/// A spur shorter than this many stroke widths is left by thinning, not
/// drawn.
const SPUR_WIDTHS: f64 = 0.6;

/// Within this many stroke widths of an end of a stroke, the middle of the
/// ink is not measured.
const END_WIDTHS: f64 = 0.75;

/// How many points back the direction of a stroke is taken from at least,
/// to carry it straight on to its end.
const STRAIGHT_ON: usize = 10;

/// The fewest points a stroke's direction at its end is taken from.
const SHORTEST_HEADING: usize = 4;

/// How far, in pixels, points may lie from one line and still be taken as
/// going one way.
const STRAIGHT_ENOUGH: f64 = 0.4;

/// How far past its last trusted point the end of a stroke is looked for,
/// in stroke widths.
const FURTHEST_END: f64 = 3.0;

/// The step, in pixels, at which the ink is followed to its end.
const RAY_STEP: f64 = 0.25;

/// The strokes of the ink in `field`, whose edge is `contours`.
pub(crate) fn strokes_of(field: &Field, contours: &Contours) -> Vec<Stroke> {
    let mut grid = Grid::of(field);
    thin(&mut grid);
    let edge = Edge::of(contours, field.width(), field.height());

    // How wide the pen is, from every pixel of the thin lines: it says how
    // long a spur has to be to be more than an accident of thinning.
    let mut widths: Vec<f64> = grid
        .pixels()
        .filter_map(|index| middle(&edge, grid.centre(index)).map(|(_, width)| width))
        .collect();
    widths.sort_by(f64::total_cmp);
    let usual = widths.get(widths.len() / 2).copied().unwrap_or(1.0);
    prune(&mut grid, (SPUR_WIDTHS * usual).max(3.0));

    let graph = graph_of(&grid);

    // First, every stroke's points where the middle of the ink can be
    // trusted.
    struct Draft {
        centres: Vec<Point>,
        points: Vec<Point>,
        widths: Vec<f64>,
        /// The first and last trusted point, if there is any.
        trusted: Option<(usize, usize)>,
        closed: bool,
    }
    let mut drafts: Vec<Draft> = Vec::with_capacity(graph.strokes.len());
    for (pixels, closed) in &graph.strokes {
        let centres: Vec<Point> = pixels.iter().map(|&index| grid.centre(index)).collect();
        let mut points = centres.clone();
        let mut widths = Vec::new();
        let mut placed = vec![false; pixels.len()];
        for (index, &pixel) in pixels.iter().enumerate() {
            if graph.meeting_of[pixel].is_some() {
                continue;
            }
            if let Some((point, width)) = middle(&edge, centres[index])
                && width <= WIDTH_OUTLIER * usual
                && point.distance(centres[index]) <= 1.5 + CUT_CORNER * usual
            {
                points[index] = point;
                widths.push(width);
                placed[index] = true;
            }
        }
        // Near a free end the nearest edge is the end of the stroke, not
        // its side, and near a meeting place it is another stroke's: what
        // is measured there is not the middle.
        if !closed {
            let reach = END_WIDTHS * usual;
            let last = pixels.len() - 1;
            let mut travelled = 0.0;
            for index in 0..=last {
                if index > 0 {
                    travelled += centres[index - 1].distance(centres[index]);
                }
                if travelled > reach {
                    break;
                }
                placed[index] = false;
            }
            travelled = 0.0;
            for index in (0..=last).rev() {
                if index < last {
                    travelled += centres[index + 1].distance(centres[index]);
                }
                if travelled > reach {
                    break;
                }
                placed[index] = false;
            }
        }
        let first = placed.iter().position(|&placed| placed);
        let last = placed.iter().rposition(|&placed| placed);
        let trusted = first.zip(last);
        if let Some((first, last)) = trusted {
            // Between trusted points, a point is moved as they were, by a
            // share of each.
            let moved: Vec<Point> = points
                .iter()
                .zip(&centres)
                .map(|(&point, &centre)| point - centre)
                .collect();
            let mut before = first;
            for index in first + 1..last {
                if placed[index] {
                    before = index;
                    continue;
                }
                let after = (index + 1..=last)
                    .find(|&other| placed[other])
                    .expect("the last trusted point lies after");
                let share = (index - before) as f64 / (after - before) as f64;
                points[index] = centres[index] + moved[before].lerp(moved[after], share);
            }
        }
        drafts.push(Draft {
            centres,
            points,
            widths,
            trusted,
            closed: *closed,
        });
    }

    // The way each stroke is heading at each of its ends, from its trusted
    // points: `(where it leaves them, which way)`.
    let heading = |draft: &Draft, at_start: bool| -> Option<(Point, Point)> {
        let (first, last) = draft.trusted?;
        // From the last stretch of trusted points, up to two stroke widths
        // long: the line that fits them best, which no one point's error
        // tilts far. The stretch stops short of a bend, so that the stroke
        // goes on the way its end was going and not the way its middle was.
        let longest = (last - first).min(STRAIGHT_ON.max((2.0 * usual) as usize));
        let end = if at_start { 0 } else { draft.points.len() - 1 };
        let from = if at_start { first } else { last };
        let stretch_of = |span: usize| {
            let towards = if at_start { from + span } else { from - span };
            &draft.points[from.min(towards)..=from.max(towards)]
        };
        let mut span = longest.min(SHORTEST_HEADING);
        while span < longest {
            let longer = (span * 2).min(longest);
            let straight = crate::geom::best_line(stretch_of(longer)).is_some_and(|line| {
                stretch_of(longer)
                    .iter()
                    .all(|&point| line.offset(point).abs() <= STRAIGHT_ENOUGH)
            });
            if !straight {
                break;
            }
            span = longer;
        }
        let towards = if at_start { from + span } else { from - span };
        let stretch = stretch_of(span);
        if span < SHORTEST_HEADING - 1 {
            // Too few trusted points to say which way they go: a short
            // stroke, most of it near its ends. The thin line itself says,
            // from the trusted point to its end.
            let way = crate::geom::unit(draft.centres[end] - draft.centres[from]);
            return Some((draft.points[from], way));
        }
        let outward = draft.centres[end] - draft.centres[towards];
        let line = crate::geom::best_line(stretch)?;
        let way = if line.dir.dot(outward) < 0.0 {
            line.dir * -1.0
        } else {
            line.dir
        };
        // Leave from the foot of the last trusted point on that line.
        Some((line.at(line.along(draft.points[from])), way))
    };

    // Second, where strokes meet: the point nearest to all the lines the
    // strokes are heading along, which is better known than any pixel of
    // the meeting place. Each line adds to the sums of a small least
    // squares problem.
    let mut sums = vec![[0.0f64; 5]; graph.meetings.len()];
    for (draft, (pixels, _)) in drafts.iter().zip(&graph.strokes) {
        for at_start in [true, false] {
            let end = if at_start { 0 } else { pixels.len() - 1 };
            let (Some(place), Some((through, way))) =
                (graph.meeting_of[pixels[end]], heading(draft, at_start))
            else {
                continue;
            };
            // The distance of a point from the line, squared, is what the
            // matrix `I - way * way^T` measures.
            let (xx, xy, yy) = (1.0 - way.x * way.x, -way.x * way.y, 1.0 - way.y * way.y);
            let sum = &mut sums[place];
            sum[0] += xx;
            sum[1] += xy;
            sum[2] += yy;
            sum[3] += xx * through.x + xy * through.y;
            sum[4] += xy * through.x + yy * through.y;
        }
    }
    let meetings: Vec<Point> = graph
        .meetings
        .iter()
        .zip(&sums)
        .map(|(&pixel, &[xx, xy, yy, x, y])| {
            let det = xx * yy - xy * xy;
            // Lines that are nearly parallel cross nowhere in particular.
            if det < 0.1 {
                return pixel;
            }
            let crossing = Point::new((yy * x - xy * y) / det, (xx * y - xy * x) / det);
            // And strokes that bend near where they meet point somewhere
            // else altogether: the crossing has to be in the ink, near the
            // place.
            let in_ink = crossing.x >= 0.0
                && crossing.y >= 0.0
                && field.is_ink(crossing.x as u32, crossing.y as u32);
            if in_ink && crossing.distance(pixel) <= (0.5 * usual).max(2.0) {
                crossing
            } else {
                pixel
            }
        })
        .collect();

    // Third, beyond its trusted points each stroke goes straight on: to the
    // meeting place if it ends at one, and otherwise the way it was going,
    // to where a round pen that drew this far would have been lifted: half
    // the stroke's width short of where the ink ends.
    let mut strokes = Vec::with_capacity(drafts.len());
    for (mut draft, (pixels, _)) in drafts.into_iter().zip(&graph.strokes) {
        let mut joined = [false; 2];
        let mut ends: [Vec<Point>; 2] = [Vec::new(), Vec::new()];
        let half_width = {
            let mut widths = draft.widths.clone();
            widths.sort_by(f64::total_cmp);
            widths.get(widths.len() / 2).copied().unwrap_or(usual) / 2.0
        };
        // A loop has no ends.
        let sides: &[bool] = if draft.closed { &[] } else { &[true, false] };
        for &at_start in sides {
            let side = usize::from(!at_start);
            let end = if at_start { 0 } else { pixels.len() - 1 };
            let place = graph.meeting_of[pixels[end]];
            joined[side] = place.is_some();
            let Some((through, way)) = heading(&draft, at_start) else {
                // Nothing to go by: a stroke too short to measure. Its ends
                // at meeting places are still the places.
                if let Some(place) = place {
                    draft.points[end] = meetings[place];
                }
                continue;
            };
            // The points from the last trusted one to the end, a pixel
            // apart.
            let (target, length) = match place {
                Some(place) => (meetings[place], through.distance(meetings[place])),
                None => {
                    // How far the ink goes on along the way.
                    let mut reach = 0.0;
                    while reach < FURTHEST_END * usual + 8.0 {
                        let ahead = through + way * (reach + RAY_STEP);
                        let inside = ahead.x >= 0.0
                            && ahead.y >= 0.0
                            && field.is_ink(ahead.x as u32, ahead.y as u32);
                        if !inside {
                            break;
                        }
                        reach += RAY_STEP;
                    }
                    let length = (reach - half_width).max(0.0);
                    (through + way * length, length)
                }
            };
            let steps = length.round() as usize;
            for step in 1..steps {
                ends[side].push(through.lerp(target, step as f64 / steps as f64));
            }
            if steps >= 1 || place.is_some() {
                ends[side].push(target);
            }
        }
        let points = match draft.trusted {
            Some((first, last)) if !draft.closed => {
                let mut points = Vec::with_capacity(pixels.len());
                // The start's points were made from the stroke outwards.
                points.extend(ends[0].iter().rev().copied());
                points.extend_from_slice(&draft.points[first..=last]);
                points.extend(ends[1].iter().copied());
                points
            }
            _ => draft.points,
        };
        strokes.push(Stroke {
            points,
            widths: draft.widths,
            closed: draft.closed,
            joined,
        });
    }
    strokes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contour::contours;
    use crate::source::Ink;
    use ember_core::raster::{BitImage, Picture, Raster};

    fn field(rows: &[&str]) -> Field {
        let width = rows[0].len() as u32;
        let mask: Vec<bool> = rows
            .iter()
            .flat_map(|row| row.chars().map(|c| c == '#'))
            .collect();
        Field::from_mask(&BitImage::from_vec(width, rows.len() as u32, mask).unwrap())
    }

    fn thinned(rows: &[&str]) -> Vec<String> {
        let field = field(rows);
        let mut grid = Grid::of(&field);
        thin(&mut grid);
        (1..=grid.height)
            .map(|y| {
                (1..grid.stride - 1)
                    .map(|x| {
                        if grid.ink[y * grid.stride + x] {
                            '#'
                        } else {
                            '.'
                        }
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_thick_bar_thins_to_a_line_one_pixel_wide() {
        let thin = thinned(&[
            "............",
            ".##########.",
            ".##########.",
            ".##########.",
            "............",
        ]);
        let ink: usize = thin.iter().map(|row| row.matches('#').count()).sum();
        // One row is left, and most of its length.
        assert_eq!(
            thin[0].matches('#').count() + thin[4].matches('#').count(),
            0
        );
        assert!(thin[2].matches('#').count() >= 7, "{thin:?}");
        assert_eq!(ink, thin[2].matches('#').count(), "{thin:?}");
    }

    #[test]
    fn a_line_that_is_thin_already_is_left_alone() {
        let rows = ["........", ".######.", "........"];
        assert_eq!(thinned(&rows), rows);
        // A diagonal one too.
        let rows = ["#....", ".#...", "..#..", "...#.", "....#"];
        assert_eq!(thinned(&rows), rows);
    }

    /// A picture of pen strokes: each a thick line from one point to another.
    fn drawing(size: u32, pen: f64, lines: &[(Point, Point)]) -> Picture {
        Picture::Gray8(
            Raster::from_fn(size, size, |x, y| {
                let pixel = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                let distance = lines
                    .iter()
                    .map(|&(a, b)| crate::geom::distance_to_segment(pixel, a, b))
                    .fold(f64::INFINITY, f64::min);
                // Soft at the edge, as a drawn line is.
                let cover = (pen / 2.0 - distance + 0.5).clamp(0.0, 1.0);
                (255.0 * (1.0 - cover)).round() as u8
            })
            .unwrap(),
        )
    }

    fn pt(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn traced(picture: &Picture, size: f64) -> Centreline {
        trace_centreline(
            &Source::new(picture, Ink::Dark),
            &CentrelineOptions::new(Size::new(size, size)),
        )
        .unwrap()
    }

    #[test]
    fn one_stroke_comes_back_as_one_line_down_its_middle() {
        let (a, b) = (pt(20.3, 30.7), pt(170.2, 120.4));
        let picture = drawing(200, 9.0, &[(a, b)]);
        // A pixel is a millimetre here, so that the numbers are the same.
        let centreline = traced(&picture, 200.0);
        assert_eq!(centreline.report.strokes, 1);
        assert_eq!(centreline.report.loops, 0);
        assert_eq!(centreline.report.segments, 1, "{:?}", centreline.art);
        let width = centreline.report.stroke_width_mm.unwrap();
        assert!((width - 9.0).abs() < 0.3, "the pen is {width} wide");
        let layer = &centreline.art.layers[0];
        assert_eq!(layer.operation, Operation::Score);
        assert_eq!(layer.name, "Centreline");
        let contour = &layer.paths[0].contours[0];
        assert!(!contour.closed);
        // Both ends lie on the true line, to a fraction of a pixel, and
        // within a pen's width of its ends.
        let (start, end) = (contour.start, contour.end());
        let (start, end) = if start.distance(a) < end.distance(a) {
            (start, end)
        } else {
            (end, start)
        };
        for (found, wanted) in [(start, a), (end, b)] {
            // Off the line through both ends, which goes on past them.
            let off_line = (found - a).cross(crate::geom::unit(b - a)).abs();
            assert!(off_line < 0.3, "{found:?} is {off_line} off the line");
            assert!(found.distance(wanted) < 5.0, "{found:?} for {wanted:?}");
        }
    }

    #[test]
    fn strokes_that_cross_meet_at_one_point() {
        let picture = drawing(
            200,
            7.0,
            &[
                (pt(30.0, 100.0), pt(170.0, 100.0)),
                (pt(100.0, 30.0), pt(100.0, 170.0)),
            ],
        );
        let centreline = traced(&picture, 200.0);
        // Four arms from the crossing.
        assert_eq!(centreline.report.strokes, 4, "{:?}", centreline.art);
        let crossing = pt(100.0, 100.0);
        for path in &centreline.art.layers[0].paths {
            let contour = &path.contours[0];
            let nearest = contour
                .start
                .distance(crossing)
                .min(contour.end().distance(crossing));
            assert!(nearest < 1.0, "an arm ends {nearest} from the crossing");
            assert_eq!(contour.segments.len(), 1);
        }
        // And they all end at exactly the same point there.
        let ends: Vec<Point> = centreline.art.layers[0]
            .paths
            .iter()
            .map(|path| {
                let contour = &path.contours[0];
                if contour.start.distance(crossing) < contour.end().distance(crossing) {
                    contour.start
                } else {
                    contour.end()
                }
            })
            .collect();
        assert!(ends.iter().all(|&end| end == ends[0]), "{ends:?}");
    }

    #[test]
    fn a_ring_drawn_with_a_pen_is_one_loop() {
        let centre = pt(100.0, 100.0);
        let ring: Vec<(Point, Point)> = (0..72)
            .map(|step| {
                let at = |step: i32| {
                    let angle = f64::from(step) * std::f64::consts::TAU / 72.0;
                    pt(
                        centre.x + 60.0 * libm::cos(angle),
                        centre.y + 60.0 * libm::sin(angle),
                    )
                };
                (at(step), at(step + 1))
            })
            .collect();
        let centreline = traced(&drawing(200, 6.0, &ring), 200.0);
        assert_eq!((centreline.report.strokes, centreline.report.loops), (1, 1));
        let contour = &centreline.art.layers[0].paths[0].contours[0];
        assert!(contour.closed);
        assert!(
            contour.segments.len() <= 6,
            "{} pieces",
            contour.segments.len()
        );
        for point in contour.flatten(0.05) {
            let radius = point.distance(centre);
            assert!((radius - 60.0).abs() < 0.4, "radius {radius}");
        }
    }

    #[test]
    fn a_thick_stroke_grows_no_whiskers() {
        // A fat L: thinning a wide stroke with a corner leaves a spur at
        // the corner, which is no part of the drawing.
        let picture = drawing(
            200,
            24.0,
            &[
                (pt(40.0, 40.0), pt(40.0, 150.0)),
                (pt(40.0, 150.0), pt(160.0, 150.0)),
            ],
        );
        let centreline = traced(&picture, 200.0);
        assert_eq!(centreline.report.strokes, 1, "{:?}", centreline.art);
        assert!(centreline.report.segments <= 3, "{:?}", centreline.art);
    }

    #[test]
    fn a_blank_picture_has_no_strokes() {
        let blank = Picture::Gray8(Raster::new(20, 20, 255u8).unwrap());
        let centreline = traced(&blank, 10.0);
        assert_eq!(centreline.report.strokes, 0);
        assert_eq!(centreline.report.stroke_width_mm, None);
        assert!(centreline.art.layers[0].paths.is_empty());
    }

    #[test]
    fn the_edge_is_found_from_any_point() {
        let field = field(&[
            "..........",
            ".########.",
            ".########.",
            ".########.",
            ".########.",
            "..........",
        ]);
        let edge = Edge::of(&contours(&field), 10, 6);
        // From the middle of the block, the top and bottom edges are two
        // pixels away each.
        let (point, width) = middle(&edge, pt(5.0, 2.6)).unwrap();
        assert!((point.y - 3.0).abs() < 1e-9 && (width - 4.0).abs() < 1e-9);
        assert_eq!(edge.nearest(pt(5.0, 3.0), 1.0, |_| true), None);
        assert!(edge.nearest(pt(5.0, 3.0), 2.5, |_| true).is_some());
    }

    #[test]
    fn options_are_checked() {
        let picture = Picture::Gray8(Raster::new(20, 20, 255u8).unwrap());
        let bad = CentrelineOptions {
            size_mm: Size::new(10.0, -1.0),
            layer_name: String::new(),
            ..CentrelineOptions::new(Size::new(1.0, 1.0))
        };
        let error = trace_centreline(&Source::new(&picture, Ink::Dark), &bad).unwrap_err();
        let fields: Vec<_> = error.problems().iter().map(|p| p.field.as_str()).collect();
        assert_eq!(fields, ["size_mm.height", "layer_name"]);
    }
}
