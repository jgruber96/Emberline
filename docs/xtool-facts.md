# Facts about xTool Studio and the S1

Every fact about xTool's software or machine that Emberline's code relies on,
with where it was read. `CLAUDE.md` rule 4: such facts are looked up in
xTool's current support documentation and recorded here, never taken from
memory. Add an entry before writing code that depends on one.

Figures for the owner's own machine (working area, spot sizes, riser, rotary
ranges) are in section 2 of [`brief.md`](brief.md) and live in the machine
profile, where each can be edited.

Every page below was read on 2026-12-08. The date after a page's title is the
"Updated" date the page shows. xTool Studio was formerly called xTool
Creative Space (XCS); a page that speaks of XCS is marked, because what it
says is evidence about Studio and not a statement about it.

This file has three parts: what is sourced, what xTool's documentation
leaves open (with the file that settles each on the owner's own copy of
Studio), and what is assumed.

## Sourced

### Line density is stated as "lines per cm"

- **Fact.** xTool's software states the density of engraving scan lines as
  "Lines per cm": "the amount of line the machine is burning back and forth
  in actual one centimetre of an area". The setting applies to "Bitmap
  Engrave and Vector Engrave on all models except Bitmap Engrave of xTool F1
  and F1 Ultra".
- **Sources.** xTool Support Center, "How to Set "Lines per cm"?",
  <https://support.xtool.com/article/591> (Jan 21, 2025), which is tagged
  XCS; and Studio's own page, "How to Set Lines per cm",
  <https://support.xtool.com/article/2428> (Sep 4, 2025), which says the
  same.
- **Limits of the sources.** Neither mentions the S1, gives an allowed
  range, or says whether the value must be a whole number. Their examples
  run from 10 to 300. The release notes ("xTool Studio & Creative Space
  Release Notes", <https://support.xtool.com/article/1773>, Nov 20, 2026)
  say version 1.7.30 added a custom line density for vector fill and bitmap
  engraving, without a range; the maximum of 800 that version 1.9.11
  brought is for the F1 Ultra, F2 and F2 Ultra, not the S1.
- **Used by.** `ember_core::units::LineInterval`, which stores the spacing in
  millimetres and converts to and from lines per cm (`from_lines_per_cm`,
  `lines_per_cm`), and the rule below.

### Emberline's rule meanwhile: whole lines per cm, from 10 to 300

This is the owner's decision of 2026-12-08, not a fact about Studio, and it
is here because it stands in for one that is missing (decision 20 in
[`decisions.md`](decisions.md)).

- Emberline offers only whole numbers of lines per cm, from 10 to 300: the
  values the pages above show. `LineInterval` still accepts any spacing.
- Why. A value that cannot be typed into Studio exactly is one Studio has to
  resample the image for, which is what brief section 4.2 says must not
  happen. And a PNG records its resolution as a whole number of pixels per
  metre (the `pHYs` chunk of the PNG specification holds integers): that is
  exact for every whole number of lines per cm (125 is 12 500) and not for,
  say, 166.67.
- What it changes. 0.08 mm is 125 lines per cm and is offered. 0.06 mm, the
  shorter side of the blue module's spot, is 166.67 and is not: the nearest
  offered is 167. 0.03 mm, the infrared module's spot, is 333.33: the
  nearest offered is 300, the finest there is.
- Where. `LineInterval::offered`, `all_offered`, `offered_lines_per_cm`,
  `is_offered`, `nearest_offered` and `check_offered` in `ember-core`.
  `Job::validate` refuses a layer whose interval is not offered, and
  `ember-export` refuses to write a PNG whose resolution it could not record
  exactly.
- **What would change it** is the first row of the table under "Open" below.

### Layers go by the colour of a vector's line, and there are eight colours

- **Fact.** Studio defines layers by the colours of vector lines, and has
  eight preset colours, of which the page names three: green, purple and
  yellow. An element that is imported or created is given a default layer
  automatically. The page's note says a layer does not itself hold settings:
  it selects the objects of one colour so that they can be given the same
  settings, and an object added later has to be given them again.
- **Source.** "Layer and Object List",
  <https://support.xtool.com/article/2532> (May 20, 2026).
- **Evidence from XCS.** "Layer Function Expert Trick: Differentiate Similar
  Colors for Complex Graphics Processing",
  <https://support.xtool.com/article/798> (Nov 16, 2023), lists the eight as
  black, red, orange, yellow, green, cyan, blue and purple, and says that an
  imported line whose colour is none of them is put on the closest matching
  layer, so that two similar colours can land on one layer.
- **Limits of the sources.** Neither page gives the colours' values. The
  Studio page speaks of the colour of the line and never mentions a fill.
  It does not say that the XCS page's list or its closest-match rule still
  holds.
- **Used by.** `ember_export::svg`: every path carries its layer's colour as
  its `stroke`, and a filled layer carries it as `fill` as well.
  `svg::LAYER_COLORS` are the plain forms of the eight names (black
  `#000000`, red `#FF0000`, blue `#0000FF`, green `#00FF00`, yellow
  `#FFFF00`, cyan `#00FFFF`, purple `#800080`, orange `#FF8000`). **Those
  values are Emberline's, not xTool's**; if the closest-match rule holds,
  values near enough to Studio's own will do, and whether they are near
  enough is in the table under "Open".

### The size of an imported SVG depends on a setting

- **Fact.** Studio has a setting, "DPI value for SVG import", under "Import
  Setting", that decides how large an SVG is drawn on the canvas. The page's
  example: a file exported at 72 DPI comes in at its original size with the
  setting at 72, and smaller with it at 96. Studio's settings also hold a
  choice of what to do with an oversized import: "Ask me every time",
  "Auto-scale it" or "Keep its size".
- **Sources.** "Import & Parse Vectors",
  <https://support.xtool.com/article/2520> (Feb 27, 2026); "xTool Studio
  Software Settings", <https://support.xtool.com/article/3407> (May 19,
  2026).
