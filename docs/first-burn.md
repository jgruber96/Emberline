# First burn: Phase 3 on the real laser

These are the steps for Phase 3 of the brief: the first time Emberline's
files meet xTool Studio and the S1. They go in order. Each step says what
to do in the app, the same thing on the command line, what to look for,
and where to write down what you find. Most of the first step needs no
laser at all.

The command lines below run from the repository root as
`cargo run -p emberline-cli -- <command>`; an installed copy runs the same
commands as `emberline-cli <command>`. Every command has `--help`.

Write down the version of xTool Studio you use before you start.
Everything you find is true of that version, and each answer below is
recorded with it.

## What you need

- The S1 with the 20 W blue module, and the 2 W infrared module for black
  acrylic.
- Laser safety glasses for both wavelengths if the riser base is fitted:
  with it the S1 is not Class 1 (the first-run checklist says the same).
- Scrap of each material family version 1 requires: wood, powder-coated
  metal, slate (or stone, or glass), leather and black acrylic. Pieces of
  about 120 by 120 mm take the 100 mm square; smaller pieces do for the
  cards.
- Callipers or a steel rule read to half a millimetre.
- A phone or camera, and somewhere evenly lit to photograph a card square
  on, without flash.
- Emberline, installed (`npm run installer` in `app/` makes the installer)
  or run from the repository (`npm run tauri dev` in `app/`).

Check every material against the do-not-laser list before it goes in the
machine; the app shows its warning wherever a material is named
(`docs/do-not-laser.md`).

## 1. The calibration import: the 100 mm square

This settles the six questions about Studio that its documentation leaves
open, listed under "Open" in [`xtool-facts.md`](xtool-facts.md). Nothing
else in Emberline can be trusted on the machine until they are answered.

**Done so far (2026-12-10):** everything here that needs no laser, the
import and the two values typed into the lines-per-cm field; the answers
are in `xtool-facts.md`, "Checked on the owner's Studio". What is left is
"Burn the square", below.

**Write the files.** In the app: the first-run checklist, item 2, "Write
the calibration files…", and choose an empty folder. On the command line:

```
cargo run -p emberline-cli -- export calibration -o <folder>
```

Four files come out:

| File | What it is |
|---|---|
| `square-100mm.svg` | A 100 mm square outline, with a corner mark at the top left |
| `layers-filled.svg` | Eight filled squares in the eight layer colours, black first; the black one has a hole |
| `layers-scored.svg` | The same eight squares as outlines |
| `square-100mm.png` | A 100 mm square as a dithered picture, 1250 by 1250 pixels at 125 lines per cm, with three fine patches of lines and dots one pixel wide |

**Import, without burning.** Open a new project in Studio with the S1
selected, and import each file in turn. For each, the checklist (or the
command line, when it writes the files) says what to look for. Mark each
in the checklist as "It is so" or "It is not".

1. `square-100mm.svg`: select it and read its size in Studio's size
   fields. It should be 100 by 100 mm, with the corner mark at the top
   left. If it is not, note the size it came in at, change "DPI value for
   SVG import" under Import Setting in Studio's settings, import it again,
   and note which value gives 100 mm.
2. `layers-filled.svg`: eight squares, black first, each on a layer of its
   own in Studio's layer list. Note any two that share a layer, and the
   colour Studio gives each.
3. `layers-scored.svg`: the same, as outlines.
4. `square-100mm.png`: 100 by 100 mm. Set its bitmap mode to
   "Passthrough" and its lines per cm to 125. Note whether "Passthrough"
   is offered for the S1 at all.

**Two questions about the lines-per-cm field.** On any layer that has the
field, type `166.67`, then `333`, and note what Studio does with each: keeps
it, rounds it, or refuses it.

**Burn the square.** On a flat piece of scrap wood:

1. Score `square-100mm.svg` at a power and speed that marks without
   cutting through. Measure both sides and both diagonals (a true 100 mm
   square has diagonals of 141.4 mm). Note them to half a millimetre.
2. Engrave `square-100mm.png` beside it, "Passthrough", 125 lines per cm.
   Measure it the same way. Look at the three fine patches with a loupe or
   a phone's zoom: engraved pixel for pixel they come out even; resampled,
   they show bands or moiré.
