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

This file has four parts: what is sourced, what is known about Studio's
project files (most of it inferred from files Studio wrote, and marked so),
what xTool's documentation leaves open (with the file that settles each on
the owner's own copy of Studio), and what is assumed.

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
- **Tried on the owner's Studio** on 2026-12-10: it takes whole numbers
  only, at most 300 ("Checked on the owner's Studio", below). The rule
  matches it, and stays.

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
  values near enough to Studio's own will do, and they are: each came in
  on a layer of its own ("Checked on the owner's Studio", below).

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
  millimetres, as Emberline's do. On the owner's Studio it lands at its
  size whatever the setting ("Checked on the owner's Studio", below).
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
  hole in it: on Studio's canvas the hole stays ("Checked on the owner's
  Studio", below); whether it stays unburned is for the first burn.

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

Articles 2884, 1929 and 172, and the pages of the three entries after
this one, were read on 2026-12-09 by workstream 3; article 1036 on
2026-12-08.

- **Fact.** The rotary sits with its long edges parallel to the front and
  rear edges of the S1. With the S1 in LightBurn, the rotary axis is set to
  "Y Axis". The motor must face the S1's top right corner, "the only correct
  and officially recommended orientation", or the engraving comes out
  mirrored or flipped. In chuck mode Studio needs the object's perimeter or
  diameter; in roller mode it asks for nothing. On the S1 the rotary can
  only be used with the riser base.
- **Fact.** The rotary takes the place of the machine's Y motor. For other
  open-frame engravers xTool has the rotary's cable unplugged from "the
  y-axis motor", and for LaserGRBL in chuck mode it gives the "Y-axis travel
  resolution" as 12 800 divided by the circumference of the object: a
  distance along Y becomes an angle through the object's circumference.
- **Fact.** The RA2's rollers have three settings, A, B and C, for
  diameters of 3 to 50 mm, 45 to 60 mm, and over 60 mm. Its kit includes a
  support module with wheels of adjustable height, for "irregular objects
  or objects that are too long", and a mini level.
- **Sources.** "(xTool Studio) Use Rotary Attachment 2 (RA2) with xTool S1",
  <https://support.xtool.com/article/2884> (Nov 18, 2026); "Operate xTool S1
  with LightBurn", <https://support.xtool.com/article/1036> (Jun 11, 2024);
  "Troubleshooting Mirrored or Flipped Engravings using S1 with Rotary
  Attachment", <https://support.xtool.com/article/1929> (Jan 10, 2025, XCS);
  "xTool Rotary Attachment 2 (RA2) User Guide",
  <https://support.xtool.com/article/172> (Nov 19, 2026).
- **Limits of the sources.** No page says in a sentence which way of the
  canvas runs around the object. That the canvas's Y runs around it and its
  X along it, and that what is on the canvas is seen unmirrored on the
  object from the front of the machine, follows from the statements above
  and from xTool's own figure in the next entry. It is an inference, not
  something xTool states.
- **Used by.** `ember_geom::turn` and `ember_geom::rotary`: the file for a
  rotary job is turned a quarter, towards the end of the rotary the object's
  top is at. `ember_geom::rotary::AXIS_CONFIRMED` is `false`, and every
  rotary report says the arrangement is inferred, until the owner has
  engraved the test in `docs/geometry.md`, section 15.

### A cone in the chuck engraves as a trapezium

- **Fact.** With the chuck on the RA2 Pro's L-shaped module, which tilts
  it, "a circle is processed as an ellipse, and a square is processed as a
  trapezoid", because "when the material rotates at the same angle, the
  length rotated differs in different positions". xTool's remedy is to
  redraw the pattern by the ratio of the two arcs it spans on the cone. Its
  figure of the redrawn pattern has the two unequal sides upright and the
  cone's axis running left and right.
- **Source.** "Tips for using the L-shaped module of RA2 Pro",
  <https://support.xtool.com/article/1255> (Jan 2024).
- **Evidence from another rotary.** For the Rotary Attachment 3, on other
  machines, Studio has an "image correction" that takes a taper's two
  diameters, its height and "the diameter or circumference at the engraving
  position"; xTool recommends gripping the wider end and using "the support
  module and the mini level to raise the tapered workpiece until the surface
  to be engraved is level". "xTool Rotary Attachment 3's Image Correction
  Feature", <https://support.xtool.com/article/3535> (Jun 22, 2026). Nothing
  found offers that correction for the RA2 Pro on the S1.