- **Limits of the sources.** Neither gives the default of either setting,
  and neither says what happens to an SVG that states its own size in
  millimetres, as Emberline's do. That is in the table under "Open".
- **Used by.** `emberline-cli export calibration`, whose instructions name
  the setting to change if the 100 mm square does not measure 100 mm.

### Text in an SVG is not shown; everything must be a path

- **Fact.** Studio does not display text that is in an SVG; xTool's advice
  for that, and for files that fail to open, is to convert every object to a
  path first.
- **Source.** "What should I do if I experience file import failures in
  Studio?", <https://support.xtool.com/article/2805> (Oct 19, 2026).
- **Used by.** `ember_export::svg` writes `path` elements and nothing else,
  as brief section 4.7 asks; this is xTool's own reason for it.

### An imported SVG that is engraved is filled in entirely (XCS)

- **Fact.** In XCS, an imported SVG processed as an engraving is filled in
  entirely; xTool's remedy is the "Subtract at overlap" function.
- **Source.** "What You Need to Know about the Combine Function on XCS",
  <https://support.xtool.com/article/570> (Sep 6, 2023).
- **Limits of the source.** The page is about XCS, and nothing found says
  whether Studio behaves the same way. As read, it does not say whether a
  single path with a hole in it, which is how Emberline writes a hole, is
  filled in too, or only shapes that lie over one another.
- **Used by.** Nothing depends on it. It is recorded because it bears on
  every name and logo Emberline exports: a letter "o" is a shape with a
  hole. `layers-filled.svg` from `export calibration` has a square with a
  hole in it, to find out (the table under "Open").

### The image files Studio imports

- **Fact.** PNG, JPG, JPEG, BMP, WEBP, TIF, TIFF, GIF and HEIC. xTool gives
  no limit on file size beyond what the computer can handle, and no limit in
  pixels.
- **Source.** article 2805, as above.
- **Used by.** `ember_export::png` writes PNG, which is on the list.

### Studio's own material test is a grid of power against speed

Brief section 4.6 asks for this to be looked up before the calibration cards
are designed, so that they do not duplicate it. The pages in this entry were
read on 2026-12-09.

- **Fact.** Studio has a "Material Test Array", under "Applications". From
  one element that is already on the canvas, "available for both bitmap and
  vector files", with its processing type and its other settings already
  chosen, it makes a grid of copies of that element: "The X columns
  represent power; here, you can set the maximum and minimum power, the
  number of columns in the array, and the spacing between columns. The Y
  rows represent speed", set the same way. The steps are equal. The grid
  comes labelled with its values and a title, grouped, and each cell can be
  changed after ungrouping. One page adds: "The available parameters vary
  depending on the device, such as power, speed, and number of passes.
  Select and set the parameters you wish to test." The result is judged by
  eye: "Each grid = one combination of power and speed."
- **What later versions added.** 1.5.8: bitmaps as well as vectors. 1.7.30:
  the title can be changed. 1.10: "Other Fixed Parameters", to see and edit
  the settings "outside the row and column variables, such as the number of
  passes". 1.11, under the heading of another machine, the xTool X1:
  "segment width, feathering jitter intensity, and feathering passes" as
  further parameters to test.
