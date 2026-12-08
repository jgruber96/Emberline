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

Decoding image files, writing SVG (`ember-export`), fitting the result to an
object (`ember-geom`), and anything with a user interface.

## Interfaces

- In: `ember_core::raster` images, the intended physical size, and the laser
  module's effective spot (`LaserModule::effective_spot`).
- Out: `ember_core::vector::VectorArt` in millimetres. Outlines go in
  `FillEngrave` layers using the non-zero winding rule, holes running the
  opposite way to their outline; centrelines go in `Score` layers.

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
