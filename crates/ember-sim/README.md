# ember-sim

The burn preview, the calibration cards and the logbook (brief sections 4.5
and 4.6).

**Status: empty.** Built in Phase 1 by workstream 5 on branch `ws-sim`.

## Scope

- Burn preview: a predicted picture of the finished piece, rendered from the
  actual output and the material.
  - Light-burning and dark-burning materials both rendered correctly.
  - Dots drawn at the real spot size with overlap, so mid-tone darkening and
    lost fine detail show honestly.
  - The data for a side-by-side comparison of two dither methods or two line
    intervals.
- Calibration cards, as ready-to-burn artwork that prints its own labels: a
  grey ramp (dithered and grayscale), a dither-method comparison, a
  line-interval comparison, and a text and line-width legibility card.
- Reading a card back: from a photo of the burned grey ramp, or the first and
  last distinguishable steps, to the material's tone curve and dot-gain value.
- The logbook: one entry per material, module and operation, holding power,
  speed, line interval, passes, the tone curve, notes and a photo of the
  result, stored as plain JSON plus images in a folder the owner can back up.

## Not in scope

The 3D view itself (the app draws it from this crate's data), writing the
final export files (`ember-export`), and anything with a user interface.

## Interfaces

- In: `ember_core::raster::BurnRaster` or `ember_core::vector::VectorArt`,
  the `Material` (its `burn_result`), and the laser module's effective spot.
- Out: preview images as `ember_core::raster::RgbImage`; cards as `BurnRaster`
  and `VectorArt`; tone curves as `ember_core::tone::ToneCurve`.
- Logbook files use the document wrapper of `ember_core::json`.

## Rules

- First check xTool's current documentation for what Studio's built-in
  material test covers, and record the finding in `docs/`, so the cards do not
  duplicate it.
- The preview is a model, not a promise; the interface says so once.
- The algorithms are written here; third-party crates for plumbing only, and
  ask before adding one.

## Done when

The preview renders both burn types, the cards generate, and reading a ramp
back yields a tone curve (brief section 8).
