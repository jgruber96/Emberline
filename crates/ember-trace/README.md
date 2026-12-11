# ember-trace

Raster to clean vector, for logos, clip art, silhouettes and hand drawings
(brief section 4.1).

**Status: everything in the scope below is built** (workstream 1, branches
`ws-trace` and `ws-trace-2`) and passes the round-trip suite of brief
section 7. `PLAN.md` has the checklist and the limits.

```rust
use ember_core::geometry::Size;
use ember_core::raster::{Picture, Raster};
use ember_trace::outline::{OutlineOptions, trace_outline};
use ember_trace::source::{Ink, Source};

// A black square in the middle of a white picture, 100 pixels a side.
let picture = Picture::Gray8(Raster::from_fn(100, 100, |x, y| {
    if (20..80).contains(&x) && (20..80).contains(&y) { 0 } else { 255 }
})?);

// Traced to be engraved 50 mm wide: half a millimetre a pixel.
let source = Source::new(&picture, Ink::Dark);
let outline = trace_outline(&source, &OutlineOptions::new(Size::new(50.0, 50.0)))?;

// One shape, four straight sides, in millimetres.
assert_eq!((outline.report.shapes, outline.report.segments), (1, 4));
let bounds = outline.art.bounds().unwrap();
assert!((bounds.min.x - 10.0).abs() < 1e-6 && (bounds.max.x - 40.0).abs() < 1e-6);
# Ok::<(), ember_core::Error>(())
```

From the command line: `emberline-cli trace logo.png --width-mm 50 -o
logo.svg`, and `--mode centreline` for a pen drawing. For a photograph of
a page, `--straighten auto` (or its four corners) and `--flatten` come
first.

## Scope

- **Built.** Thresholding, automatic, at a given level and adaptive, and a
  cleanup pass that removes specks smaller than the laser can reproduce.
- **Built.** Outline trace: filled shapes with smooth Bézier curves, sharp
  corners kept sharp, node count kept low.
- **Built.** Centreline trace: single-stroke paths down the middle of pen
  lines, for drawings and handwriting that should be scored, not filled.
- **Built.** Background removal and flattening of uneven lighting on
  photographed paper: the light is measured tile by tile and divided out,
  the paper comes out white, and grain is blurred just enough for the
  line to be followed. After it the automatic threshold finds a drawing
  that was in shadow, or in faint pencil.
- **Built.** Perspective correction for drawings photographed at an angle:
  the page is redrawn square from its four corners, which a person picks,
  with the page found on its desk as the first guess.
- **Built.** Multi-tone trace: 2 to 4 grey levels as separate layers, each
  for a different power setting. The layers do not overlap, and the soft
  edge of one tone against another leaves no ring of the tones between.
- **Built.** Minimum-feature check: strokes and gaps thinner than the laser
  can hold are found and marked on the picture, and one step thickens
  them to the minimum. For an outline trace; a centreline trace measures
  the width of the pen instead.

## Not in scope

Decoding image files (`ember-import`), writing SVG (`ember-export`), fitting
the result to an object (`ember-geom`), and anything with a user interface.

## How it works

