# Decisions

Why Emberline is built the way it is. Each entry says what was decided, why,
and who decided. Entries marked **needs the owner's answer** were settled
provisionally in Phase 0 so that work could go on; they are also listed in
`PLAN.md`.

The specification is [`brief.md`](brief.md). The types these decisions
produced are described in [`shared-types.md`](shared-types.md).

---

## 1. One Cargo workspace, with the app as a non-default member

The engine crates, the command line, the fixture generator and the Tauri
shell (`app/src-tauri`) are one workspace with one `Cargo.lock`.

- One lockfile means the app ships exactly the dependency versions the engine
  was tested with through the command line.
- The shell is left out of `default-members`, so plain `cargo test` and
  `cargo clippy` cover the engine without building Tauri or needing a web
  view. An engine workstream never pays for the app; `-p emberline-app`
  reaches it.

## 2. A ninth crate, `ember-fixtures`, for test support

Brief section 6 lists eight crates. The fixture generator needed a home, and
it is a ninth, `crates/ember-fixtures`, that is never a dependency of shipped
code.

- It is a library as well as a generator: every engine crate lists it under
  `[dev-dependencies]`, so a test can draw a shape, a line of text or a
  45-megapixel synthetic photo, get the exact artwork an image was drawn from,
  and rasterize a traced result to compare with its input.
- The committed images under `testdata/fixtures` are written by
  `cargo fixtures`, and a test fails if they are not exactly what the
  generator makes.

## 3. `ember-core` holds more than the five types the brief names

The brief asks for units, `MachineProfile`, `Material`, `Job` and an error
type. `ember-core` also has:

| Addition | Why it has to be shared |
|---|---|
| `Raster<P>`, `BurnRaster` | Photo produces the machine raster; preview and export consume it; trace and geometry read and write rasters. |
| `VectorArt` and its paths | Trace and text produce paths; geometry warps them; preview and export consume them. |
| `ToneCurve` | The calibration read-back (ember-sim) produces it and the photo pipeline (ember-photo) applies it. Those are two parallel workstreams. |
| `LaserSettings`, `Setting`, `SettingOrigin` | A job, the logbook and the job sheet all carry settings and must agree on what "proven" means. |
| `ObjectShape`, `RotaryMode`, `Operation`, `SourceKind` | Parts of `Job` that geometry, preview, export and the app all read. |
| `ModuleId`, `MaterialId` | The logbook is keyed on material, module and operation. |

Phase 1 workstreams may not change `ember-core`, so a type that two of them
exchange and that is missing from it would be invented twice, differently.
Each addition is the smallest form of the type: a container or a record, with
only the operations the type cannot do without. **The owner reviews these
before Phase 1**; any of them can be taken out.

What was deliberately left out, for the workstream that owns it: placement of
the design on the bed or the object and the handle zone (ember-geom), the
logbook entry and its storage (ember-sim), every algorithm's own parameters,
and reading or writing image and vector files.

## 4. JSON conventions and the document wrapper

- Keys are `snake_case`, the same in Rust, in files and in TypeScript, so a
  name can be searched for across all three.
- A unit is part of the key: `_mm`, `_mm_per_s`, `_percent`, `_w`, `_nm`. A
  key ending in `_mm` holds a number or an object whose numbers are all
  millimetres.
- Unknown keys are an error, so a misspelt key is noticed.
- A file is wrapped as `{ "format", "version", "data" }`. Opening the wrong
  kind of file, or one from a newer Emberline, gives a plain message. Values
  passed to and from the app are the bare `data`.

## 5. The machine grid is defined in one place

Brief 4.2 calls resampling to the machine grid the most important quality
rule: one image pixel is one laser line. `LineInterval` is the only place a
physical size becomes a pixel count (`pixel_count`, `grid_size`), rounding to
the nearest line. A size that is not a whole number of lines is engraved at
the nearest size that is, and `physical_size` reports it. `BurnRaster` carries
its pitch so nothing downstream resamples.

## 6. The tone chain, and what a tone curve is

Three quantities, each 0 to 1, are kept apart by name everywhere:

1. **luminance**: how bright a point of the picture is;
2. **mark**: how strongly that point of the material is changed;
3. **burn**: what the laser is asked for (dots fired, or power).

