# ember-text

Names and text, as outlines (brief section 4.3).

**Status: empty.** Built in Phase 1 by workstream 4 on branch `ws-text`.

## Scope

- Any installed or bundled font, converted to outlines. xTool Studio cannot
  reliably parse SVG text objects, so text always leaves here as paths.
- Straight, arced and circular text; letter spacing; monograms.
- A small set of bundled fonts under the SIL Open Font License only, so the
  result is the same on Windows and macOS, with each licence recorded in the
  repository.
- Batch names: from a pasted or imported list, one file per name or one sheet
  with all of them laid out, each fitted to a set width.

## Not in scope

Writing SVG (`ember-export`), fitting text to an object (`ember-geom`), and
anything with a user interface.

## Interfaces

- In: text, a font, and layout parameters in millimetres.
- Out: `ember_core::vector::VectorArt` in millimetres, in `FillEngrave`
  layers using the non-zero winding rule. Quadratic font curves are raised to
  cubics with `Contour::quad_to`.

## What is already there

Built in Phase 0.5, shared, and not to be written again here:

- **The file.** The `text` subcommand writes its result with
  `io::write_art`: millimetres on the root, a matching viewBox, paths only,
  one colour per layer. That is the "valid path-only SVG" of this crate's
  "done when"; in tests, `ember_export::svg::write` and `svg::inspect` hold
  a result to it without touching a disk. One file per name is one call per
  name; `io::report` lists what was written.
- **Maths.** `libm` for text on arcs and circles: results must be the same
  on every platform, and `cargo clippy` refuses the standard library's.
- **Fitting to an object** is not this crate's: geometry makes a `Warp` and
  applies it to vector artwork.

## Rules

- Font file parsing may use a third-party crate (plumbing); layout, outline
  conversion and text on a path are written here. Ask before adding any
  dependency.

## Done when

Straight, arced and batch names export as valid path-only SVG (brief section
8).
