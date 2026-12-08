# Facts about xTool Studio and the S1

Every fact about xTool's software or machine that Emberline's code relies on,
with where it was read. `CLAUDE.md` rule 4: such facts are looked up in
xTool's current support documentation and recorded here, never taken from
memory. Add an entry before writing code that depends on one.

Figures for the owner's own machine (working area, spot sizes, riser, rotary
ranges) are in section 2 of [`brief.md`](brief.md) and live in the machine
profile, where each can be edited.

## Sourced

### Line density is stated as "lines per cm"

- **Fact.** xTool's software states the density of engraving scan lines as
  "Lines per cm": "the amount of line the machine is burning back and forth
  in actual one centimetre of an area". The setting applies to "Bitmap
  Engrave and Vector Engrave on all models except Bitmap Engrave of xTool F1
  and F1 Ultra".
- **Source.** xTool Support Center, "How to Set "Lines per cm"?",
  <https://support.xtool.com/article/591>, marked "Updated Jan 21,2025"; read
  on 2026-12-08.
- **Limits of the source.** The article is tagged xTool Creative Space, the
  former name of xTool Studio, and does not name Studio. It does not mention
  the S1. It gives no allowed range and does not say whether the value must
  be a whole number; its examples run from 10 to 300.
- **Used by.** `ember_core::units::LineInterval`, which stores the spacing in
  millimetres and converts to and from lines per cm
  (`from_lines_per_cm`, `lines_per_cm`). Nothing yet restricts the value to
  what the software accepts.

## Assumed, not yet sourced

Nothing in Phase 0 depends on these being right, but later work will. Each
needs a source here, or a test on the real machine in Phase 3, before code
relies on it.

| Assumption | Where it shows | Needed by |
|---|---|---|
| Raster scan lines run along the machine's X axis, so the spacing between lines is across Y. | `LaserModule::spot_matched_interval` takes the spot's extent along Y. | photo, preview |
| In an image sent for engraving, darker means more laser. The brief's inversion rule (section 3) implies it. | `BurnRaster` is in burn terms; export will write black for laser on. | export |
| The range of lines per cm the software accepts for the S1, and whether it must be a whole number. | not enforced | photo, export |
| The resolution recorded in a PNG is what Studio uses to size it on the canvas. | brief 4.7 says to write it; unverified | export |
| Whether Studio splits an imported multi-colour SVG into layers by colour (brief open question 3). | `VectorLayer`, one colour per layer on export | export |
| What Studio's built-in material test covers (brief 4.6). | not used yet | preview and calibration |