All three are in linear light, because brief 4.2 puts the tone pipeline
there: luminance is the picture's light with its file's transfer curve
undone, and mark is how far the material's reflectance has moved from
untouched towards fully marked. On that scale a half-covered field with no
dot gain reflects exactly half-way, so an ideal material has the identity
curve, and the calibration read-back has to linearize its photo before
measuring.

`BurnResult::mark_for_luminance` is the only place light-burning materials
are inverted. A `ToneCurve` is the *measured response* of a material, burn to
mark, as read off a calibration card. The photo pipeline asks it for the burn
that gives a wanted mark (`burn_for`); the preview can use it forwards
(`response`).

The brief speaks of "the tone curve and dot-gain value" without defining the
second. Here dot gain is `response(0.5) - 0.5`, the print trade's tone value
increase at 50%, so it is derived from the curve rather than stored beside
it. **Needs the owner's answer:** workstreams 2 and 5 both build on these
definitions (linear light, the curve as a measured response, dot gain at
50%), so they should be confirmed, or changed, before those two start.

## 7. Unknowns are data, not comments

Brief section 2 lists figures that are unconfirmed. Each is represented so
that code relying on it can say so:

- spot orientation: `SpotOrientation::Unconfirmed`, under which
  `LaserModule::effective_spot` uses the longer axis both ways, as the brief
  instructs;
- the riser's 133.5 mm limit: `max_object_height_confirmed: false`;
- the working area, where sources disagree: `working_area_confirmed: false`.

`MachineProfile::unconfirmed()` lists what is still open, for the first-run
checklist. The measurements the brief's section 10 asks for (clearance at each
base plate position, rotary stack heights) are not in the profile yet: the
fit check takes them as inputs, and their final shape depends on ember-geom's
derivation.

## 8. No invented numbers, by construction

Power, speed and passes are each optional and each carry a `SettingOrigin`:
`Logbook` (proven), `Published` with its source, or `Manual`. There is no
variant for a built-in guess, and `Material` has no settings at all. The
example job has none.

## 9. Vector artwork: lines and cubics, non-zero winding

A path is straight lines and cubic Béziers. Quadratic font curves are raised
to cubics exactly. Filled artwork uses the non-zero winding rule, the default
of an SVG `<path>`, with holes running the opposite way to their outline, so
export never depends on xTool Studio honouring a `fill-rule` attribute.

## 10. Output must be reproducible to the bit

CI checks committed files on Windows and Linux, and golden files will be
checked the same way. Rust's `f64::sin`, `cos`, `exp`, `ln`, `powf` and their
relatives call the platform's maths library and are documented as not
deterministic across platforms; a difference in the last bit is enough to flip
a threshold or change a dither.

- `ember-fixtures` avoids them entirely: its own generator for randomness, its
  own sine and cosine built from arithmetic, and otherwise only `+ - * /` and
  square roots, which are exact everywhere.
- `ember-core` needs none.
- **Needs the owner's answer:** the engine will need trigonometry and powers
  (taper maths, text on arcs, halftone angles, gamma). The clean way is the
  `libm` crate, a pure-Rust maths library that gives the same result on every
  platform. It is outside the brief's plumbing categories, so it needs a yes.
  Until then: lookup tables, integer arithmetic, or a hand-written function
  as in `ember_fixtures::math`.

## 11. One error type; four exit statuses

`ember_core::Error` has five variants by who is at fault: `Invalid` (the
input; lists every problem by field), `Io` (always with the path), `Format`
(the data read), `Unsupported` (this build) and `Other` (a wrapped
dependency error). It serializes as `{ kind, message, problems }` for the
app. The command line exits 0 on success, 1 on failure, 2 on invalid input
and 3 for a command that is not implemented yet.

## 12. The product name is written in two places

Open question 4 of the brief is the final name, and the brief asks that a
rename be a one-line change. `ember_core::APP_NAME` is the one place the name
is written in code: the command line, the window title and the app's
commands read it. Tauri reads `productName` from static JSON and cannot
reference code, so that is a second copy; the front end is built from it, and
a test in `app/src-tauri` fails if the two differ. A rename is therefore two
lines, and the test names the second. Crate names, the binary name
`emberline-cli` and the bundle identifier are identifiers, not display names,
and stay as they are.