- **Reading a burned grid from a photo is not offered for the S1.** Since
  1.9, "Test Matrix Smart Analysis" photographs a burned array with the
  machine's own camera, recognises the power and speed of each cell and
  recommends cells. Its page lists the machines: "M2, P3, P2S, P2, F2, F2
  Ultra, F2 Ultra UV, F2 Ultra Single". It needs the internet.
- **Sources.** "Material Test Array",
  <https://support.xtool.com/article/2537> (Sep 4, 2025); "How to Perform an
  Array Test on a Material", <https://support.xtool.com/article/2400> (Sep
  4, 2025), which has the sentence about the available parameters; "How to
  Understand the Results of a Material Grid Test",
  <https://support.xtool.com/article/3389> (May 13, 2026); "Test Matrix
  Smart Analysis", <https://support.xtool.com/article/3816> (Sep 18, 2026);
  the release notes, <https://support.xtool.com/article/1773> (Nov 20,
  2026), and those of 1.11, <https://support.xtool.com/article/4157> (Nov
  20, 2026). The pages for the software under its former name say the same
  of the grid: <https://support.xtool.com/article/872> (Dec 30, 2024) and
  <https://support.xtool.com/article/1864> (Jan 2, 2025), both XCS.
- **Limits of the sources.** No page lists the parameters the S1 offers as
  the row and the column, and none says whether lines per cm can be one of
  them. None says what the array does with a bitmap in "Passthrough" mode.
- **What the array does not do**, on any reading of these pages: it repeats
  one image, so it cannot show one picture dithered several ways, nor a
  dithered image made afresh for each line interval, which is what a
  pre-dithered image needs if it is to be engraved pixel for pixel; it
  varies settings, not sizes, so it does not find the smallest text or the
  thinnest line a material holds; and it measures nothing, so it gives no
  tone curve.
- **Used by.** `ember_sim::card`. Emberline makes **no grid of power
  against speed**: Studio's array is that, and the owner finds a power and
  a speed with it first. Emberline's four cards are then burned at that one
  power and speed, and cover what the array does not:

  | Card | What it answers that the array does not |
  |---|---|
  | Grey ramp, dithered and in power | How dark each share of dots, or each level of power, comes out: the tone curve and the dot-gain value, read back from a photo. |
  | Dither methods | Which of Emberline's dithers suits the material: one picture, dithered each way, side by side. |
  | Line intervals | Which interval suits a raster: the same patches made afresh for each interval, one file each, since a dithered image is only right at the interval it was made for. |
  | Text and line widths | The smallest text, the thinnest line and the narrowest gap the material holds. |

