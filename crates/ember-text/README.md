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

## Rules

- Font file parsing may use a third-party crate (plumbing); layout, outline
  conversion and text on a path are written here. Ask before adding any
  dependency.

## Done when

Straight, arced and batch names export as valid path-only SVG (brief section
8).
