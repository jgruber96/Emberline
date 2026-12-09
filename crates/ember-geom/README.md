# ember-geom

Geometry that is aware of the object: flat pieces, cylinders and tapered
tumblers (brief section 4.4).

**Status: empty.** Built in Phase 1 by workstream 3 on branch `ws-geom`.

## Scope

- Flat: size and placement on the bed, and a margin check against the working
  area.
- Cylinder: from diameter or circumference, the wrap as a percentage and in
  degrees, a warning past a configurable maximum (default 40 percent of the
  circumference), and keeping clear of a handle zone if one is defined.
- Tapered tumbler, from top diameter, bottom diameter and the height between
  them:
  - chuck mode: every row turns through the same angle, so each row is
    pre-scaled by reference diameter over local diameter;
  - roller mode: report the tilt and the end-to-end height difference so the
    object can be levelled;
  - the focus error across the design height, with a warning past a threshold.
- Fit check: does the object, on the chosen rotary mode, clear the module with
  this riser, and which base plate position to use. The measured rotary stack
  heights and base plate clearances are inputs, because they are not yet
  measured (brief section 10).
- Rotary mode advisor: roller, chuck, sphere or ring, from the object's
  dimensions and the rotary's ranges. Spheres and rings are not in version 1
  (the owner, 2026-12-08): the advisor may name those modes, and no shape,
  fit check or warp is built for them.

## Not in scope

The 3D view of the wrapped design (`ember-sim` and the app), resampling a
photo (`ember-photo` applies the warp this crate makes), reading and writing
files (`ember-import`, `ember-export`), and anything with a user interface.

## Interfaces

- In: `ember_core::object::ObjectShape`, the design size, the
  `MachineProfile` (working area, riser, rotary ranges), and vector artwork
  as `VectorArt`.
- Out: every correction as an implementation of `ember_core::warp::Warp`;
  warped `VectorArt`; and reports as plain data that the command line and
  the app can show.

## What is already there

Built in Phase 0.5, shared, and not to be written again here:

- **The warp's shape.** `ember_core::warp::Warp`: two pages in millimetres,
  the design (as it should look on the object) and the output (what the
  machine is given), with `design_point(output)`, its inverse
  `output_point(design)` and the size of each page. `Identity` is the flat
  job and the pattern to follow. The trait's documentation says what an
  implementation promises; the brief's round-trip test (a tenth of a pixel)
  is one of the promises.
- **A photo is not warped here.** `ember-photo` takes the warp and applies
  it in its one resample, so nothing is resampled twice. This crate warps
  vector artwork itself, point by point through `output_point`, after
  subdividing curves finely enough.
- **Maths.** `libm` for trigonometry: results must be the same on every
  platform, and `cargo clippy` refuses the standard library's.
- **Files.** The `geom` subcommand reads artwork with `io::read_art` and
  writes it with `io::write_art`.
- **What xTool documents about the rotary** is in `docs/xtool-facts.md`,
  "The rotary on the S1". Which way of the canvas runs around the object is
  an inference there, not a statement of xTool's: have the owner confirm it
  before the maths depends on it.

## Rules

- Derive the taper maths in `docs/geometry.md` with worked examples, then test
  against those examples.
- The algorithms are written here; third-party crates for plumbing only, and
  ask before adding one.

## Done when

Cylinder, taper and fit checks pass hand-computed cases, and a forward warp
followed by its inverse returns the original within a tenth of a pixel (brief
section 7).
