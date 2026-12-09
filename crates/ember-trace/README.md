# ember-trace

Raster to clean vector, for logos, clip art, silhouettes and hand drawings
(brief section 4.1).

**Status: empty.** Built in Phase 1 by workstream 1 on branch `ws-trace`.

## Scope

- Background removal and flattening of uneven lighting on photographed paper.
- Perspective correction for drawings photographed at an angle: a four-corner
  pick, with automatic page detection as a first guess.
- Thresholding, global and adaptive, and a cleanup pass that removes specks
  smaller than the laser can reproduce.
- Outline trace: filled shapes with smooth Bézier curves, sharp corners kept
  sharp, node count kept low.
- Centreline trace: single-stroke paths down the middle of pen lines, for
  drawings and handwriting that should be scored, not filled.
- Multi-tone trace: 2 to 4 grey levels as separate layers, each for a
  different power setting.
- Minimum-feature check: strokes and gaps thinner than the laser can hold on
  the chosen material, with one step to thicken them.

## Not in scope

Decoding image files (`ember-import`), writing SVG (`ember-export`), fitting
the result to an object (`ember-geom`), and anything with a user interface.

## Interfaces

- In: an `ember_core::raster::Picture` or the rasters in it, the intended
  physical size, and the laser module's effective spot
  (`LaserModule::effective_spot`).
- Out: `ember_core::vector::VectorArt` in millimetres. Outlines go in
  `FillEngrave` layers using the non-zero winding rule, holes running the
  opposite way to their outline; centrelines go in `Score` layers.

## What is already there

Built in Phase 0.5, shared, and not to be written again here:

- **The picture.** The `trace` subcommand reads its input with
  `io::read_picture`, which gives a `Picture`: a PNG or a JPEG, 8 or 16 bits,
  grey or colour, with or without alpha, already the right way up.
  `Picture::luminance` is the crossing to linear light, and `alpha` and
  `luminance_over` are there for a logo on a transparent background.
- **The file.** The subcommand writes the result with `io::write_art`:
  millimetres, paths only, one colour per layer. An SVG holds at most eight
  layers that have artwork.
- **In tests.** `ember_export::svg::write` and `svg::inspect` hold a result
  to the export contract without touching a disk. `ember_fixtures::jpeg::encode`
  turns any fixture into a JPEG at a chosen quality, for clip art with JPEG
  artifacts.
- **Maths.** `libm` for anything beyond arithmetic and square roots;
  `cargo clippy` refuses the standard library's.

## Rules

- The algorithms are written here. Do not copy code from potrace or any other
  GPL project; implementing a published algorithm from its paper is fine.
- Third-party crates for plumbing only, and ask before adding one.

## Done when

Outline and centreline tracing pass the round-trip suite of brief section 7:
rasterize the traced vector and compare it with the input, with the overlap
above a threshold, the node count below a budget and corners within a
tolerance. `ember-fixtures` supplies the shapes with their ground truth and a
reference rasterizer.
