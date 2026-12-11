# Writing an xTool Studio project file: a proposal

Status: researched on 2026-12-11. **The owner accepted the proposal the
same day** (section 9, and decision 34 in [`decisions.md`](decisions.md)).
Nothing is built yet: the next step is the owner's sample files (section 8). The facts it rests on, each with its source and each marked
documented or inferred, are in [`xtool-facts.md`](xtool-facts.md), section
"Studio's project files (.xcs and .xs)". This document draws on them and
does not repeat their evidence.

The owner asked for this. Emberline would write a Studio project with every
layer's settings already filled in: power, speed, lines per cm, passes, the
bitmap mode (Passthrough for a dithered picture), the S1's module and the
rotary's settings. Nothing would then have to be typed in from the job
sheet. Brief section 8, Phase 4, foresaw it: "direct Studio project file
output if the format proves safe to write".

## 1. The answer, in short

**Build it, as an extra file beside the SVG, the PNG and the job sheet,
never in their place, and only after the owner has saved the sample files
of section 8 on his own Studio.**

Write the **`.xcs`** format, which Studio now calls its legacy format. Do
not write `.xs`, Studio's current default.

Why it is worth building:

- The settings typed from the job sheet are the one step of a job that is
  still manual. Each layer needs four to six values typed in by hand, and a
  slip goes unnoticed until the material is burned.
- The format can be written. An `.xcs` is plain JSON, and nothing found in
  Studio verifies a signature or a checksum when it opens one. Studio does
  apply version gates, but a file only trips them by asking for a newer
  Studio.

Why it is not safe to build without care:

- xTool documents nothing about what is inside either format, and says
  nothing about other programs writing them. Everything Emberline would
  rely on is inferred from files Studio wrote (`xtool-facts.md`).
- Studio repairs files as it reads them, rather than refusing them. A value
  spelt a little wrong is most likely accepted and quietly replaced by a
  default. A project file that opens is therefore not proof that its
  settings were read as meant. That is the main risk (section 6), and the
  design is built round it.

Why `.xcs` and not `.xs`:

| | `.xcs` (v1) | `.xs` (v2) |
|---|---|---|
| What it is | One JSON document; pictures inline as base64 | A zip of about six kinds of JSON file, with pictures named by their SHA-256 |
| Status at xTool | Documented as still opened by 1.7 and later, and offered as an export "To stay compatible with older versions" | The default since 1.7, documented as a format and nothing more |
| How Studio reads it | Through the conversion every old project goes through when it is opened, so the conversion is well used | Directly |
| Settings model | One block of values per object and processing type, with an explicit choice between the person's values and xTool's library values | Profiles, patches that override them, and bindings to objects, with "shadow" bindings, first seen in 2026 |
| What Emberline would need | `serde_json` only; base64 is about thirty lines | A zip writer as well: a new dependency outside brief section 6 to ask for, or a writer of our own (store-only zip and CRC-32) |
| Exposure to change | Frozen as a legacy format. Change, if any, is in how Studio converts it | Still moving: the S1 tutorial in it was converted from v1 in June 2026 |

The cost of choosing `.xcs`: xTool says an `.xcs` "may not fully preserve"
content new to 1.7. Nothing Emberline writes (paths, pictures, the four
processing types, flat and rotary) is new, so that loss should not touch
it. Sample G (section 8) checks it. If xTool ever stops opening `.xcs`, the
same design writes `.xs` instead (section 7).

## 2. What goes into the file, from what Emberline already has

Every value comes from the job Emberline exports today. No new choice is
asked of the person, and nothing is chosen for them.

