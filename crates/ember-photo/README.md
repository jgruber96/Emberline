# ember-photo

Continuous tone to laser dots (brief section 4.2).

**Status: empty.** Built in Phase 1 by workstream 2 on branch `ws-photo`.

## Scope

- Crop, rotate and subject isolation by a manual mask.
- The tone pipeline, in linear light: exposure, contrast, local contrast,
  sharpening sized to the output resolution, and the material's tone curve.
- **Resampling to the machine grid.** The output pixel pitch equals the
  layer's line interval, so one image pixel is one laser line and xTool Studio
  never resamples. This is the most important quality rule in the project.
- Dithering, every method written here and selectable: error diffusion
  (Floyd-Steinberg, Jarvis-Judice-Ninke, Stucki, Atkinson, Sierra), ordered
  (Bayer), a blue-noise mask, and line or dot halftone at a chosen angle and
  frequency.
- Dot-gain compensation.
- Grayscale output as the alternative to dithering.
- Automatic inversion from the material's burn result, with a manual
  override.

## Not in scope

Decoding image files, writing PNG (`ember-export`), the burn preview and the
calibration cards (`ember-sim`), automatic subject detection (a later phase),
and anything with a user interface.

## Interfaces

- In: `ember_core::raster` images, the design size, and from the job layer
  its `line_interval_mm` and `tone_curve`; from the material its
  `burn_result`.
- Out: `ember_core::raster::BurnRaster`, whose pixels say what the laser does
  (true or 255 is laser on) and whose pitch is the line interval.
- The grid is snapped only through `LineInterval::grid_size`. Inversion goes
  only through `BurnResult::mark_for_luminance`. Tone correction asks the
  curve for `ToneCurve::burn_for`. See `ember_core::tone` for the chain.

## Rules

- The algorithms are written here; third-party crates for plumbing only, and
  ask before adding one.
- A 45-megapixel photo must stay workable: preview at screen resolution, full
  resolution only on export.

## Done when

Every dither method passes the property tests of brief section 7 (mean tone
kept within a tolerance per region, output strictly 1-bit, deterministic for a
given seed, no directional artifacts beyond a measured limit for blue noise),
the machine-grid resample is exact, and the performance budget holds: a
full-resolution dither of a 45-megapixel image within a set time on the CI
runner.