- **Limits of the sources.** The L-shaped module comes in a separate
  accessory kit, and the page does not give how far it tilts. A figure of
  26 degrees appears in search results for xTool's product page, whose text
  could not be read; nothing depends on it.
- **Used by.** `ember_geom::warp::RotaryWarp` draws each row by the
  reference diameter over the diameter under it, which is xTool's remedy
  made exact (`docs/geometry.md`, sections 6 and 7). The plan tells the
  owner to tilt the chuck with the L-shaped module to level the surface.

### The riser's four levels

- **Fact.** The S1's riser base that supports the conveyor feeder has four
  levels for the base plate, A (highest) to D. The height of material each
  takes: A, 15.5 to 70.5 mm; B, 36.5 to 91.5 mm; C, 57.5 to 112.5 mm; D,
  78.5 to 133.5 mm. The honeycomb panel takes 26 mm of that and the slats
  8 mm. With this riser the S1 "should be classified as a Class 4 laser
  machine".
- **Fact.** With the rotary, the same page and the rotary's own give the
  level by the object's diameter. Roller mode: A, 3 to 60 mm; B, 4 to 72
  mm; C, 20 to 88 mm; D, 50 to 106 mm. Chuck mode: C, 4 to 82.2 mm; D, 14.2
  to 100 mm.
- **Sources.** "User Guide for xTool S1 Riser Base Supporting Conveyor
  Feeder", <https://support.xtool.com/article/1592> (Jun 29, 2026); article
  2884, above, which repeats the second table. The levels' letters are in
  the pages' pictures, not their text.
- **Derived, not stated.** Two figures of the chuck's rows can only come
  from the heights: `112.5 - 82.2 / 2` and `78.5 - 14.2 / 2` are both 71.4.
  So xTool's tables put the chuck's axis 71.4 mm above the base plate. The
  roller rows cannot be read the same way, because the rollers have three
  settings and the table does not say which was used.
- **Limits of the sources.** These are published figures, not the owner's
  measurements (brief section 10, questions 1 and 2, still ask for those).
  The brief's 133.5 mm is level D's upper figure. Whether the owner's riser is this one is taken from the
  brief's description: open, 106 mm tall, four positions.
- **Used by.** `ember_geom::fit`: `Levels::xtool_s1_riser`, its table of
  diameters, and `XTOOL_RA2_PRO_CHUCK_AXIS_MM`. Every fit report names the
  page and says which figures are not measurements.

### Depth of focus

- **Fact.** xTool gives the depth of focus of its 455 nm modules of 5, 10
  and 20 W as "about 4mm to 6mm", and of its 1064 nm 2 W module as "only
  1mm": "a material can be processed as long as it is placed within this
  distance range". Its page for the S1's infrared module says "the effective
  focal depth for the infrared laser module is 3.6mm".
- **Sources.** "About the Focus Setting of xTool 1064nm Infrared Laser
  Module", <https://support.xtool.com/article/270> (Dec 21, 2023), written
  for the D1 series; "FAQs on the Infrared Laser Module for xTool S1",
  <https://support.xtool.com/article/1032> (Dec 19, 2023).
- **Limits of the sources.** No figure was found for the S1's own 20 W
  blue module; the first page's is for the D1 series' modules of the same
  wavelength. The two pages disagree about the infrared module. Both speak
  of where a material can still be processed, not of where an engraving is
  still sharp.
- **Used by.** `ember_geom::rotary::published_depth_of_focus`: 4 mm for a
  blue module and 1 mm for the infrared one, the smaller figure each time.
  It is what the drift of the focus over a tilted surface is held against,
  and it can be set to anything else.

## Checked on the owner's Studio

The owner checked these on his own copy of Studio for the S1 on 2026-12-10,
with the files `emberline-cli export calibration` writes and the overlapping
monogram from pull request #9. The Studio version was not recorded; note it
with the next check. Nothing was burned for these, so each answer is about
what Studio does with a file, not about the engraving.

The owner checked again later on 2026-12-10, on the latest version of
Studio then available (its number was not noted), with the same files and
the welded monogram of issue #15. What that second check added is marked
"second check" below.

### Lines per cm: whole numbers only, at most 300