| Emberline (`ember-core`) | In the `.xcs` (inferred names) | Notes |
|---|---|---|
| `Operation::FillEngrave` | `processingType` `FILL_VECTOR_ENGRAVING` | |
| `Operation::Score` | `VECTOR_ENGRAVING` | Studio's "line" engraving |
| `Operation::DitherEngrave` | `BITMAP_ENGRAVING`, `bitmapMode` `passthrough` | Studio then works out lines per cm from the picture (below) |
| `Operation::GrayscaleEngrave` | `BITMAP_ENGRAVING`, `bitmapMode` `grayscale` | Whether Studio passes grey levels through unchanged is already an open question in `xtool-facts.md`. Until it is settled, the export refuses this operation (section 4). |
| `LaserSettings::power_percent` | `power` | percent |
| `LaserSettings::speed_mm_per_s` | `speed` | mm/s |
| `LaserSettings::passes` | `repeat` | |
| `JobLayer::line_interval_mm` | `density`, in lines per cm | Whole numbers 10 to 300 (decision 20), which is what Studio takes |
| the layer's module | `processingLightSource` `blue`, or **`red` for the 2 W infrared**; `device.power` the watts | Sample D settles how both modules are recorded |
| flat job | mode `LASER_PLANE` | |
| rotary, roller | mode `LASER_CYLINDER`, `rotaryAttachmentType` `roller`, `diameter` | |
| rotary, chuck | `LASER_CYLINDER`, `rotaryAttachmentType` `catch`, `diameter` | |
| the layer's colour (`svg::LAYER_COLORS`) | `layerData` entry, and each object's `layerTag` and `layerColor` | Layers stay paired with job layers by colour, as in the SVG |
| `VectorArt` path | a `PATH` object: `dPath` in millimetres, `scale` 1, `fillRule` `nonzero` | Welded first, as for the SVG (decision 28), so it fills the same under either rule |
| `BurnRaster` | a `BITMAP` object: the same PNG bytes `ember_export::png` writes, as a base64 data URL; `width` and `height` the raster's physical size; `scale` its pitch | |

Three rules hold for every object:

- **`materialType` is always `customize`**, and only the `customize` block
  is written. No `official` block is written. In Studio's model `official`
  selects xTool's material library, which would replace Emberline's
  values. Writing only `customize` means xTool's library values cannot be
  in effect, whatever Studio shows.
- **Settings are written for the operation's own processing type and for
  no other**, so no object carries settings Emberline did not decide.
- **The picture adjustments Studio keeps on a bitmap** (sharpness,
  brightness, contrast, inversion and others) are written at the values
  that leave a picture unchanged. Samples B and G show what those are.

**Lines per cm under Passthrough.** Studio 1.11.9 locks the field under
Passthrough and works the density out from the picture: its pixels over its
size on the canvas. Emberline's raster is sized to whole lines of its
interval (`LineInterval::grid_size`), so Studio arrives at exactly the
layer's lines per cm. Emberline writes the same value into `density` too,
so a Studio that reads the field rather than working it out still gets it
right. The read-back (section 5) checks that the two agree.

## 3. Never an invented power or speed

`CLAUDE.md`'s rule, and brief section 5, apply in full. A project file is
where breaking the rule would do the most harm: a typed-in value is seen
as it is typed, while a value in a file is believed.

- **The `.xcs` is written only when every layer has a power, a speed and a
  number of passes.** If any layer lacks one, the `.xcs` is refused, and
  the refusal names the layer and the setting. The SVG, the PNG and the
  job sheet are written as before. It never falls back to:
  - Studio's own defaults. The S1 extension fills a new object with a
    power of 1 and speeds of 16 to 80 mm/s;
  - the values in xTool's tutorial files. The S1 tutorial has powers of 55
    to 100 and speeds of 5 to 200, for a 10 W module and a material
    nobody chose;
  - anything else.
- **The values written are the job's own**, each with the origin it has
  today: logbook (proven), xTool's published value with its source, or
  typed by hand. The file cannot carry the origin, so the job sheet goes
  on carrying it. The job sheet stays the record and gains one line: the
  file it goes with, and the Studio version that file was checked against.
- **No value is clamped to Studio's limits.** The speed limits found in the
  S1 extension (`xtool-facts.md`) are inferred, and some are surprising: a
  line on the rollers at most 25 mm/s. A value outside them is reported
  and the `.xcs` refused, so that Studio is never left to clamp it
  silently. The limits go into the machine profile, as data, once the
  owner's Studio has shown them (sample E).

