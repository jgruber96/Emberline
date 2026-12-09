# ember-export

The files Emberline hands over: SVG and PNG for xTool Studio, and in Phase 2
the job sheet (brief section 4.7).

**Status: the two writers are built (Phase 0.5); the job sheet is not (Phase
2).** This is a shared crate, like `ember-core`: the Phase 1 workstreams use
it and do not change it. If it lacks something, stop and describe what.

```rust,no_run
use ember_core::raster::{BurnRaster, Picture};
use ember_core::vector::VectorArt;
use ember_export::{png, svg};

fn hand_over(art: &VectorArt, raster: &BurnRaster, preview: &Picture) -> ember_core::Result<()> {
    svg::write_file("name.svg", art)?; // vector artwork
    png::write_burn_file("photo.png", raster)?; // the raster for the laser
    png::write_picture_file("preview.png", preview)?; // a picture to look at

    // And back again, for the next step or for the preview.
    let _art: VectorArt = svg::read_file("name.svg")?;
    let _raster: BurnRaster = png::read_burn_file("photo.png")?;
    Ok(())
}
```

## SVG, from `VectorArt`

`svg::write` gives the text of the file; `svg::write_file` saves it.

- **Millimetres on the root and a viewBox that matches**: one unit of the
  drawing is one millimetre.
- **Paths only**: the root element and `path` elements, nothing else. No
  text, groups, styles or transforms. One `Path` of the artwork, holes
  included, is one `path` element.
- **One colour per layer, as the colour of the line.** xTool Studio sorts
  imported vectors into layers by the colour of their lines and has eight
  preset colours (`docs/xtool-facts.md`). Every path carries its layer's
  colour as `stroke`; a filled layer has it as `fill` too, a scored layer has
  `fill="none"`. The colours are `svg::LAYER_COLORS`, taken in order by the
  layers that have artwork: black, red, blue, green, yellow, cyan, purple,
  orange. A ninth layer is refused.
- **Four decimals**, a tenth of a micrometre. The artwork is rounded to that
  first and checked with `VectorArt::validate` second, so nothing invalid is
  written and what is checked is exactly what is written.
- Layers and paths with nothing to draw are left out.
- Each path names its layer in a `data-layer` attribute, for reading back.

## PNG, from `BurnRaster`

`png::write_burn` gives the file's bytes; `png::write_burn_file` saves it.

- **Exact pixel size**: one pixel of the raster is one pixel of the file.
- **Black means laser on.** A `BurnRaster` says what the laser does; the
  file says it as an image for engraving does.
- **One bit a pixel for dithered output**; eight for power-modulated output,
  where black is full power.
- **The resolution is written into the file**, as whole pixels per metre.
  Every interval Emberline offers is a whole number of them (125 lines per
  cm is 12 500). A pitch that is not is refused, not rounded: a rounded
  resolution is a file that claims a size it does not have.
- Nothing about colour is written, so no importer has a reason to adjust
  values that are instructions to a laser.

`png::write_picture` writes any `Picture` as an ordinary PNG marked as sRGB:
previews, and anything else meant to be looked at.

## Reading back

`svg::read` and `png::read_burn` read the two files above back into the
types they were written from, so that one subcommand's output can be the
next one's input, and so that the preview can be made "from the actual
output file" (brief section 4.5). They read Emberline's own files and
nothing else: `svg::read` is not an SVG importer, and takes only the form
`svg::write` makes. Other people's image files are `ember-import`'s.

## The export contract

Brief section 7: "Every SVG parses, declares millimetres, contains only
paths, and has the stated physical size. Every PNG has the stated pixel size
and resolution."

- `svg::inspect` and `png::inspect` are the checks: each reads a file whole,
  refuses one that breaks the contract with the reason, and otherwise says
  what is in it (size, layers and their colours; pixel size, layout and
  resolution). Use them in tests of anything that writes a file.
- `tests/contract.rs` holds the contract against every fixture that knows
  the artwork it was drawn from, and checks each file a second way that
  shares nothing with this crate's reader: a scan of the text for tags, and
  the fixtures' rasterizer drawing what was written and what was read back.
- The SVG reader is this crate's own (`src/xml.rs`), written from the XML
  specification rather than to suit the writer, because an XML parser from
  elsewhere is outside the dependencies the brief allows.
- The readers may be handed any file, so they have limits no file Emberline
  wrote meets, and refuse what passes them: elements nested 32 deep, 64
  attributes on one element, 8 layers, 64 MB of SVG; a gibibyte of pixels
  in a PNG, and a PNG too short for the picture it claims.
- `svg::read` and `svg::inspect` refuse an attribute that could change how
  the file is drawn (`transform`, `style`, `fill-rule` and the like), and a
  path with no data. An `id` or a `data-` attribute is passed over.
- Checked once outside the repository, on 2026-12-08: .NET's XML parser read
  four fixture SVGs as well-formed, and Microsoft Edge drew three of them to
  within a third of a grey level, on average, of the fixtures' own pictures
  of the same artwork, holes and nested shapes included.

## Calibration artwork

`calibration::square`, `layer_swatches` and `raster_square` make the test
files the brief asks for, to settle on the owner's own copy of Studio what
its documentation leaves open: whether an SVG lands at its size (the 100 mm
square of section 4.7), whether a multi-colour SVG is split into layers by
colour (open question 3), and whether a PNG lands at the size its recorded
resolution says (open question 7). `emberline-cli export calibration` writes
them.

## Saving

`save(path, bytes)` writes a file whole or not at all: to a temporary file
beside the destination, then renamed onto it. A failure part of the way
leaves the old file or none, never half of one for Studio to open. The
bytes are handed to the disk before the rename. Saves from several threads
at once, to one path or to many, do not disturb each other. The `*_file`
functions above all go through it.

## Not built yet: the job sheet

A PDF or printable page with the thumbnail, physical size, placement, rotary
mode and object dimensions, module, and the settings to enter in Studio, with
logbook settings marked as proven and generic starting points marked as
untested. It is Phase 2's, and so is exporting a whole job in one step.

## Interfaces

- In: `ember_core::vector::VectorArt`, `ember_core::raster::BurnRaster`,
  `ember_core::raster::Picture`.
- Out: file text or bytes, or a saved file.
- Engine crates produce those types and never write files themselves; the
  command line and the app call this crate.

## Rules

- Image encoding and PDF writing may use third-party crates (plumbing); ask
  before adding any other dependency. In use: `png`.
- When a fact about how Studio reads a file matters, look it up in xTool's
  current documentation and record the source in `docs/xtool-facts.md`. What
  this crate relies on is there, with what is still only assumed.
