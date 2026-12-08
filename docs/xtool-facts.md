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

## Open: must lines per cm be a whole number?

The source above does not say, and the answer decides which line intervals
Emberline may offer.

- `LineInterval` accepts any positive spacing. 0.08 mm is 125 lines per cm;
  0.06 mm, the shorter side of the blue module's spot, is 166.67; and
  0.03 mm, the infrared module's spot and so the interval
  `spot_matched_interval` gives for it today, is 333.33.
- If the software takes whole numbers only, 166.67 cannot be entered. It
  would engrave at 166 or 167, and the image, made for 166.67, would be
  resampled by the software: the one thing brief section 4.2 says must not
  happen.
- 333.33 raises a second question, the range: the article's examples stop at
  300, and it gives no limit.
- A PNG has a limit of its own, of the same kind. It records resolution as a
  whole number of pixels per metre (the `pHYs` chunk of the PNG
  specification holds integers). That is exact for every whole number of
  lines per cm (125 is 12 500 pixels per metre) and not for 166.67, which is
  16 666.67. `LineInterval::pixels_per_metre` says so.

**To settle it:** find the allowed values in xTool's documentation for Studio
and the S1, or try a fractional value and one above 300 in the software, and
record the result here. Until then, offer only intervals that are whole lines
per cm and within the article's examples. Nothing in `ember-core` enforces
that yet; it is listed in `PLAN.md` for the owner.

## Assumed, not yet sourced

Nothing in Phase 0 depends on these being right, but later work will. Each
needs a source here, or a test on the real machine in Phase 3, before code
relies on it.

| Assumption | Where it shows | Needed by |
|---|---|---|
| Raster scan lines run along the machine's X axis, so the spacing between lines is across Y. | `LaserModule::spot_matched_interval` takes the spot's extent along Y. | photo, preview |
| In an image sent for engraving, darker means more laser. The brief's inversion rule (section 3) implies it. | `BurnRaster` is in burn terms; export will write black for laser on. | export |
| The range of lines per cm the software accepts for the S1 (whether it must be a whole number is the open question above). | not enforced | photo, export |
| The resolution recorded in a PNG is what Studio uses to size it on the canvas. | brief 4.7 says to write it; unverified | export |
| Whether Studio splits an imported multi-colour SVG into layers by colour (brief open question 3). | `VectorLayer`, one colour per layer on export | export |
| What Studio's built-in material test covers (brief 4.6). | not used yet | preview and calibration |