## 4. The design

### Where it lives

The writer is a module of `ember-export`, `xcs`, beside `svg` and `png`:
it takes the same artwork and the same job and returns bytes. `ember-job`
decides when one is wanted, as it does for the other files, and the
command line writes it through `io.rs`. **`ember-export` and `io.rs` are
shared code** (`CLAUDE.md`, "Working in parallel"), so building this needs
the owner's approval of three things:

- a new module, `ember_export::xcs`;
- a writer in `io.rs`, `write_project`, reported like the others;
- a reader for Emberline's own `.xcs`, for the read-back. Like `svg::read`,
  it reads what Emberline wrote and nothing else.

On the command line, `job export` gains `--xcs`. In the app, the export
step gains a choice: "Also write a Studio project (.xcs)". It is off until
the owner has run the checks of section 5 on his Studio. When the `.xcs`
is refused, the app says why, beside the files that were written.

### What the writer does

1. **Check first.** The job must pass `Job::validate`, and every layer
   needs its three settings (section 3). The operation must be one the
   writer supports. The values must be inside the S1's limits as recorded
   in the profile. The job must use at most one module, unless sample D
   shows that Studio keeps two in one project. Every problem is reported at
   once, through `Problems`.
2. **Build the document from a fixed skeleton, not from a sample.** The
   writer holds, in code, only the keys this document lists, spelt as
   Studio 1.11.9 writes them. It copies no xTool file and no xTool artwork.
   It writes no cover thumbnail, or a plain one drawn from the job's own
   preview, if sample G shows Studio needs one.
3. **Objects.** One `PATH` object for each welded outline of a vector layer,
   and one `BITMAP` object for each raster layer. Each has a fresh UUID, its
   layer's colour, and its position and size in millimetres on the canvas.
4. **Writer and version fields.**
   - `ua` names Emberline and its version, so the file does not claim to
     come from xTool's software.
   - `version` is the value in the owner's own `.xcs` sample, the one the
     writer was checked against. Studio's conversion may treat a file
     differently by version, and this way it treats Emberline's file as it
     treats the one that was tested.
   - `minRequiredVersion` is empty and `appMinRequiredVersion` is absent, so
     no version gate can trip.
5. **Same bytes everywhere** (decision 10). The UUIDs come from the job's
   own content, not from a random source, and the times from the job. The
   same job then gives the same file, and golden files can be checked in
   CI.
6. **Write whole or not at all**, through `save`, like every other file.

### How Emberline knows the file is right

- **The read-back.** `xcs::read` reads the file back into a job's layers,
  settings, mode, module, sizes and pixels. A contract test, like those
  for the SVG and the PNG, checks every value against the job it came
  from, for every golden job. It also checks the Passthrough density, the
  picture's pixels over its size in lines per cm, against the layer's
  interval.
- **The owner's samples, kept as data.** The samples of section 8 contain
  only Emberline's own calibration artwork, so they are kept in the
  repository (`testdata/xtool/`, with the Studio version in each name),
  once they have passed the check in section 8. A test compares Emberline's output with the
  newest sample of the same kind: the same keys, nested the same way, with
  values of the same type and spelling. When Studio changes what it
  writes, the owner saves the samples again and this test shows exactly
  what changed.
- **The owner's own check, once per Studio version** (section 5).

## 5. Checking it on the owner's Studio

Before the app offers the `.xcs`, and again after every Studio update that
changes the samples, the owner:

1. opens each `.xcs` Emberline wrote for the golden jobs (flat vector, flat
   Passthrough, infrared, rollers, chuck);
2. clicks each layer and compares Studio's panel with the job sheet:
   processing type, power, speed, lines per cm (or the locked Passthrough
   value), passes, bitmap mode, module, rotary attachment and diameter;
3. checks each object's size and position against the job sheet, and on
   the rotary which way up it is;
4. saves one of them again from Studio as `.xcs`, and Emberline reads that
   file back and compares, which shows whether Studio silently replaced any
   value;
5. burns nothing until all of that matches.

The checklist goes into `PLAN.md`'s testing checklist with the feature.

