# ember-export

The files Emberline hands over: SVG, PNG and the job sheet (brief section
4.7).

**Status: empty.** Built in Phase 2, by the integration session, after the six
Phase 1 workstreams are merged.

## Scope

- SVG for vector work: millimetre units on the root element, a viewBox that
  matches, paths only, no text objects, no embedded fonts, no filters, and one
  colour per intended Studio layer.
- PNG for raster work: exact pixel dimensions for the machine grid, 1-bit for
  dithered output, with the resolution written into the file so Studio sizes
  it correctly.
- The job sheet, as a PDF or printable page: thumbnail, physical size,
  placement, rotary mode and object dimensions, module, and the settings to
  enter in Studio, with logbook settings marked as proven and generic starting
  points marked as untested.

## Not in scope

Producing the artwork (the other engine crates), and anything with a user
interface.

## Interfaces

- In: `ember_core::vector::VectorArt`, `ember_core::raster::BurnRaster`, and
  the `Job` with its `MachineProfile`.
- Out: file bytes.
- A `BurnRaster` says what the laser does, so it is written with black meaning
  laser on, and its `pitch` becomes the file's resolution.

## Rules

- Image encoding and PDF writing may use third-party crates (plumbing); ask
  before adding any dependency.
- When a fact about how Studio reads a file matters, look it up in xTool's
  current documentation and record the source in `docs/`.

## Done when

The export contract of brief section 7 holds: every SVG parses, declares
millimetres, contains only paths and has the stated physical size; every PNG
has the stated pixel size and resolution.