| Module | What it does |
|---|---|
| `source` | A picture as one plane of light, and which side of it is the artwork (`Ink::Dark` or `Ink::Light`). Edges are looked for on the scale a file stores, where drawn artwork is blended. |
| `page` | The page in a photograph. `straighten` redraws what lies between its four corners as a rectangle, through the projective map of Heckbert (1989), in linear light. `find_page` is the first guess at the corners: the picture is divided in two (Otsu), the part on the border is the desk, the largest area of the other is the page; its convex hull (Andrew, 1979) gives four rough corners, and each side is then measured in the photograph to a fraction of a pixel and the corners put where the sides' lines cross. |
| `marks` | A card marked at its four corners, found in a photograph: `find_card`. Marks are pixels darker (or lighter) than the mean round them by a share of it, tried at three depths; areas of marks become four-cornered squares as a page does; four squares, the first larger, fix the projective map from the card, which is checked against the card's solid and bare places; each side is then measured along its squares' outer edges as a page's sides are. The calibration grey ramp is found so (decision 31). |
| `feature` | The minimum-feature check. Ink is wide enough where a disc as wide as the minimum fits in it (its local thickness, Hildebrand and Rüegsegger, 1997), measured with exact distances (Felzenszwalb and Huttenlocher, 2012) between points half a pixel apart; the same is asked of the paper for gaps. `thicken` grows what was found by whole pixels and checks again. |
| `tones` | Multi-tone trace. The picture is divided at two to four levels (Otsu for several classes); pixels of a soft edge between two tones are given to one or the other; each tone is then traced as an outline, from a field that puts the edge between two tones where the lightness passes half-way between them, the same for both. |
| `flatten` | Takes uneven light out of a photograph of a page: the background's tone is read off each tile of the picture as a quantile, taken to change steadily between tiles, and divided out in linear light. Measures the grain and blurs it down to what the contrast can bear. |
| `threshold` | Divides ink from paper: `Auto` (Otsu, 1979), `Level`, or `Adaptive` (Sauvola and Pietikäinen, 2000). |
| `field` | The result: one number a pixel, greater than zero for ink, whose size says how far the pixel is from the edge. The preview is its bitmap, `Field::mask`. |
| `contour` | Follows the edge between ink and paper to a fraction of a pixel (marching squares): closed outlines, holes running the other way. |
| `fit` | Fits the fewest lines and cubic Béziers to a string of points within a tolerance, with corners where no smooth curve passes. One cubic is fitted as in Schneider (Graphics Gems, 1990); the joints are chosen by a search for the fewest pieces, as in Plass and Stone (SIGGRAPH 1983); corners are put where the lines of the straight runs either side cross, an idea from Selinger's description of Potrace (2003). A corner of an outline lies no further beyond its points than the tolerance and what a picture loses of a point that sharp, rounded off or faded; where the sides' lines cross further out, as at the round end of a pen stroke, the corner is brought back. The tolerance holds both ways: every curve is sampled and must keep within it of the points, and none may leave or reach a corner turned back against its side. A closed path that still crosses itself has each stretch between two corners where it crosses drawn as straight lines through its points, thinned and then through every one; only if that still crosses does the corner nearest the crossing give way. |
| `crossing` | Finds where a fitted contour crosses itself, folds back on itself, or crosses another, and whether a point lies inside a contour (Sunday's winding-number test). Contours are flattened to a fiftieth of the tolerance and their edges dropped into a uniform grid, so that only edges near each other are compared (Ericson, *Real-Time Collision Detection*, 2005, chapter 7). Between two contours a touch is not a crossing; where a corner of one lies exactly on the other, the path either side of it says which it is. |
| `outline` | The outline trace in one call: threshold, cleanup, contours, fitting, millimetres. Outlines and holes that would cross one another once fitted, or that would lie one inside another otherwise than their traced points do (a speck wrapped by a letter, a hole left outside its outline), are drawn plainer, the smaller first, so no filled layer overlaps itself: xTool Studio fills by the even-odd rule, where an overlap is cut out. An outline running the wrong way, which is no shape, is left out before any of that. |
| `centreline` | The centreline trace in one call: the ink is thinned to lines a pixel wide (Zhang and Suen, 1984), read as strokes between ends and meeting places, and each stroke is moved to the middle of its ink before it is fitted. |

Everything is written here, from the papers named. Nothing is taken from
potrace or any other project.

The same picture gives the same artwork on every platform: angles and powers
come from `libm`, and nothing depends on the order of a hash map or a thread.

## Interfaces

- In: an `ember_core::raster::Picture`, the size it is to be engraved at,
  and optionally the smallest feature worth keeping (the larger side of
  `LaserModule::effective_spot`).
- Out: `ember_core::vector::VectorArt` in millimetres, with a report of what
  was found. Outlines go in a `FillEngrave` layer using the non-zero winding
  rule, holes running the opposite way to their outline; centrelines go in a
  `Score` layer, each stroke a path of its own, strokes that meet ending at
  one point.
- `trace_field` and `trace_field_centreline` take a picture that has already
  been thresholded, so that an interface can show the bitmap, let a person
  move the level, and trace what was shown.

## What it does not do well

Recorded so that nobody is surprised, and measured by the round-trip suite:

- **A hard-edged bitmap** is known to half a pixel, and is traced to two
  thirds of one. A sharp tip in such a picture can land a pixel off.
- **Centrelines where the pen is wide for the drawing.** The middle of the
  ink is not the path of the pen where strokes meet at a sharp angle (the
  points of M, N, V and W) or where a stroke ends within a pen's width of a
  corner: those are rounded or lost. Corners on the diagonal are rounded
  within the pen's own width.
- **A faint line in a grainy photograph.** The blur that quietens the
  grain widens a line only a few pixels across: a 0.35 mm pencil line of
  3.5 pixels measures up to 0.2 mm wider than it is, and comes back in
  up to two and a half times the lines and curves it was drawn with
  instead of twice.
- **Flattening filled artwork.** A solid area that fills more than three
  quarters of a tile is taken for background and comes out hollow, and a
  desk around a page is flattened as if it were paper: straighten first.
- **Straightening.** Four corners give the page's shape as it appears,
  not as it is: unless the true shape is given, a page seen well from
  one side comes out up to a tenth too wide or too high. A page is only
  found where the desk shows along all four of its sides and differs
  from it in tone; otherwise none is reported and the corners must be
  picked. The outermost two pixels of a straightened page, part page
  and part desk, are best made background (`page::trimmed`), which
  loses any artwork that runs to the very edge of the sheet.
- **The minimum-feature check** measures in whole pixels, and forgives
  half a pixel: a stroke is reported when it is narrower than the minimum
  by half a pixel or more, so a picture needs a pixel and a half to the
  minimum feature to be checked at all (the report says when it has
  not). A point sharper than 60 degrees is reported at its tip; a
  square corner is not. A line or gap of half a pixel may already be
  gone, or a pixel wide, at the threshold. Thickening grows the ends of
  a line with its sides and rounds its corners by a pixel or so, and the
  edge it makes is a pixel's edge, not a smoothed one. The check holds
  about 32 bytes for every pixel while it runs.
- **Multi-tone tracing** is for artwork in flat tones. A band of a middle
  tone three pixels wide or less between a stronger tone and a weaker
  one is taken for a soft edge and lost. Neighbouring layers are fitted
  separately and can overlap or part by up to twice the tolerance, a
  few hundredths of a millimetre. A gradient or a photograph has no
  layers to find: that is `ember-photo`.
- **Speed.** A 512-pixel logo takes a quarter of a second, most of it in
  the search for the fewest curves round large
  circles. A 12-megapixel photograph of a drawing is flattened and
  traced in about a second in a release build, and `tests/budget.rs`
  holds that to 5 s to make ready and 10 s a trace. Nothing has been
  done for speed beyond that, and the minimum-feature check and the
  multi-tone trace have no budget of their own.
- **Shapes narrower than the tolerance.** Where a curve cannot be fitted without crossing the path somewhere else, as in a spike or a bar a pixel or two wide, or where two corners land a fraction of a pixel apart in the wrong order, that stretch is drawn as straight lines through the traced points: no loop, but more segments than the fewest.
- **Which side is the ink** is `Ink::Dark` unless told; `source::suggest_ink`
  guesses from the picture's edge and is wrong for a page on a dark desk.

## Rules

- The algorithms are written here. Do not copy code from potrace or any other
  GPL project; implementing a published algorithm from its paper is fine.
- Third-party crates for plumbing only, and ask before adding one. In use:
  `libm`, `serde`.

## Done when

Outline and centreline tracing pass the round-trip suite of brief section 7:
rasterize the traced vector and compare it with the input, with the overlap
above a threshold, the node count below a budget and corners within a
tolerance. `tests/roundtrip.rs` is that suite; `ember-fixtures` supplies the
shapes with their ground truth and the reference rasterizer.

| Fixtures | Overlap at least | Corners within | Lines and curves |
|---|---|---|---|
| Clean shapes (`shapes/*` but `thin-lines`) | 99.7% | 0.03 mm (a third of a pixel) | at most twice the true artwork's |
| A noisy colour logo | 99.5% | 0.03 mm | the same |
| The same as JPEGs of quality 40 to 75 | 99% | 0.06 mm | the same |
| Hard-edged bitmaps | 98.5% | 0.12 mm | the same |
| A pen drawing, as centrelines | 98% | 0.02 mm for square corners along the page; 0.3 mm on the diagonal and where strokes join at 45 degrees | the same |
| Lettering with a 0.3 mm pen, and with a 1.2 mm pen | 92%, 94% | not measured | the same |
| A pen drawing in shadow, flattened | 97.5% | not measured | the same |
| A faint pencil drawing in grain, flattened | 94% | not measured | at most two and a half times |
| A pen drawing photographed at an angle, straightened from picked corners and from found ones, then flattened | 96.5% | 0.1 mm for square corners; 0.3 mm on the diagonal | the same |
| The corners of its page, as found | | a tenth of a pixel | |
| Bars and gaps of 0.8 to 0.1 mm, checked for a 0.3 mm laser | | the thin ones found and no others; thickened, every bar and gap traces at 0.3 mm or more, within half a pixel | |
| Artwork in three tones with soft edges, each layer against the tone as drawn | 99.2% | not measured | at most twice the true artwork's, layer by layer |
| A two-tone logo asked for three tones | 99.7% for the black layer; the other two empty | | |