## 6. Risks

In order of how much harm each could do.

1. **A setting that is accepted and misread.** Studio repairs rather than
   refuses (`xtool-facts.md`). A misspelt `bitmapMode` (`Passthrough` with
   a capital, for one) or a value Studio does not expect may give a file
   that opens normally with a different setting in effect. Passthrough
   also falls back to Grayscale, noting it only in Studio's log, when
   Studio lacks the picture's raw pixels.
   - *What answers it:* spellings taken only from the owner's samples, the
     read-back, the owner's check, and the job sheet as the record. This
     risk is why the `.xcs` is an addition and the job sheet stays.
2. **xTool changes the format, or how it reads it, in an update.** That has
   already happened once: `.xs` came in 1.7 in 2026, and the S1 tutorial
   was converted in June 2026. What it would mean for Emberline:
   - *Studio still opens `.xcs` through its conversion.* Most likely
     nothing changes: Emberline uses no feature new since 1.7, and an old
     `.xcs` is exactly what the conversion exists for.
   - *A key is renamed or a new one becomes needed.* The file opens, but a
     setting may read wrong (risk 1). The owner's re-saved samples and the
     comparison test show it. Until they have been re-saved, the job sheet
     says which Studio version the `.xcs` was checked against.
   - *Studio raises a version gate against old files,* for instance by
     refusing an `.xcs` below some version. Studio would then say so
     plainly when the file is opened, and the SVG and PNG are there as
     before.
   - *Studio stops opening `.xcs`.* xTool documents that 1.7 and later open
     it, and offers it as the format for compatibility, so this would
     probably be announced. The answer is an `.xs` writer, the same design
     with a different container (section 7).

   Emberline cannot see which Studio version is installed without reading
   another program's files, which it does not do. The owner's discipline
   after updates (section 5) is the guard. The alternative, the app reading
   the version of `xTool Studio.exe` from where Studio installs itself, was
   declined by the owner (section 9, decision 6).
3. **The rotary, turned twice or not at all.** For the SVG and PNG,
   Emberline turns a rotary job's artwork a quarter (`ember_geom::turn`),
   because the rotary takes the place of the Y axis. In Studio's rotary
   mode the canvas may already be laid out for the rotary, and the artwork
   would then be wanted unturned. The rotary's turning itself is still
   inferred (`AXIS_CONFIRMED` is `false`). Samples E and F show how Studio
   lays out a rotary canvas. The burn in `docs/geometry.md`, section 15,
   still settles the direction. **No rotary `.xcs` is written until both
   are known.**
4. **Position on the bed.** Where Studio's canvas origin lies, and how it
   relates to Emberline's placement, is inferred from xTool's own files
   only. Samples A to C settle it.
5. **Two modules in one job.** Whether one project can hold objects for the
   blue and the infrared module is not known. Until sample D shows it can,
   the writer refuses a job that uses both.
6. **Greyscale pictures.** Whether Studio's `grayscale` mode engraves grey
   levels as power, unchanged, is already open (`xtool-facts.md`). Until a
   burn settles it, the writer refuses `GrayscaleEngrave`. Writing it would
   send a picture through processing nobody has measured.
7. **Speed and power limits.** These are inferred and incomplete.
   Emberline refuses values outside them (section 3), so a wrong limit can
   only refuse too much, never pass too much. Sample E checks them.
8. **Size of the file.** A picture inline in base64 is a third larger than
   the PNG. A 45-megapixel 1-bit raster is about 6 MB as a PNG at most, so
   an `.xcs` holding one would be about 8 MB.
9. **Interoperability, not imitation.** The file names Emberline as its
   writer. It contains only Emberline's artwork and settings, nothing of
   xTool's: no artwork, no material values, no code. It is made offline
   and is sent nowhere, which keeps rule 6.

## 7. What is not proposed

- **The `.xs` format.** It is kept for the day Studio stops opening `.xcs`.
  Then the same skeleton and the same checks would write the v2 layout:
  `project.json`, a canvas, a device file with one profile and one binding
  per layer, and pictures under `resources/` named by their SHA-256. It
  needs a zip writer: either a dependency, which is the owner's to allow,
  or a store-only writer written here, which needs only CRC-32.
