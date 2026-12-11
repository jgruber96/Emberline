# Emberline — project brief

A desktop app that turns any photo, drawing, logo or name into a file that
engraves well on the first try. It prepares artwork; xTool Studio still runs
the laser.

- Owner: DarkstarDEV
- Platforms: Windows x64 first, macOS Apple Silicon second
- Status: new project, nothing built yet
- Name: Emberline. Keep the display name in one config constant anyway, so a
  later rename is a one-line change.

---

## 1. Why this exists

Getting artwork ready for a diode laser is mostly guesswork today: trace the
image somewhere, guess a size, guess whether to invert it, guess settings, burn
a tumbler, find out. Emberline replaces the guessing with four things:

1. Conversion that is aware of the laser (spot size, line spacing) and the
   material (does the burn come out light or dark?).
2. Geometry that is aware of the object (flat, cylinder, tapered tumbler).
3. A preview that predicts what the burn will look like before any material
   is used.
4. A logbook that remembers what worked, so every job after the first on a
   material starts from the owner's own proven settings.

### Goals

- From source image to engraving-ready file in under two minutes for common jobs.
- Output that xTool Studio imports at exactly the intended physical size, with
  no resampling surprises.
- Fully offline. No accounts, no telemetry, no network calls.
- A core engine that is tested headlessly, with no GUI and no laser required.

### Non-goals (v1)

- Driving the laser directly. Studio does that.
- Being a general vector editor. Emberline prepares and places; it does not
  replace Inkscape or Illustrator.
- Cutting workflows (kerf, tabs, nesting). Engraving only for v1.
- Supporting other brands' machines. The machine profile is data, so others
  can be added later, but only the profile in section 2 is tested.

---

## 2. The owner's setup (the default machine profile)

These values are the built-in default profile. Every one of them must be
editable in Settings, because published figures vary between sources.

| Item | Value | Notes |
|---|---|---|
| Machine | xTool S1, enclosed | |
| Main module | 20 W blue diode | Spot 0.08 x 0.06 mm |
| Second module | 2 W infrared, 1064 nm | Spot 0.03 x 0.03 mm; for metal, plastic, black acrylic |
| Working area | 498 x 319 mm | One reseller lists 498 x 330 mm for some modules; confirm against the bed size Studio shows |
| Top speed | 600 mm/s | |
| Riser base | xTool S1 Riser Base (the open one that takes the machine out of Class 1) | Max object height 133.5 mm, inferred from xTool's Class 4 riser figure; 42 mm without. Riser is 106 mm tall; its base plate adjusts across four height positions |
| Rotary | RA2 Pro | Roller 3-198 mm, chuck 0-100 mm, sphere 25-100 mm, ring 11-70 mm diameter |
| Control software | xTool Studio | Formerly xTool Creative Space (XCS) |