3. Engrave the black square of `layers-filled.svg` as a fill: the hole in
   its middle should stay unburned.

**Write it down.** In `docs/xtool-facts.md`, for each row of the "Open"
table: the answer, your Studio version, and the date; then move the row to
"Sourced", as a test on the owner's machine rather than a page. Where an
answer is "no", Emberline has to change before the step that depends on
it: say so in `PLAN.md` under Phase 3, and stop there.

| Row in "Open" | Settled by |
|---|---|
| Fractions and values above 300 in lines per cm | The two values typed above |
| An SVG in millimetres lands at that size | Step 1 of the import, and the scored square |
| Eight colours, eight layers | Steps 2 and 3 of the import |
| Fill and line of one colour import as a filled shape on that layer | Step 2 of the import |
| A hole stays a hole | The black square engraved as a fill |
| A PNG lands at its recorded size | Step 4 of the import, and the engraved square |
| "Passthrough" engraves pixel for pixel | The three fine patches |

The last row of that table, how a greyscale picture is engraved, is
settled in step 4 below, by the grey ramp in power.

## 2. The machine profile

In the app: Settings, and the first-run checklist, item 3, which lists
every figure that is published or inferred rather than measured. On the
command line, `profile show` prints the same.

- **Working area.** Compare 498 by 319 mm with the bed Studio shows for
  the S1, and correct it in Settings if they differ.
- **The spot's axes.** Emberline assumes scan lines run along X, so the
  spacing between them is across Y ("Assumed, not yet sourced" in
  `xtool-facts.md`). The line-interval card in step 4 bears on it: if the
  intervals finer than the spot match blur together sooner than expected,
  the spot's longer side may be across the lines. Until it is settled,
  leave the spot at 0.08 mm both ways.
- **Heights.** With the riser fitted, the four levels' heights and the
  height limit are xTool's published figures. Measuring them is in
  [`geometry.md`](geometry.md), section 15, "To measure"; none of them
  stops a flat job.

## 3. Power and speed, from Studio's own material test

Emberline makes no grid of power against speed: Studio's Material Test
Array is that grid ("Studio's own material test" in `xtool-facts.md`).
For each material, run the array in Studio for the kind of burn you will
use most (a dithered engrave for photos on wood, a fill for logos on
powder coat, and so on), choose the cell you like, and note its power,
speed and passes. Write the material, the power and speed on a strip of
masking tape on the scrap: the cards in the next step are burned at those
settings, and say so on their face.

While the array's panel is open with the S1 connected, note whether lines
per cm can be a row or a column. If it can, the array finds the line
interval for a vector fill as well, and `xtool-facts.md` should say so.

## 4. The calibration cards, one material at a time

Each card is burned at the power and speed from step 3. In the app:
Calibration, choose the material and the laser module, choose a card, and
"Write the card…"; each card writes a file for each kind of burn it
offers, and says how to set up Studio for each. On the command line,
`--note` engraves a line on the card, such as `WOOD 35% 250MM/S`:

| Card | Command line | What to read on it |
|---|---|---|
| Grey ramp, dithered | `sim card ramp -o <folder> --note <text>` | The tone curve and the dot gain (below) |
| Grey ramp, in power | `sim card ramp --grayscale -o <folder> --note <text>` | Whether "Grayscale" in Studio sends each grey as a power: its steps should come out as even, distinct tones, with no dots |
| Dither methods | `sim card dither --material <id> -o <folder>` | Which of the ten dithers suits the material |
| Line intervals | `sim card intervals -o <folder>` | Which interval suits a raster on it; one file for each interval, each engraved at its own lines per cm |
| Text and line widths | `sim card legibility -o <folder>` (`--score` for outlines) | The smallest text, the thinnest line and the narrowest gap that hold |

Add `--module ir-2w` for the infrared module (black acrylic); `profile
show` lists the modules' ids and `materials list` the materials'.

Import each file into Studio and set it up as the card says when it is
written: bitmap mode "Passthrough" for a file in dots, "Grayscale" for one
in power, and the lines per cm in the file's name (`ramp-dots-125.png` is
125). Set the power and speed from step 3, and burn.