- **Reading xTool's project files** for any purpose other than Emberline's
  own read-back and the comparison with the owner's samples.
- **Material library values.** xTool's library is in the files, but brief
  section 5 asks for xTool's *published* settings with a source, and a
  value inside a tutorial file is not a published setting.

## 8. Sample files the owner needs to save

These are what the writer is built and tested against. Each answers
questions that xTool's own files leave open. Make them on the PC that runs
the laser, with the S1 selected in Studio as it is when burning: the 20 W
blue module, and the riser if it is fitted.

**The numbers below are markers, not settings.** Each is chosen to be easy
to find in a file and different from every other. **Do not run any of
these projects on the laser.** None of the numbers is a setting for any
material, and none goes into Emberline.

### Before starting

1. In Studio's settings or About panel, note the exact version number.
   Every file name below starts with it, written `<ver>`, for example
   `1.11.9`.
2. Make the calibration files:
   `cargo run -p emberline-cli -- export calibration -o <folder>`. That
   folder then holds `layers-filled.svg`, `layers-scored.svg`,
   `square-100mm.svg` and `square-100mm.png`.
3. Save every project twice: **File, Save As**, then choose "Project File
   (.xcs)" once and "Project File (.xs)" once. Keep both. The `.xs` copy
   shows what Studio now treats as the real form of the same project.
4. Change nothing that a step does not mention. A setting left as Studio
   showed it is part of what the sample records.

### The samples

**A. Empty: `<ver>-A-empty`.** A new project, the S1 selected, flat
(not rotary), nothing on the canvas. Save. This is what Studio writes
around the objects.

**B. Flat vectors: `<ver>-B-flat-vector`.**

1. A new project, flat. Import `layers-filled.svg`, then
   `layers-scored.svg`, and leave both where they land.
2. Black filled square: **Engrave** (filled), power 11, speed 111, lines
   per cm 123, passes 2.
3. Red filled square: Engrave (filled), power 12, speed 112, lines per cm
   77, passes 3.
4. Blue scored square: **Score** (line), power 13, speed 113, passes 4.
5. Leave every other square as Studio set it. Save.

**C. Flat pictures: `<ver>-C-flat-bitmap`.**

1. A new project, flat. Import `square-100mm.png` three times, and move the
   copies apart without resizing them.
2. First copy: bitmap mode **Passthrough**, power 14, speed 114, passes 1.
   Write down the lines per cm that Studio shows, greyed out, for this
   copy.
3. Second copy: **Jarvis**, power 15, speed 115, lines per cm 125, passes 2.
4. Third copy: **Grayscale**, power 16, speed 116, lines per cm 125,
   passes 3.
5. Save.

**D. Infrared: `<ver>-D-infrared`.**

1. Open B. Switch the laser module to the **2 W infrared** wherever Studio
   offers that choice for the S1.
2. Blue scored square: power 17, speed 117.
3. Save under the new name.
4. Then try to give one object the blue module and another the infrared,
   in the same project. If Studio allows it, save that as
   `<ver>-D2-two-modules`. If it does not, note what it said.

**E. Rotary on rollers: `<ver>-E-rotary-roller`.**

1. A new project. Choose the rotary processing mode, the **roller**
   attachment, and a diameter of 80 mm.
2. Import `square-100mm.svg` and `square-100mm.png`.
3. Square (vector): Engrave (filled), power 18, speed 18, lines per cm 118,
   passes 1.
4. Picture: Passthrough, power 19, speed 19.
5. Before saving, take a screenshot of the canvas, which shows which way
   round Studio lays out a rotary canvas.
6. Type 30 into a Score speed (apply Score to the square for a moment,
   then put it back to Engrave) and note what Studio does with it: does it
   accept it, change it, or refuse it?
7. Save.