Unknowns to confirm before relying on them: the 133.5 mm height limit (the
riser's own product page does not print a number, so measure once), and which
way the 0.08 mm and 0.06 mm spot axes run relative to X and Y. Until confirmed,
treat the spot as 0.08 mm in both axes.

Using this riser means the setup is no longer Class 1. The first-run checklist
should say so once and remind the owner about laser safety glasses.

---

## 3. What the owner makes

Everything below is in scope for v1. All four source types must work on
powder coat, wood, slate/stone/glass, leather and acrylic, and each of those
needs a finished end-to-end job. Bare and anodized metal and plastics on the
infrared module are supported by the data but are not required for v1.

**Starts from**

- Photos (high-resolution camera files, up to about 45 megapixels)
- Clip art, logos and silhouettes (often low-resolution, sometimes with JPEG
  artifacts or a non-white background)
- Names and text
- Hand drawings (pencil or marker on paper, photographed with a phone)

**Engraves on**

| Family | Result of the burn | Module | Typical object |
|---|---|---|---|
| Powder-coated tumblers | Light: coating removed, bare metal shows | 20 W blue | Cylinders and tapered tumblers on the rotary |
| Wood | Dark: darker with more energy | 20 W blue | Flat boards, coasters, cutting boards |
| Slate, stone, glass | Light: surface fractures to pale grey or white | 20 W blue | Coasters, tiles, glassware (glass may need a coating) |
| Leather | Dark | 20 W blue | Patches, tags |
| Acrylic | Depends on colour; black acrylic marks pale | 20 W blue or 2 W IR | Sheets, tags |
| Bare and anodized metal, plastics | Varies | 2 W IR | Tags, tools, jewellery |

The "result of the burn" column drives automatic inversion: on light-burning
materials a photo must be inverted so that bright areas of the picture are the
areas that get lasered.

---

## 4. Features

### 4.1 Trace: raster to clean vector

For logos, clip art, silhouettes and hand drawings.

- Background removal and flattening (uneven lighting on photographed paper).
- Perspective correction for drawings photographed at an angle (four-corner
  pick, with automatic page detection as a first guess).
- Threshold with a live preview: global, adaptive, and a cleanup pass that
  removes specks smaller than a size the laser can't reproduce anyway.
- **Outline trace**: filled shapes with smooth Bezier curves, sharp corners
  kept sharp, node count minimized.
- **Centerline trace**: single-stroke paths down the middle of pen lines, for
  drawings and handwriting that should be scored, not filled.
- Multi-tone trace: 2 to 4 grey levels as separate layers, each destined for a
  different power setting.
- Minimum-feature check: highlight strokes and gaps thinner than the laser can
  hold on the chosen material, with one click to thicken them.

### 4.2 Photo: continuous tone to laser dots

- Crop, rotate, and subject isolation (manual mask at minimum; automatic
  subject detection is a stretch goal and must run locally).
- Tone pipeline in linear light: exposure, contrast, local contrast, sharpening
  sized to the output resolution, and a material tone curve from the logbook.
- **Resample to the machine grid.** The output pixel pitch equals the line
  interval chosen for the job, so one image pixel is one laser line and Studio
  never has to resample. This is the single most important quality rule.
- Dithering, all written in-house and selectable:
  error diffusion (Floyd-Steinberg, Jarvis-Judice-Ninke, Stucki, Atkinson,
  Sierra), ordered (Bayer), blue-noise mask, and line or dot halftone at a
  chosen angle and frequency.
- Dot-gain compensation: a burned dot is bigger than a pixel, so mid-tones
  darken. Compensation strength comes from the calibration card (4.6).
- Grayscale output as an alternative to dithering, for materials and settings
  where power modulation gives real tone (mainly wood).
- Automatic inversion from the material's burn result, with a manual override.

### 4.3 Text and names

- Any installed or bundled font, converted to outlines. Studio cannot reliably
  parse SVG text objects, so text is **always exported as paths**.
- Straight, arced and circular text; letter spacing; monograms.
- Bundle a small set of open-licensed fonts (SIL OFL only) so results are the
  same on Windows and Mac. Record each licence in the repo.
- **Batch names**: paste or import a list of names and get one file per name,
  or one sheet with all of them laid out, auto-fitted to a set width. This is
  the "ten tumblers for the team" feature.

### 4.4 Object geometry

- **Flat**: size in mm, placement on the bed, margin check against the
  working area.
- **Cylinder**: enter diameter or circumference. Show the wrap as a percentage
  and as degrees, warn past a configurable maximum (default 40 percent of the
  circumference for a design meant to be seen from one side), and keep clear
  of a handle zone if one is defined.
- **Tapered tumbler**: enter top diameter, bottom diameter and the height
  between them. Then:
  - Chuck mode: every row turns through the same angle, so wider rows are
    stretched. Pre-scale each row horizontally by reference diameter divided
    by local diameter so the engraved design comes out undistorted.
  - Roller mode: surface travel is constant but the object sits tilted. Report
    the tilt and the height difference end to end so the owner can level it.
  - Report the focus error across the design height and warn when it exceeds
    a threshold.
- **Fit check**: does the object, on the chosen rotary mode, clear the module
  with this riser? Inputs are the riser's base plate position (one of four)
  and the measured rotary stack heights; see open questions. The check should
  also recommend which base plate position to use.
- Rotary mode advisor: recommend roller, chuck, sphere or ring from the object
  dimensions and the RA2 Pro ranges in section 2.

### 4.5 Burn preview

A predicted picture of the finished piece, rendered from the actual output
file and the material profile:

- Light-burning and dark-burning materials rendered correctly.
- Dots drawn at the real spot size with overlap, so the preview shows
  mid-tone darkening and lost fine detail honestly.
- For rotary jobs, a simple 3D view of the design wrapped on the object, seen
  from the front and turnable.
- Side-by-side comparison of two dither methods or two line intervals.

The preview is a model, not a promise. The UI says so once, plainly.

### 4.6 Calibration cards and the logbook

- **Cards** are small ready-to-burn files: a grey ramp (dithered and
  grayscale), a dither-method comparison, a line-interval comparison, and a
  text and line-width legibility card. Each card prints its own labels.
- Check first whether Studio's built-in material test already covers a
  power-by-speed grid. If it does, do not duplicate it; Emberline's cards cover
  what Studio's does not.
- **Reading a card back**: after burning the grey ramp, the owner photographs
  it or taps the first and last steps that are distinguishable. Emberline turns
  that into the material's tone curve and dot-gain value.
- **Logbook**: one entry per material, module and operation, holding power,
  speed, line interval, passes, the tone curve, notes and a photo of the
  result. A new job on a known material starts from its logbook entry.
- Stored locally as plain files (JSON plus images) in a folder the owner can
  back up or sync himself.

### 4.7 Export and the job sheet

- **SVG** for vector work: millimetre units on the root element, a viewBox
  that matches, paths only, no text objects, no embedded fonts, no filters.
  One colour per intended Studio layer.
- **PNG** for raster work: exact pixel dimensions for the machine grid,
  1-bit for dithered output, with the resolution written into the file so
  Studio sizes it correctly.
- **Job sheet** (PDF or printable page): thumbnail, physical size, placement,
  rotary mode and object dimensions, module, and the settings to enter in
  Studio. Settings that come from the logbook are marked as proven; settings
  that are generic starting points are marked as untested.
- Studio has an import DPI setting that affects how large an SVG lands on the
  canvas. The first-run checklist must walk the owner through one calibration
  import (a 100 mm square) to confirm sizes match.

---

## 5. Safety content

Lasers start fires and some materials release toxic gas. The app must:

- Keep a "do not laser" list and warn when a material name matches it. PVC
  and vinyl (chlorine gas) head the list. Build the list from reputable
  published sources and cite them in the repo.
- Label every built-in setting as a starting point to be tested on scrap.
- Never ship invented power or speed numbers. Built-in starting points must
  come from xTool's published settings for this machine and module, with the
  source recorded next to each value. If no published value exists, leave the
  field empty and send the owner to a calibration card.

---

## 6. Architecture

```
emberline/
  crates/
    ember-core/      shared types: units, MachineProfile, Material, Job, errors
    ember-trace/     thresholding, cleanup, outline and centerline tracing
    ember-photo/     tone pipeline, resampling, dithering, dot gain
    ember-geom/      flat, cylinder and taper math, warps, fit checks
    ember-text/      font loading, outlines, text on a path, batch names
    ember-sim/       burn preview renderer
    ember-export/    SVG, PNG and job-sheet writers
    emberline-cli/       command-line front end over all of the above
  app/              Tauri 2 shell + React + TypeScript UI
  testdata/         generated fixtures and golden files
  docs/             this brief, decisions, format notes
```

- **Engine in Rust, as a workspace of small crates.** Each crate has no UI and
  no platform dependencies, so it builds and tests on Windows, macOS and Linux.
- **The CLI is a first-class product**, not a debugging aid. Every feature is
  reachable from `emberline-cli`, which is what makes headless testing possible.
- **App shell: Tauri 2 + React + TypeScript**, the same stack as Marklet.
  The UI calls the engine through Tauri commands and never reimplements logic.
- **Look and feel: the Aurora theme**, matching Marklet and SSH Manager
  (dark and light modes only, the same fonts, no accent presets). Reuse tokens
  from the Marklet repo; do not invent a new palette.
  *Changed by the owner on 2026-12-10 (issue #12, decision 27): a theme
  picker, with a neutral theme in ember orange, Ember, as the default and
  Aurora as the other choice, each light and dark. Ember's colours were
  chosen by the owner, not invented; the fonts are unchanged.*
- **Write the core algorithms in-house.** Tracing, dithering, warping and the
  preview are the point of the project. Third-party crates are fine for
  plumbing only: image decoding and encoding, font file parsing, PDF writing,
  argument parsing, JSON (`serde`, `serde_json`) and cross-platform maths
  (`libm`). Do not copy code from GPL projects (notably potrace);
  implementing a published algorithm from its paper is fine.
- Long operations run off the UI thread and report progress. A 45-megapixel
  photo must stay interactive: preview at screen resolution, full resolution
  only on export.

---

## 7. Testing

The engine must be provable without a laser.

- **Generated fixtures.** Test images are produced by code (shapes, ramps,
  text, synthetic "photographed paper" with gradients and noise). No
  third-party artwork in the repo.
- **Trace round trip.** Rasterize the traced vector and compare with the
  input: overlap score above a threshold, node count below a budget, corners
  within a tolerance.
- **Dither properties.** Mean tone preserved within a tolerance per region;
  output strictly 1-bit; deterministic for a given seed; no directional
  artifacts beyond a measured limit for the blue-noise method.
- **Geometry.** Forward warp followed by inverse warp returns the original
  within a tenth of a pixel. Known cylinders and tapers checked against
  hand-computed values.
- **Export contract.** Every SVG parses, declares millimetres, contains only
  paths, and has the stated physical size. Every PNG has the stated pixel
  size and resolution.
- **Golden files** for end-to-end jobs, with a documented way to regenerate
  them on purpose.
- **Performance budgets** checked in CI: for example, full-resolution dither
  of a 45-megapixel image within a set time on the CI runner.
- CI runs format, lint and the full test suite on every pull request.

---

## 8. Build plan

### Phase 0: foundation (one session, must finish first)

Workspace scaffold, `ember-core` shared types, CLI skeleton, CI, fixture
generator, CLAUDE.md with the rules from this brief, and the empty Tauri app
that launches on Windows with the Aurora theme. Everything after this depends
on the shared types, so they are reviewed before fan-out.

### Phase 0.5: shared plumbing (one session, before fan-out)

The pieces no workstream owns, built before the shared code is frozen:
reading image files, the SVG and PNG writers brought forward from
`ember-export`, the do-not-laser list, the shared warp type, `libm`, and
build checks that skip jobs a change cannot affect. The owner's answers to
the questions Phase 0 raised are recorded in `docs/decisions.md` here.

### Phase 1: six parallel workstreams

Each runs in its own session on its own branch and touches only its own crate
plus tests, which keeps merges clean.

| # | Workstream | Crate | Done when |
|---|---|---|---|
| 1 | Trace | ember-trace | Outline and centerline pass the round-trip suite |
| 2 | Photo | ember-photo | All dither methods pass property tests; machine-grid resample exact |
| 3 | Geometry | ember-geom | Cylinder, taper and fit checks pass hand-computed cases |
| 4 | Text | ember-text | Straight, arced and batch names export as valid path-only SVG |
| 5 | Preview and calibration | ember-sim | Preview renders both burn types; cards generate; ramp read-back yields a tone curve |
| 6 | App UI | app | All screens navigable against mocked engine commands |

### Phase 2: integration

Wire the UI to the real engine, build the export and job-sheet writers
(`ember-export`), run end-to-end golden jobs, package a Windows installer.

### Phase 3: real-world loop (needs the laser)

Calibration import in Studio, burn the cards, read them back, run one real job
per material family, and fix whatever the real world disagrees with.

### Phase 4: later

macOS build and signing, automatic subject isolation, direct Studio project
file output if the format proves safe to write, more machine profiles.

---

## 9. Working rules for Claude Code

- One feature branch per workstream; open a pull request to `main`; the owner
  merges. Never push to `main` directly.
- Keep `PLAN.md` current: what is done, what is next, how to test it.
- Every feature ships with tests and a line in the testing checklist.
- When a fact about xTool Studio or the S1 matters (file format behaviour,
  layer handling, settings ranges), look it up in xTool's current support
  documentation and record the source in `docs/`. Do not rely on memory.
- Ask before adding any dependency outside the plumbing categories in
  section 6.
- No network calls in the shipped app. No analytics.

---

## 10. Open questions for the owner

1. Riser height limit: measure the real clearance at each of the four base
   plate positions and replace the inferred 133.5 mm.
2. Rotary stack heights: with the RA2 Pro in roller mode and in chuck mode,
   how far is the top of a standard tumbler from the bed? (Needed for the fit
   check; a tape measure is fine.)
3. Does Studio split an imported multi-colour SVG into layers by colour on
   his version? (Five-minute test with a file Emberline generates.)
4. Final name.
5. Where should the logbook folder live by default, and should it sync
   between the Windows PC and the Mac?
6. In Studio's lines-per-cm field: is a fraction such as 166.67 accepted, and
   is a value above 300 accepted? Until answered, Emberline offers whole
   numbers from 10 to 300 only.
7. Does an imported PNG land on Studio's canvas at the size its recorded
   resolution says?
