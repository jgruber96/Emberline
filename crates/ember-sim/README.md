# ember-sim

The burn preview, the calibration cards and the logbook (brief sections 4.5
and 4.6).

**Status: built** in Phase 1 by workstream 5 on branch `ws-sim`: the burn
preview (`preview`), the cards' lettering (`lettering`, `screen`), the four
calibration cards (`card`), reading a grey ramp back (`readback`) and the
logbook's format (`logbook`). `emberline-cli sim` reaches all of it.
`PLAN.md` says what is not done.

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
  the `Material` (its `burn_result`), and the laser module's effective spot;
  for a read-back, a `Picture` of the burned card.
- Out: preview images as `ember_core::raster::RgbImage`; cards as `BurnRaster`
  and `VectorArt`; tone curves as `ember_core::tone::ToneCurve`.
- Logbook files use the document wrapper of `ember_core::json`.

## What is already there

Built in Phase 0.5, shared, and not to be written again here:

- **The actual output file.** The `sim` subcommand reads what another
  subcommand wrote with `io::read_burn` (a PNG, with its line interval) and
  `io::read_art` (an SVG), so the preview is rendered from the file that
  goes to Studio, as brief section 4.5 asks.
- **Pictures in and out.** `io::read_picture` reads the photo of a burned
  card, upright, and `Picture::luminance` is its crossing to linear light.
  A preview is written with `io::write_picture`; an `RgbImage` becomes a
  `Picture` with `.into()`.
- **Cards go out like any other artwork**, through `io::write_burn` and
  `io::write_art`. `ember_export::calibration` is a small example of test
  artwork built from the shared types. The line-interval card chooses from
  `LineInterval::all_offered`: whole lines per cm from 10 to 300.
- **The do-not-laser list** is `ember_core::safety`; `Material::do_not_laser`
  is the lookup, if a card or a logbook entry should carry the warning.
- **Maths.** `libm` for anything beyond arithmetic and square roots;
  `cargo clippy` refuses the standard library's.
- **What is known of Studio's bitmap modes**, "Passthrough" among them, is
  in `docs/xtool-facts.md`.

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