**F. Rotary in the chuck: `<ver>-F-rotary-chuck`.** As E, with the
**chuck** attachment and a diameter of 70 mm, with powers 20 and 21 and
speeds 20 and 21. Take the screenshot too. Skip step 6. Save.

**G. Studio's own round trip: `<ver>-G-resaved`.** Open the `.xcs` of C,
change nothing, and Save As `.xcs` under this name. Comparing the two
shows what Studio rewrites when it saves an `.xcs` it has read: version
fields, picture adjustments, keys it adds or drops.

### What to hand over

The `.xcs` and `.xs` of each sample, the two screenshots, and a short note:

- the Studio version;
- the lines per cm Studio showed for Passthrough in C;
- what happened with two modules in D;
- what happened with the speed of 30 in E;
- anything Studio said while saving.

Put them in one folder and tell the session where it is. They are kept in
the repository, under `testdata/xtool/`, once they have passed the check
below (section 9, decision 5).

### The check before they are kept

A project file can say more about where it was made than its artwork does.
Before any sample is committed, the session checks every JSON document in
it, the ones inside each `.xs` included, for:

- **Fields that can identify the machine or an account.** Studio's model of
  a project has a `snCode` (a machine's serial number), and a project can
  carry `projectTraceID`, cloud ids (`contentId`, `cloudProjectId` and the
  like) and `customProjectData`.
- **The text of `ua` and `meta`.** These give the program, its version and
  the operating system. Check that they name no person and no computer.
- **Text that names the computer or a person:** the PC's name, the Windows
  user name, an e-mail address, a path with `\Users\` in it, an IP or MAC
  address, and the S1's serial number as Studio's device panel shows it.
  The owner gives the session the serial number and the PC's name to
  search for.
- **Pictures.** The cover thumbnails and the pictures under `resources/`
  should show only Emberline's calibration artwork.

Where something is found, the committed copy has the value replaced by a
plain placeholder of the same type (an empty string, a zero), and a
`README.md` beside the samples lists every replacement. A sample whose
value cannot be replaced without changing what it tests stays out of the
repository and is kept by the owner. The check is run again on every new
set of samples.

**When to make them again:** after any Studio update, all of A to G, with
the new version in the names, before an `.xcs` from Emberline is trusted
with that version.

## 9. What the owner decided

The owner answered all six questions on 2026-12-11. Decision 34 in
[`decisions.md`](decisions.md) records them.

1. **Build it?** *Yes, as an extra file beside the SVG, the PNG and the job
   sheet, never in their place.*
2. **`.xcs` or `.xs`?** *`.xcs`, as proposed: one JSON file, simpler to
   write and to check. If Studio ever stops opening `.xcs`, the design
   moves to `.xs` (section 7).*
3. **The changes to shared code** in section 4 (the `xcs` module in
   `ember-export`, `io::write_project`, and the reader for the read-back)?
   *Approved. No other session is working on that code.*
4. **The refusals**: no `.xcs` without power, speed and passes on every
   layer, and none for greyscale pictures, two modules or rotary jobs until
   the samples and the burns above settle them? *Approved: this keeps the
   rule never to invent a setting.*
5. **Keep the samples in the repository?** *Yes, after the session has
   checked that they hold no PC name, serial number or account details*
   (section 8, "The check before they are kept").
6. **Should the app read Studio's installed version** (risk 2)? *No. The
   owner's check after each Studio update (section 5) is enough, and reading
   another program's installation is fragile platform code.* The job sheet
   still says which Studio version the `.xcs` was checked against.

## 10. The order of work, if approved

Each step is gated on the samples named.

1. The owner saves samples A to G. Their facts go into `xtool-facts.md`,
   moving from inferred to "checked on the owner's Studio".
2. Flat jobs on the blue module: vector and Passthrough layers, the
   read-back, the contract test, golden files, `--xcs` on the command line,
   and the owner's check (section 5). Gated on A, B, C and G.
3. The infrared module. Gated on D.
4. The rotary, rollers and chuck. Gated on E and F, and on the rotary burn
   of `docs/geometry.md`, section 15.
5. The app's choice to write an `.xcs`, offered once step 2 has passed the
   owner's check.