- **Left open, and what settles each.**
  - *Can lines per cm be a row or a column of the array on the S1?* Opening
    the array's panel with the S1 connected shows it. If it can, the array
    also answers the question of the line interval for a **vector** fill,
    which is why Emberline builds no line-interval card for vector fills.
    For a raster the card is needed either way.
  - *Does the "Grayscale" bitmap mode send each pixel's grey level to the
    laser as power, unchanged?* The page on bitmap modes ("How to Set Bitmap
    Mode", <https://support.xtool.com/article/2432>, Sep 4, 2025) says of it
    only: "The darker the pixel, the deeper the craving" (the page's own
    spelling), that it is the default, and that xTool recommends it for the
    blue laser. The grey ramp in power is the card that shows it: engraved
    in that mode, its steps should come out as even, distinct tones, with no
    dots in them. This is the last row of the table under "Open" below,
    which speaks of "a greyscale card".
- This entry settles the last row of the table under "Assumed, not yet
  sourced" at the end of this file. The row is left where it is, because
  that table is shared between the workstreams; it can go when they are
  merged.

### Bitmap modes, and "Passthrough"

- **Fact.** Studio turns an image into dots itself, in one of seven modes:
  Grayscale (the default), Bayer, Floyd, Jarvis, Stucki, Sierra and
  Atkinson. Since version 1.10 there is another, "Passthrough": the software
  sends the image pixel by pixel with no processing, keeping a dither made
  in other software; it is for dithered black-and-white images only.
- **Sources.** "How to Set Bitmap Mode",
  <https://support.xtool.com/article/2432> (Sep 4, 2025), which does not yet
  mention Passthrough; "xTool Studio Desktop V1.10 Release Notes",
  <https://support.xtool.com/article/3996> (Nov 6, 2026), whose downloads
  are of version 1.10.15.
- **Limits of the sources.** The release note names no machines, so it does
  not say that the S1 has the mode, and it says nothing about lines per cm
  or size in connection with it.
- **Used by.** This is the mode Emberline's dithered PNG is made for:
  without it, Studio would process a second time an image that is already
  final. `emberline-cli export calibration` names the mode in its
  instructions. Whether the owner's copy has it for the S1 is in the table
  under "Open". Nothing was found about a mode that does the same for a
  greyscale image, which matters for power-modulated output (also in the
  table).

### The rotary on the S1: what is documented

- **Fact.** The rotary sits with its long edges parallel to the front and
  rear edges of the S1. With the S1 in LightBurn, the rotary axis is set to
  "Y Axis". The motor must face the S1's top right corner, or the engraving
  comes out mirrored or flipped. In chuck mode Studio needs the object's
  perimeter or diameter.
- **Sources.** "(xTool Studio) Use Rotary Attachment 2 (RA2) with xTool S1",
  <https://support.xtool.com/article/2884> (Nov 18, 2026); "Operate xTool S1
  with LightBurn", <https://support.xtool.com/article/1036> (Jun 11, 2024);
  "Troubleshooting Mirrored or Flipped Engravings using S1 with Rotary
  Attachment", <https://support.xtool.com/article/1929> (Jan 10, 2025, XCS).
- **Limits of the sources.** No page says which way of the canvas runs
  around the object. That the canvas's Y runs around it and its X along it
  follows from the three statements above, and is an inference, not
  something xTool states.
- **Used by.** Nothing yet. Workstream 3 (geometry) needs it, and should
  have the owner confirm the inference before the wrap and taper maths
  depend on it.

## Open: what the documentation does not say

Each of these is a question about the owner's own copy of Studio that no
page found answers. `emberline-cli export calibration -o <folder>` writes
four files that settle most of them in a few minutes; it prints what to look
for. **Write the answers here**, with the version of Studio they were found
on, and move the row to "Sourced".

| Question | What Emberline does meanwhile | What settles it |
|---|---|---|
| In the lines-per-cm field, is a fraction such as 166.67 accepted, and a value above 300? (Brief, open question 6.) | Offers whole numbers from 10 to 300 only (above). | Typing 166.67 and 333 into the field for the S1. |
| Does an SVG that states its size in millimetres land at that size, whatever "DPI value for SVG import" is set to? | Writes millimetres on the root and a matching viewBox (brief 4.7), and assumes yes. | `square-100mm.svg` should measure 100 mm by 100 mm. |
| Does Studio put each of Emberline's eight layer colours on a layer of its own? (Brief, open question 3.) | Uses the plain forms of the eight names xTool gives. | `layers-filled.svg` and `layers-scored.svg`: eight squares, eight layers. |
| Does a path with a fill and a line of the same colour import as a filled shape, on the layer of that colour? | Assumes yes. | `layers-filled.svg`. |
| Does a shape with a hole keep the hole when engraved as a fill? | Writes the hole as a second contour running the other way, and assumes yes. | The first square of `layers-filled.svg`, which has a hole. |
| Does an imported PNG land on the canvas at the size its recorded resolution says? (Brief, open question 7.) | Records the resolution (brief 4.7), and assumes yes. | `square-100mm.png` should measure 100 mm by 100 mm. |
| Does the owner's Studio have "Passthrough" for the S1, and does it engrave one pixel of the file as one dot when lines per cm matches the file? | Assumes so; a dithered PNG is useless otherwise. | The three fine patches of `square-100mm.png` engrave evenly if so, and show bands if the image was resampled. |
| How is a greyscale PNG engraved when it must not be dithered again (power-modulated output)? | Nothing depends on it yet. | Workstream 2 or Phase 2, with a greyscale card. |

## Assumed, not yet sourced

Later work relies on these. Each needs a source here, or a test on the real
machine in Phase 3, before code depends on it being right.

| Assumption | Where it shows | Needed by |
|---|---|---|
| Raster scan lines run along the machine's X axis, so the spacing between lines is across Y. | `LaserModule::spot_matched_interval` takes the spot's extent along Y. | photo, preview |
| In an image sent for engraving, darker means more laser. The brief's inversion rule (section 3) implies it. | `ember_export::png` writes black for laser on. | photo, export |
| On the rotary, the canvas's Y runs around the object and its X along it (an inference; see "The rotary on the S1" above). | not used yet | geometry |
| What Studio's built-in material test covers (brief 4.6). | not used yet | preview and calibration |