Typed into the lines-per-cm field, 166.67 is rounded to 167. The first
check had the field refuse 333; on the second check Studio set 333 to 300.
So Studio itself takes whole numbers only, and holds the field to 300,
which is its highest value for the S1: values from 301 to 332 were not
typed, but a field that turns 333 into 300 is clamping to its limit.
Emberline's rule, whole lines per cm from 10 to 300 (decision 20), matches
it at the top; 10 at the bottom is Emberline's and was not tried.

A spot-matched interval is therefore never exact in Studio: the 0.06 mm
spot's 166.67 lines per cm becomes 167, a 0.2% difference. Emberline offers
the nearest whole number, and the raster's pixel pitch follows the number
offered, not the spot.

### Sizes come through as written

`square-100mm.svg` and `square-100mm.png` both measured 100 mm by 100 mm
once imported. An SVG sized in millimetres and a PNG with its resolution
recorded each land at their stated size.

Second check: with "DPI value for SVG import" changed, `square-100mm.svg`
still came in at 100 mm. An SVG that states its size in millimetres does
not depend on that setting.

### Layers go by colour

`layers-filled.svg` and `layers-scored.svg` came in as separate layers, one
for each of Emberline's colours.

Second check: each square of `layers-filled.svg`, which has a fill and a
line of the same colour, came in as a filled shape on the layer of its
colour, and the black square kept the hole in its middle. Whether the hole
also stays unburned when the square is engraved as a fill is for the first
burn (the open table below).

### Passthrough is there

Studio offers the "Passthrough" bitmap mode for the S1. Whether it engraves
one pixel of the file as one dot is still to be seen on a burn (the open
table below).

### Overlapping outlines cut holes