**Read the ramp back.** Photograph the burned dithered ramp evenly lit,
without flash, with the whole card in the picture, corner squares
included. It need not be square on or cropped: the card is found by its
corner squares (decision 31).

- In the app: Calibration, the ramp card, "Read the burned ramp back".
  "Choose the photo…": the card's corners are marked on it, the filled
  handle on the larger square. Drag any that are off, then "Read the
  card". If the photo will not read, "By
  eye" asks for two numbers instead: the first step that shows anything,
  and the last step that can still be told from the one after it,
  counting the blank patch as 0. Enter the power, speed and passes the
  ramp was burned at, and "Save to the logbook".
- On the command line:

  ```
  cargo run -p emberline-cli -- sim read <photo> --find-card --ticket <folder>/ramp-dots-125.json -o reading.json
  cargo run -p emberline-cli -- sim logbook record --logbook <logbook folder> --material <id> --operation dither-engrave --power <percent> --speed <mm/s> --reading reading.json --photo <photo>
  ```

  `sim read` takes `--corners` in place of `--find-card` when the card
  cannot be found, nothing for a photo cropped to the card, and `--first`
  and `--last` to read it by eye. The ticket is the
  document `sim card ramp` wrote beside the card, with the same name;
  keep the two together.

Record the other cards in the logbook entry's notes: the dither that
suited, the interval, the smallest text and line. The logbook is plain
files, in `Documents\Emberline\Logbook` unless the first-run checklist
chose another folder.

What to look out for, and write in `PLAN.md` under Phase 3 if seen: a
curve that reads very differently from the photo by eye; a dot gain above
about 30 per cent, which the photo pipeline can only partly make up for;
a ramp in power whose steps are not distinct, which means Studio is not
sending grey as power and the greyscale output needs another way.

## 5. One real job for each material family

Version 1 requires five families, and each needs a finished job (brief
section 3). For each, make one real piece in the app, from start to
finish, with the logbook entry from step 4 in place: the job starts from
its settings, and the job sheet lists them beside each layer.

| Family | Material | A job that tests it |
|---|---|---|
| Wood | `wood` | A photo, dithered |
| Powder coat | `powder-coat` | A logo or clip art, filled |
| Slate, stone and glass | `slate` | A photo; on slate the burn comes out light |
| Leather | `leather` | A name, as text |
| Acrylic | `black-acrylic`, infrared | A line drawing |

The golden jobs in `testdata/golden/ember-job/` are the same five families
with each of the four kinds of source, made from Emberline's own test
images. To burn one, export it with your logbook, so that it carries your
settings:

```
cargo run -p emberline-cli -- job export testdata/golden/ember-job/wood/photo/draft.json -o <folder> --logbook <logbook folder>
```

Follow the job sheet (the PDF beside the artwork) in Studio: it gives the
size, each layer's mode, lines per cm, power and speed, and what to check
before pressing start. For each job, note:

- the size measured against the size on the job sheet;
- whether the tones, or the text and lines, came out as the preview showed;
- anything the job sheet said that Studio did not offer, or named
  differently.

Put a photo of the finished piece in its logbook entry, and fix what the
real world disagrees with, one finding at a time, in `PLAN.md` under
Phase 3, with a test that holds the fix.

## 6. The rotary, when it is first used

The rotary needs one engraving before Emberline's rotary files can be
trusted: the small "F" of [`geometry.md`](geometry.md), section 15, on a
scrap cylinder, from a file made with the object's top at the right. It
should read upright with the cylinder stood on its left-hand end. Record
the result in `ember_geom::rotary::AXIS_CONFIRMED`, and move the row in
"Assumed, not yet sourced" in `xtool-facts.md`. Until then every rotary
report says the arrangement is inferred. The measurements in that section
(the chuck's axis height, the rollers) refine the fit check; none of them
stops a job.

## When Phase 3 is done

- Every row of "Open" in `xtool-facts.md` is answered, with the version of
  Studio it was found on.
- Each family has a logbook entry with power, speed, a tone curve where
  the burn is a raster, and a photo of a finished job.
- `PLAN.md` lists what was changed, and what is left for Phase 4.