## 13. The app shell

- **Dark and light only.** The owner decided on 2026-12-08: no accent presets
  or other theme options. The shell follows the system and offers Light and
  Dark as overrides. See [`aurora-theme.md`](aurora-theme.md).
- **No plugins.** The shell needs none yet; the theme choice is kept in the
  web view's own storage.
- **The window is made in code**, not in `tauri.conf.json`, so its title
  comes from `APP_NAME`. On Windows it has no native frame and the interface
  draws the title bar, as Marklet does; on macOS the title bar is
  see-through.
- **No network.** The content security policy names no remote origin, a guard
  refuses to load any other page into the window, and the window has window
  permissions only. Tests in `app/src-tauri/src/lib.rs` hold the
  configuration to that, and the smoke test checks that the running app
  requests nothing from anywhere else.
- The dev server uses port 1430, so it can run beside Marklet's on 1420.
- The identifier is `us.darkstardev.emberline`, after Marklet's.
- The icon is a placeholder drawn from the Aurora glow colours.

## 14. Continuous integration

Two jobs, each on Windows and Linux: the engine (format, lint, tests,
performance budgets, documentation) and the app (types, build, front-end
tests, lint and tests of the shell, and on Windows a smoke test that starts
the real app). The toolchain is pinned in `rust-toolchain.toml`, so a new
Rust release cannot break the lint overnight; bump it on purpose.

Performance budgets are tests marked `#[ignore]` and named `perf_*`, run in a
release build by their own step. There are none yet; the step is there so
that workstream 2 does not have to edit the workflow.

The repository is private, so Actions minutes are metered, and GitHub bills
Windows runners at a higher rate than Linux ones. The app job on Windows is
the expensive one.

## 15. Dependencies in use

Every direct dependency, and where it stands against the rule in brief
section 9. All are MIT or Apache-2.0 licensed unless noted; no dependency is
GPL-only.

| Dependency | Used by | Why | Standing |
|---|---|---|---|
| `clap` | command line, fixture generator | argument parsing | plumbing, section 6 |
| `png` | fixture generator | writing and reading the test images | plumbing, section 6 |
| `tauri`, `tauri-build` | app shell | the app framework | named by the brief |
| `serde`, `serde_json` | everything | JSON files (brief 4.6) and Tauri commands, which require them | **outside the four categories; needs the owner's yes** |
| `react`, `react-dom`, `typescript`, `vite`, `@vitejs/plugin-react`, `@tauri-apps/api`, `@tauri-apps/cli` | app | the stack the brief names, as in Marklet | named by the brief |
| `@fontsource/inter`, `@fontsource/jetbrains-mono` | app | the Aurora fonts, bundled so nothing is fetched (SIL OFL 1.1) | part of the Aurora look |
| `vitest`, `jsdom`, `@types/react`, `@types/react-dom` | app tests and types | test runner and types, as in Marklet | development only |

Not used, though common: `thiserror` (the error type is written by hand),
`image` (no decoding is needed yet), any Tauri plugin, any linter or formatter
for the front end beyond `tsc` (Marklet has none either).

## 16. What Phase 0 found that the brief does not settle

These are questions, not decisions. They are in `PLAN.md` too.

1. **Four material families or six?** Section 3 says "all four material
   families" above a table of six rows. `MaterialFamily` has all six; the two
   whose burn result varies (acrylic; metal and plastic) have no family-wide
   result and only black acrylic as a built-in material.
2. **The do-not-laser list** (section 5) belongs to no workstream. It fits
   `ember-core` beside `Material`, and needs cited sources.
3. **Reading image files** (PNG, JPEG, phone photos) belongs to no crate:
   `ember-export` only writes. Trace, photo and the card read-back all need
   it, in the command line and in the app.
4. **Writing files before Phase 2.** `ember-export` is built in Phase 2, but
   workstream 4 is done when names "export as valid path-only SVG" and every
   workstream must expose its feature through the command line. Each will
   need a minimal writer of its own unless a small part of `ember-export` is
   brought forward.
5. **`libm`**, decision 10.
6. **`serde`**, decision 15.
7. **Dot gain**, decision 6.