Where two outlines overlap, as letters do in a tight monogram, Studio leaves
the overlap unfilled: the crossing comes out as a hole. Studio's fill
therefore behaves like the even-odd rule, not the non-zero rule that
Emberline's vectors are drawn to (`CLAUDE.md`, "Vectors"). So Emberline
welds the outlines of every filled layer before it writes an SVG (issue
#15, decision 28): an exported file has no overlaps and fills the same by
either rule.

Second check: the same tight monogram, written welded, came in filled right
through where the letters cross.

## Studio's project files (.xcs and .xs)

Researched on 2026-12-11 for [`xcs-proposal.md`](xcs-proposal.md). Nothing
in Emberline depends on any of it yet.

Two kinds of statement are kept apart here:

- **Documented**: said on one of xTool's support pages. The pages were read
  on 2026-12-11.
- **Inferred**: worked out from project files that xTool's own software
  wrote, and from how the copy of xTool Studio installed on the development
  PC reads and writes them. **xTool documents none of it.** It describes one
  version of Studio, and any of it may change in an update without notice.
  Each inferred entry says so.

**What the inferences rest on.** On the development PC:

- **Studio:** `xTool Studio.exe` version 1.11.9, built 2026-11-19, with
  version 1.8.85 of its S1 extension.
- **Samples in the newer format:** 29 tutorial projects that come with that
  install, inside `resources\exts.zip`. They include `S1\assets\Tutorial-S-Ruler.xs`
  and are dated 2026-11-20. The S1 project inside records that it was
  converted from the older format on 2026-06-29.
- **Samples in the older format:** 10 older tutorials in
  `%APPDATA%\xcs\exts\*\assets`, dated 2025-06-18. They were written by
  xTool Creative Space 2.4.8 and 2.6.15, and include
  `Tutorial-S-Ruler-717db82a.xcs`.
- **Studio's own code:** the parts of 1.11.9 that open, convert and save
  project files, read where it is installed. Nothing was copied from it.

None of these samples uses the rotary, the infrared module or Passthrough,
and none was saved by Studio from a project a person made. The samples the
owner is asked for in `xcs-proposal.md` are what settles those.

Reading minified code can show that a check exists. It cannot prove that
one does not. "Nothing found" below means exactly that.

### What xTool documents

- **Fact.** From Studio 1.7, newly saved projects use a new format, `.xs`.
  Studio 1.7 and later open both `.xs` and the older `.xcs`. Studio 1.6 and
  earlier cannot open `.xs`: 1.6 "will prompt users to upgrade", and 1.5
  and earlier show a message that the file cannot be opened. Article 2805
  gives that message as "The file can't be opened."
- **Fact.** Saving, Save As and exporting locally default to `.xs`, and the
  person can choose `.xcs` instead. Article 2805 calls such an export a
  "legacy `.xcs` file". In it "some new content or effects may not be fully
  preserved". Article 3386 names "Certain new object types" and "Some
  processing parameters and device data" as content the old format may not
  keep. From 1.7, files in the cloud are kept in the new format only.
- **Fact.** The version is given two ways. Articles 3386, 3399 and 2805 say
  1.7. The release notes for 1.7.30 say new projects are saved as `.xs` by
  default "Starting with v1.7.30".
- **Fact.** The release notes of 1.11 say nothing new about the format,
  apart from cover thumbnails for `.xs` files in local folders.
- **Not documented.** No page found describes what is inside either file,
  says the format is stable or versioned, or says anything about other
  software writing or editing project files. Article 2805 lists "XCS" among
  the project files Studio can import.
- **Sources.**
  - "About New Project File Format in xTool Studio v1.7",
    <https://support.xtool.com/article/3386> (May 19, 2026).
  - "Notice of xTool Studio File Format Upgrade",
    <https://support.xtool.com/article/3399> (May 22, 2026).
  - "xTool Studio Desktop V1.7.30 Release Notes",
    <https://support.xtool.com/article/3486> (Aug 3, 2026).
  - "What should I do if I experience file import failures in Studio?",
    <https://support.xtool.com/article/2805> (Oct 19, 2026).
  - "xTool Studio Desktop V1.11 Release Notes",
    <https://support.xtool.com/article/4157> (Nov 20, 2026).
- **Others' work, not used.** A search also found unofficial tools that read
  these files: `usini/xcsReader` on GitHub, a converter to LightBurn
  announced on LightBurn's forum, and a page of format notes at
  `richoncode.github.io`. They were not read for this, and nothing here
  comes from them. The converter's author describes `.xs` as undocumented.

### What the two files are (inferred)

- **`.xcs` is one JSON document** (UTF-8). Studio's code calls it `v1-xcs`.
  Its save dialog calls it "Project File (.xcs)", and the export path calls
  it "Legacy XCS Project". The top-level keys are:
  - `canvasId` and `canvas`: a list of canvases, each with its objects;
  - `extId`: the machine, `S1` for the S1;
  - `device`: the machine's settings, below;
  - `version`, `created`, `modify`, `ua`, `meta` and `minRequiredVersion`:
    which software wrote it and when;
  - `cover`: a PNG thumbnail as a data URL.
- **`.xs` is a zip archive** of JSON files and resources. Studio's code
  calls it `v2-xs` and its storage protocol `xcs-workspace-v2`. Inside:
  - `.format`, which holds `v2`;
  - `meta/persistence-meta.json`, which holds a `schemaVersion` of `2.0.0`
    and the protocol name;
  - `project.json`;
  - `canvases/<id>.json`, with the canvas's objects in numbered chunks,
    `canvases/<id>/displays-0.json` and so on;
  - `devices/device-<id>.json`;
  - `resources/`, which holds the pictures.
- **How Studio tells them apart.** A file that begins with a zip's `PK` is
  the new kind. So is JSON with any of the markers of the new model
  (`__v2__`, a `schemaMeta.schemaVersion` beginning with `2`, and others).
  JSON with `canvas` and `device` is the old kind.
- **An `.xcs` is converted on opening.** Studio turns it into the new
  model, the conversion its log calls "V1 → canonical", and works on that.
  Every old project goes through this conversion when it is opened.
- **Saving.** The save dialog offers `.xs` first and `.xcs` second.
  Exporting a project that uses more than one machine as `.xcs` is refused.
- **Other extensions.** Studio also opens the templates `.txcs` and `.txs`.
  It knows six more names, `.nxcs`, `.xcsx`, `.xcsp`, `.xcs2`, `.ntxcs` and
  `.txcs2`, and for those it shows an "unsupported format" message instead
  of opening them.

### Versions and the gates Studio applies (inferred)

- **What a file records about its writer.** An `.xcs` gives the version of
  the program that wrote it in `version` (2.4.8 and 2.6.15 in the samples,
  versions of Creative Space), with the program's user agent in `ua`, and
  in `meta` a list of past saves. `minRequiredVersion` is empty in both
  samples. Studio's own model of a project also has `appMinRequiredVersion`
  and `webMinRequiredVersion`. When Studio exports an `.xcs` and knows no
  `minRequiredVersion`, it writes `2.6.0`.
- **Gate 1, the program's version.** On the desktop, Studio compares a
  project's `appMinRequiredVersion` with its own version. If its own is
  older, it does not open the project and shows its "update required"
  message instead. Studio raises that value itself when it saves a project
  that uses certain features (several machines, an irregular consumable, a
  depth image, a spot mask).
- **Gate 2, the canvas version.** Beside gate 1, the code that opens a
  project runs a second check on its canvases against a version of
  Studio's own, and when either fails it refuses the same way. That this
  check compares the canvases' versions with the canvas engine's is how it
  reads; the function is minified and was not followed through. Each object
  carries a `minCanvasVersion`, which is `0.0.0` in every sample. Each canvas
  in an `.xs` states the engine version that wrote it in
  `extendInfo.version` (`2.15.26` in the S1 sample). The exact range Studio
  accepts was not read.
- **Gate 3, the extension.** The six extensions above get the "unsupported
  format" message.

### Where each layer's settings live (inferred)

- **Settings belong to objects, not to layers.** A canvas's `layerData`
  holds only each layer colour's name, order and visibility, which agrees
  with article 2532 (above, "Layers go by the colour of a vector's line").
  Every object names its layer by colour in `layerTag` and `layerColor`.
- **In an `.xcs`.** `device.data` is a serialised map,
  `{"dataType":"Map","value":[[<canvas id>, …]]}`. For each canvas it holds:
  - `mode`: the processing mode, and `data.<mode>`: that mode's settings;
  - `displays`: another serialised map, of each object's settings. An
    object's entry has `processingType`, `isFill`, `type` and
    `processIgnore`. Its `data` is keyed by processing type, so an object
    remembers the settings of every type it has had.
- **Which values are in effect.** For each processing type there are two
  sets, `parameter.customize` (the person's own) and `parameter.official`
  (xTool's material library), and `materialType` (`customize` or
  `official`) says which is used. When Studio reads any other value there,
  it treats it as `customize`.
- **In an `.xs`.** The settings are in the device file, under
  `processing.<canvas id>.modes.<mode>`, in four parts:
  - `data`: the mode's settings;
  - `profiles`: settings by processing type;
  - `patches`: values that override a profile, marked as coming from the
    material library or set by hand;
  - `bindings`: which profile and patches apply to which objects. A binding
    that has `shadowOf` keeps the other processing types' settings for the
    same objects.
- **Processing types used on the S1:**
  - `VECTOR_ENGRAVING`: a line, which Emberline calls scored;
  - `FILL_VECTOR_ENGRAVING`: a filled vector;
  - `BITMAP_ENGRAVING`: a picture;
  - `VECTOR_CUTTING`: a cut.
- **The values of one processing type:**
  - `power`: a percentage (1 to 100 in the samples);
  - `speed`: millimetres per second, the unit Studio shows;
  - `repeat`: the number of passes;
  - `density`: lines per cm. The S1 extension labels the field "lines per
    cm" and converts it as `dpi = density × 2.54`;
  - `bitmapScanMode`: `zMode` in every sample;
  - `bitmapMode`, for a picture, below;
  - `processingLightSource`, the laser module, below.
- **The bitmap modes, spelled exactly as the files hold them:** `grayscale`,
  `Jarvis`, `Bayer`, `Floyd`, `Stucki`, `Atkinson`, `Sierra`,
  `passthrough`. The older files have `Grayscale`. Studio corrects that one
  spelling when it reads a file, and no other.
- **The laser module.** `processingLightSource` is `blue` or `red`. The S1
  extension lists blue modules of 10, 20 and 40 W, and the 2 W infrared
  module as source **`red`**, whose physical source it calls `ir`.
  `device.power` lists watts: `[10]` in the S1 tutorial, which was made for
  a 10 W blue module. How a file records an S1 with the owner's 20 W and
  infrared modules was not seen.
- **Flat or rotary.** The mode is `LASER_PLANE` for flat work and
  `LASER_CYLINDER` for the rotary. The rotary's settings are
  `rotaryAttachmentType` (`roller`, the default, or `catch` for the chuck),
  `diameter` and `perimeter` (both `null` until set), and the same
  planning and scan-direction keys as a flat job. The S1 extension knows
  four more modes: `CURVE_PROCESS`, `LASER_CONVEYOR_FEEDER`, `SCREEN_PRINT`
  and `LASER_CYLINDER_CURVED_SURFACE`.
- **A mode's other settings** (flat): `material`, `thickness`,
  `focalLength`, `isProcessByLayer`, `pathPlanning`, `fillPlanning`,
  `scanDirection`, `fanGear` and `purifierGear`.
- **The S1 extension's speed limits**, in mm/s. They depend on the mode, the
  type, the module and, on the rotary, the attachment. Only part was read:

  | Mode | Line | Fill or picture, 10 W blue | Fill or picture, other modules | Cut |
  |---|---|---|---|---|
  | Flat | 1 to 300 | 1 to 400 | 1 to 600 | 1 to 300 |
  | Rotary, roller | 1 to 25 | 1 to 400 | 1 to 600 | not read |
  | Rotary, chuck | 1 to 120 | not read | not read | not read |

  What Studio does with a value outside its limits was not seen.

### Passthrough, as Studio 1.11.9 handles it (inferred)

- **The lines-per-cm field is locked** while the mode is Passthrough.
  Studio works the density out from the picture itself, for X and Y apart:
  its width in pixels divided by its width on the canvas in inches gives
  dots per inch, and that divided by 2.54 gives lines per cm. A picture
  sized to exactly one pixel per line therefore gets exactly its own line
  interval, which is the rule of brief section 4.2.
- **The picture is made black and white at a fixed threshold of 128.** The
  luminance uses the weights 0.299, 0.587 and 0.114, any transparency is
  laid over white first, and the picture is sampled at the nearest pixel.
- **A silent fallback.** If Studio does not have the picture's raw pixels,
  it falls back to Grayscale and writes this in its log. Nothing seen in
  the code tells the person.

### How artwork is stored, and at what size (inferred)

- **Objects.** The objects on a canvas are called displays. Each has a
  `type`: `PATH`, `RECT`, `CIRCLE`, `LINE`, `TEXT`, `BITMAP` and others.
  Each also has:
  - a UUID `id`;
  - `x` and `y`, the top-left corner of its bounding box on the canvas, in
    millimetres;
  - `width` and `height`, in millimetres;
  - `scale`, `angle`, `skew`, `pivot`, `offsetX` and `offsetY`;
  - `isFill`, `zOrder`, `groupTag`, `visible`, and others.
- **A path.** Its shape is SVG path data in `dPath`, in the path's own
  units. A matrix in `displayMatrixInVp` (and `transform`), always
  `[s, 0, 0, s, e, f]` in the samples, takes it to millimetres on the
  canvas, with `graphicX` and `graphicY` the translation. A path, like a
  text object, also has `fillRule`, which is `nonzero` (1 822 objects in
  the samples) or `evenodd` (7), and `isCompoundPath`. A path imported from an SVG keeps the SVG's
  own coordinates, with a `scale` of millimetres per unit (0.352465 in the
  S1 sample). Studio's fill code handles both rules, so a path in a project
  file may be filled by the rule it states. A path in an SVG import was
  seen to be filled by the even-odd rule ("Overlapping outlines cut holes",
  above).
- **A picture**, in an `.xcs`, is held whole in the object as a base64 PNG
  data URL, in `base64`. In an `.xs` the object's `resourcePath` names
  `resources/<name>.png`, and a `.meta.json` beside the picture describes
  it. Its name is the SHA-256 of its bytes: all eight such pictures in the
  samples matched.
- **A picture's size.** `originWidth` and `originHeight` are its pixels.
  `width` and `height` on the canvas are millimetres, equal to the pixels
  times `scale`: for example 2 360 × 0.047665 = 112.49 mm. `dpi.dpiX` and
  `dpiY` are its pixels per inch at that size. A picture also carries
  Studio's own adjustments (`grayValue`, `sharpness`, `brightness`,
  `contrast`, `colorInverted` and others), which were neutral in the
  samples.
- **Text** is stored with its glyph outlines as well as its characters.
- **Layer colours in xTool's own files.** Black `#000000`, Blue `#2366ff`,
  Green `#00c715`, Purple `#a958ff` and Yellow `#e1c000`, with names such
  as `{Blue}` in the older files. Those are five of the eight. Emberline's
  colours differ (`svg::LAYER_COLORS`), and on the owner's Studio they come
  in on layers of their own all the same (above).

### Checks Studio makes on a file (inferred)

- **No signature or checksum** was found anywhere in the code that opens an
  `.xcs`. The keys for HMAC and RSA that Studio holds belong to its
  requests to xTool's cloud. The checksums it keeps are for its own
  internal backups.
- **In an `.xs`**, a resource is named by the SHA-256 of its bytes, and its
  `.meta.json` may carry a `checksum`. Whether Studio refuses a resource
  whose name or checksum does not match was not seen.
- **The version gates** above.
- **Studio repairs as it reads, rather than refusing.** It turns an unknown
  `materialType` into `customize` and `Grayscale` into `grayscale`, and it
  falls back to Grayscale from Passthrough. What it does with a misspelt
  value or an unknown key elsewhere was not determined. That is exactly
  the kind of setting that would be accepted silently and then misread.

### A newer or an older format (documented and inferred)

- **Documented.** Studio 1.7 and later open the old `.xcs`. Studio 1.6 asks
  to be upgraded when given an `.xs`, and 1.5 and earlier say the file
  cannot be opened. An `.xcs` written by Studio may lose content that only
  the new format holds.
- **Inferred.** A file that asks for a newer Studio, in its
  `appMinRequiredVersion` or a canvas version, is not opened, and Studio
  shows its "update required" message. An older `.xcs` is converted to the
  new model on opening, with a few known old values corrected; the
  original file is not changed until it is saved. Extensions Studio
  reserves for formats it does not read get the "unsupported format"
  message.

## Open: what the documentation does not say

Each of these is a question about the owner's own copy of Studio that no
page found answers. What could be settled without a laser was, on
2026-12-10 ("Checked on the owner's Studio", above); what is left needs a
burn, with the files `emberline-cli export calibration -o <folder>` writes
(`docs/first-burn.md`). **Write the answers here**, with the version of
Studio they were found on, and move the row to "Sourced".

| Question | What Emberline does meanwhile | What settles it |
|---|---|---|
| Does a shape with a hole keep the hole when engraved as a fill? It does on Studio's canvas (above). | Writes the hole as a second contour running the other way, and assumes yes. | Engrave the black square of `layers-filled.svg` as a fill. |
| Studio has "Passthrough" for the S1 (above). Does it engrave one pixel of the file as one dot when lines per cm matches the file? | Assumes so; a dithered PNG is useless otherwise. | Burn `square-100mm.png`: its three fine patches engrave evenly if so, and show bands if the image was resampled. |
| How is a greyscale PNG engraved when it must not be dithered again (power-modulated output)? | Nothing depends on it yet. | Workstream 2 or Phase 2, with a greyscale card. |
| How does the owner's Studio record, in a project file, the S1 with the 20 W blue and the 2 W infrared modules, the rotary on rollers and in the chuck, and a picture in Passthrough? Which way round is artwork on the canvas in rotary mode? ("Studio's project files", above) | Writes no project file. | The sample files in `xcs-proposal.md`, section 8. |

## Assumed, not yet sourced

Later work relies on these. Each needs a source here, or a test on the real
machine in Phase 3, before code depends on it being right.

| Assumption | Where it shows | Needed by |
|---|---|---|
| Raster scan lines run along the machine's X axis, so the spacing between lines is across Y. | `LaserModule::spot_matched_interval` takes the spot's extent along Y. | photo, preview |
| In an image sent for engraving, darker means more laser. The brief's inversion rule (section 3) implies it. | `ember_export::png` writes black for laser on. | photo, export |
| On the rotary, the canvas's Y runs around the object and its X along it, unmirrored (an inference; see "The rotary on the S1" above). | `ember_geom::turn::Turn::for_top_toward` turns the file by it; every rotary report says it is inferred. | geometry; the test engraving of `docs/geometry.md`, section 15, settles it |
| On rollers a tapered object is driven at the root-mean-square diameter of the part that rests on them (`docs/geometry.md`, section 6). Nothing of xTool's says where. | `ember_geom::rotary`, as the reference for roller mode on a taper, with a warning. | geometry |
| What Studio's built-in material test covers (brief 4.6). | not used yet | preview and calibration |
