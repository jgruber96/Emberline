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
  dimensions and the rotary's ranges.

## Not in scope

The 3D view of the wrapped design (`ember-sim` and the app), writing files
(`ember-export`), and anything with a user interface.

## Interfaces

- In: `ember_core::object::ObjectShape`, the design size, the
  `MachineProfile` (working area, riser, rotary ranges), and artwork as
  `VectorArt` or a raster.
- Out: warped artwork of the same types, and reports as plain data that the
  command line and the app can show.

## Rules

- Derive the taper maths in `docs/geometry.md` with worked examples, then test
  against those examples.
- The algorithms are written here; third-party crates for plumbing only, and
  ask before adding one.

## Done when

Cylinder, taper and fit checks pass hand-computed cases, and a forward warp
followed by its inverse returns the original within a tenth of a pixel (brief
section 7).
