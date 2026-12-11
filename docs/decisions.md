# Decisions

Why Emberline is built the way it is. Each entry says what was decided, why,
and who decided. The questions Phase 0 put to the owner were answered on
2026-12-08, before Phase 0.5; each answer is recorded in the entry it
concerns, and decision 16 lists them together. Decisions 18 to 23 are Phase
0.5's own.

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
- Since Phase 0.5 it also makes JPEG files (`jpeg::encode`), because the
  reader has to be tested on them and the repository holds no third-party
  artwork; and it holds a counting allocator (`alloc::Counting`), which is
  how a memory budget is measured.

**The one `unsafe` in the repository** is that allocator. Rust declares the
allocator trait unsafe, so one cannot be written otherwise, and the
workspace forbids `unsafe` code. The fixture crate never ships, so it alone
writes its lints out with `unsafe_code = "deny"` and allows the one
implementation by name; everything that ships still forbids it. A test in
the crate fails if its lints and the workspace's drift apart in any other
way, or if a second allowance appears.

*Since decision 29 the app's shell does the same for the three calls to
WebView2 that tell it when its web view has ended; every engine crate and
the command line still forbid `unsafe`.*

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
only the operations the type cannot do without. **Approved by the owner on
2026-12-08.**

Phase 0.5 added the pieces Phase 0 found missing, for the same reason:

| Addition | Why it has to be shared |
|---|---|
| `Picture`, `LinearImage` | What the reader returns: a file's pixels in whichever of eight layouts it had. Trace, photo and the card read-back all start from one, and would each have written their own way to linear light and their own treatment of alpha. |
| `color::srgb16_to_linear`, `luminance16` | The crossing to linear light for 16-bit files, by the same arithmetic as for 8-bit ones. |
| `Warp`, `Identity` | Geometry makes a warp; the photo resample and vector warping apply it. Neither crate may depend on the other (decision 21). |
| `LineInterval::offered` and its checks | Every crate that lets a person choose an interval, or is handed one, has to offer and check the same ones (decision 20). |
| `safety`: the do-not-laser list | It belongs to no workstream, and the app, the command line and the job sheet all show it (decision 22). |

What was deliberately left out, for the workstream that owns it: placement of
the design on the bed or the object and the handle zone (ember-geom), the
logbook entry and its storage (ember-sim), and every algorithm's own
parameters. Reading and writing files are not in `ember-core` either: they
are two shared crates of their own, `ember-import` and `ember-export`
(decisions 18 and 19).

## 4. JSON conventions and the document wrapper

- Keys are `snake_case`, the same in Rust, in files and in TypeScript, so a
  name can be searched for across all three.
- A unit is part of the key: `_mm`, `_mm_per_s`, `_percent`, `_w`, `_nm`. A
  key ending in `_mm` holds a number or an object whose numbers are all
  millimetres.
- Unknown keys are an error, so a misspelt key is noticed. That holds inside
  the enumerations that carry data too (`ObjectShape`, `SettingOrigin`), which
  have their own reading code for it: serde's own lets extra keys through
  there.
- A file is wrapped as `{ "format", "version", "data" }`. Opening the wrong
  kind of file, or one from a newer Emberline, gives a plain message. Values
  passed to and from the app are the bare `data`.
- Reading tells two failures apart. A file that is not what was expected (not
  JSON, another kind of document, another version) is `Error::Format`. A
  document of the right kind whose contents do not read (a missing or unknown
  key, a value of the wrong type or out of range) is `Error::Invalid`, with
  the line and column: the file is the user's input, and the fix is a value
  in it.
- A number read back is bit for bit the number written (`serde_json` is built
  with `float_roundtrip`). Sizes, intervals and tone curves pass through files
  on their way between the app, the logbook and the engine, and must not
  drift on the way.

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

Image files are not in linear light: their values follow the sRGB curve.
`ember_core::color` is the one crossing between the two (`srgb_to_linear`,
`linear_to_srgb`, and `luminance` with the BT.709 weights; since Phase 0.5
the same for 16-bit values, and `Picture::luminance` for a whole picture),
shared because the photo pipeline, the preview and the card read-back must
all cross the same way, and written without the platform's `powf` so that
they cross the same way on every system (decision 10). A file's values are
taken as sRGB whatever colour profile it declares (decision 18).

The brief speaks of "the tone curve and dot-gain value" without defining the
second. Here dot gain is `response(0.5) - 0.5`, the print trade's tone value
increase at 50%, so it is derived from the curve rather than stored beside
it. **Approved by the owner on 2026-12-08**: linear light, the curve as a
measured response, and dot gain as its gain at 50%. Workstreams 2 and 5 both
build on these definitions.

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
- `ember-core` has one such need, the power of 2.4 in the sRGB curve, and
  meets it the same way: `color` builds its tables from multiplication,
  division and a fixed number of Newton steps.
- **`libm` is approved** (the owner, 2026-12-08) for any engine code whose
  results must be the same on every platform: the trigonometry, powers,
  exponentials and logarithms that taper maths, text on arcs, halftone
  angles and gamma need. It is a pure-Rust maths library that gives the same
  result everywhere. It is a workspace dependency; a crate that needs it adds
  `libm = { workspace = true }` to its own manifest. Its default `arch`
  feature is left on: all it changes is that square roots and fused
  multiply-adds use the processor's own instructions, which are exact by
  definition, so the results are the same.
- **The rule is enforced, not just written down.** `clippy.toml` makes the
  standard library's functions disallowed methods, each with the `libm`
  function to use instead, so `cargo clippy` refuses them everywhere. Six
  sessions working at once would otherwise each have had to remember a
  paragraph. A test that compares with the platform's function, within a
  tolerance, carries a named exemption.
- The two hand-written pieces above predate the approval and stay as they
  are: replacing them would change values that tests and committed fixtures
  pin, for no gain.

## 11. One error type; four exit statuses

`ember_core::Error` has five variants by who is at fault: `Invalid` (the
input: every problem listed by field, or for a file whose contents do not
read, the first problem and where it is), `Io` (always with the path),
`Format` (a file that is not the kind expected), `Unsupported` (this build)
and `Other` (a wrapped dependency error). It serializes as
`{ kind, message, problems }` for the app. The command line exits 0 on
success, 1 on failure (`Io`, `Format`, `Other`), 2 on invalid input
(`Invalid`, and a command line that does not parse) and 3 for a command that
is not implemented yet (`Unsupported`).

## 12. The product name is written in two places

Open question 4 of the brief is the final name, and the brief asks that a
rename be a one-line change. `ember_core::APP_NAME` is the one place the name
is written in code: the command line, the window title and the app's
commands read it. Tauri reads `productName` from static JSON and cannot
reference code, so that is a second copy; the front end is built from it, and
a test in `app/src-tauri` fails if the two differ. A rename is therefore two
lines, and the test names the second.

What does not change with the name, because it identifies rather than
displays: crate names; the program names `emberline-cli` and `emberline`; the
bundle identifier; and the format written into every file (`emberline.job`,
`emberline.machine-profile`), which files already saved would otherwise stop
matching. Messages that speak of the product ("written by a newer ...") take
the name from `APP_NAME`. No test image spells the name either: the lettering
fixture reads ENGRAVING.

## 13. The app shell

- **Dark and light only.** The owner decided on 2026-12-08: no accent presets
  or other theme options. The shell follows the system and offers Light and
  Dark as overrides. See [`aurora-theme.md`](aurora-theme.md). *Replaced on
  2026-12-10 by decision 27: two themes, Ember and Aurora, and light or dark
  as a choice of its own.*
- **No plugins.** The shell needs none yet; the theme choice is kept in the
  web view's own storage.
- **The window is made in code**, not in `tauri.conf.json`, so its title
  comes from `APP_NAME`. On Windows it has no native frame and the interface
  draws the title bar, as Marklet does; on macOS the title bar is
  see-through.
- **No network.** See decision 17.
- The dev server uses port 1430, so it can run beside Marklet's on 1420.
- The identifier is `us.darkstardev.emberline`, after Marklet's.
- The icon is a placeholder drawn from the Aurora glow colours. *Since
  decision 27 each theme has its own; the app's is Ember's.*

## 14. Continuous integration

Two jobs do the checking, each on Windows and Linux: the engine (format,
lint, tests, performance budgets, documentation) and the app (format, types,
build, front-end tests, lint and tests of the shell, and on Windows a smoke
test that starts the real app). The toolchain is pinned in
`rust-toolchain.toml`, so a new Rust release cannot break the lint
overnight; bump it on purpose.

### A job runs only for a change that can affect it

The owner asked for this in Phase 0.5. The repository is private, so Actions
minutes are paid for, and a Windows runner costs about 1.7 times a Linux one
(GitHub's billing page gives $0.010 and $0.006 a minute for the standard
two-core runners; "GitHub Actions billing", read 2026-12-08). The app job on
Windows, which builds the shell and starts it, is the dearest of the four.

| Job | Runs when the change touches |
|---|---|
| engine | a crate (`crates/`), the test data (`testdata/`), `docs/do-not-laser.md` (a test in `ember-core` reads it), or anything shared |
| app | the app (`app/`), `ember-core` (the one crate the app is built from today), or anything shared |
| wasm | an engine crate (`ember-core`, `-import`, `-export`, `-trace`, `-photo`, `-geom`, `-text`, `-sim`, `-job`), or anything shared; added later, decision 36 |
| shared | the workspace's manifests and build settings (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `.cargo/`, `.gitattributes`) and the workflow itself (`.github/`) |

A change to documents alone runs neither. An engine workstream runs the
engine jobs and not the app's; the app workstream runs the app's and not the
engine's.

The rules are three lines of `.github/scripts/changed-areas.sh`, which
carries examples of them and checks itself against the examples at the start
of every run. Two things keep the rules true as the code changes: a test in
the app crate (`the_ci_rules_name_every_crate_the_app_is_built_from`) fails
when the app comes to depend on a crate its rule does not name, as it will
in Phase 2; and a test that reads a file outside these paths has to add the
file to the engine's line, as `docs/do-not-laser.md` was.

When in doubt everything runs: a manual run, the first push of a branch, an
event the script does not know, and a comparison that cannot be made all get
both jobs (and the wasm job, since decision 36).

### How, and why a skipped job cannot keep a pull request from merging

GitHub can filter a workflow by path itself (`on.pull_request.paths`). That
was not used, because it skips the whole workflow, and GitHub's
documentation says what then becomes of a check that merging requires: it
stays pending and blocks the merge ("Troubleshooting required status
checks", section "Handling skipped but required checks", read 2026-12-08).
The same page says a *job* skipped by a condition reports success, and
"Using conditions to control job execution" adds that such a job "will not
prevent a pull request from merging, even if it is a required check".

So the workflow always runs, and the skipping is done by conditions inside
it:

1. `changes` compares the change with what it would be merged into (for a
   pull request, the merge commit with its first parent; for a push, the
   new commit with the one before) and says which jobs are needed.
2. `engine` and `app` each run only if they are needed.
3. `result` always runs, last. It passes only if every job that was needed
   succeeded and every job that was not needed was skipped; anything else,
   a cancelled job or a needed one that was skipped for some other reason
   included, fails it.

**If a status check is ever made a condition of merging, require "CI
result" and no other.** It reports on every run and stands for all of them.
The engine and app jobs each run on two systems, and GitHub's documentation
does not say what a skipped job of that kind reports under each system's
name, so they are not safe to require one by one.

The two extra jobs run on Linux and take seconds.

### The smoke test

The smoke test looks into the running app through its web view's debugging
port. How it gets one was settled by three failed runs on the Windows runner:

- WebView2 can be asked for a debugging port through an environment variable
  (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`), and on a developer's machine
  that works. On the runner it did nothing: everything there runs elevated,
  and for an elevated app "`WEBVIEW2_*` environment variable overrides
  (flags) are ignored", while "configuration flags that are specified within
  the WebView2 app via the WebView2 API are honored" (Microsoft Learn,
  "Develop secure WebView2 apps", section "For an elevated host app, use
  appropriate override flags", page dated 2026-09-14, read 2026-12-08).
- So the app asks for the port itself, in the smoke test's build only: the
  `smoke-test` feature of `emberline-app`, which the test's own build command
  turns on and which will not compile into a release build. The port is one
  the system picks, written by the web view to a file in its data folder.
- The smoke build has its own identifier, so that folder is its own. The test
  empties it before the app starts and after it ends, and keeps WebView2's
  environment variables away from the app, so a run depends on nothing left
  on the machine, leaves nothing behind, and is the same run everywhere.

Tests in `app/src-tauri/src/lib.rs` hold the smoke build to those two
differences from the app. If the window still cannot be reached, the test
prints what it found (processes, how the web view was started, whether the
run is elevated, the runtime's version), because the machine it fails on is
usually not one that can be looked at; that printout is what showed the cause
above.

Performance budgets are tests marked `#[ignore]` and named `perf_*`, run in a
release build by their own step. The first is the reader's (decision 18);
workstream 2 adds the dither's without editing the workflow.

## 15. Dependencies in use

Every direct dependency, and where it stands against the rule in brief
section 9. All are MIT or Apache-2.0 licensed unless noted; no dependency is
GPL-only.

| Dependency | Used by | Why | Standing |
|---|---|---|---|
| `clap` | command line, fixture generator | argument parsing | plumbing, section 6 |
| `png` | `ember-import`, `ember-export`, fixture generator | reading and writing PNG | plumbing, section 6 |
| `zune-jpeg`, which brings `zune-core` | `ember-import` | decoding JPEG. Pure Rust; MIT, Apache-2.0 or Zlib. Built without its processor-specific code (decision 18) | plumbing, section 6; chosen in Phase 0.5 |
| `heic-rs` | `ember-import` | decoding HEIC, an iPhone's photos: the HEIF container and HEVC. Pure Rust; MIT or Apache-2.0. Built without its default features, so with no dependencies of its own and one thread; no `unsafe` code. Its NOTICE grants no patent licence for HEVC (decision 33) | image decoding, plumbing in section 6; chosen by the owner on 2026-12-11 from three options (decision 33) |
| `libm` | `ember-import` so far; any engine crate that needs it | maths that is the same on every platform (decision 10). Pure Rust; MIT | approved by the owner on 2026-12-08, and in the brief's list since |
| `ttf-parser` | `ember-text` | reading the tables of a TrueType or OpenType font file: outlines, metrics, character map, kerning, the weight axis of a variable font. Pure Rust, no dependencies of its own, no unsafe code; MIT or Apache-2.0. Outline conversion, kerning lookup and layout are written in `ember-text` | font file parsing, plumbing in section 6; approved by the owner on 2026-12-09 |
| `tauri`, `tauri-build` | app shell | the app framework | named by the brief |
| `webview2-com` | app shell, on Windows | WebView2's own interface, to hear its `ProcessFailed` event and bring the window back (decision 29). MIT. Already in the build through `wry`, at the version Tauri's `wry` uses, so nothing new is compiled or shipped and the notices were already right; made a direct dependency so that the shell may name its types | approved by the owner on 2026-12-11 |
| `tauri-plugin-dialog`, which brings `rfd` and `tauri-plugin-fs` | app shell | the system's own dialogs to pick a picture, a list of names or a folder. Tauri's official plugin; MIT or Apache-2.0, and `rfd` MIT. The dialogs are opened by the app's commands on the Rust side, and the page is given none of the plugin's permissions (decision 17) | approved by the owner on 2026-12-10, for Phase 2 |
| `serde`, `serde_json` | everything | JSON files (brief 4.6) and Tauri commands, which require them | approved by the owner on 2026-12-08, and in the brief's list since |
| `react`, `react-dom`, `typescript`, `vite`, `@vitejs/plugin-react`, `@tauri-apps/api`, `@tauri-apps/cli` | app | the stack the brief names, as in Marklet | named by the brief |
| `@fontsource/inter`, `@fontsource/jetbrains-mono` | app | the Aurora fonts, bundled so nothing is fetched (SIL OFL 1.1) | part of the Aurora look |
| `vitest`, `jsdom`, `@types/react`, `@types/react-dom` | app tests and types | test runner and types, as in Marklet | development only |

Every crate the engine and the command line are built from, direct or not,
was checked on 2026-12-08 with `cargo tree --format "{p} | {l}"`: all are
under MIT or Apache-2.0, some with a further permissive choice (Zlib,
Unlicense, 0BSD), and `unicode-ident` adds the Unicode licence for its data.
None is GPL.

The app was checked the same way on 2026-12-10
(`cargo tree -p emberline-app -e normal`). Beyond the engine's, Tauri brings
four crates under the Mozilla Public License 2.0: `cssparser`,
`selectors` and `dtoa-short`, which it uses to read HTML when it builds,
and `option-ext`. The MPL asks that the source of those files stay
available, which crates.io does, and that the licence be named; the
installer's third-party notices name it. The dialog plugin adds `rfd`,
`tauri-plugin-dialog` and `tauri-plugin-fs` and nothing else, all MIT or
Apache-2.0. None is GPL.

Not used, though common: `thiserror` (the error type is written by hand);
`image` (the two decoders are used directly, which keeps what a file is
turned into in this repository's hands); an XML parser (the SVG reader is
written here: decision 19); a colour-management library (decision 18); an
Exif library (the three tags needed are read here); any Tauri plugin but
the dialog one; any linter or formatter for the front end beyond `tsc`
(Marklet has none either).

## 16. What Phase 0 found, and what the owner answered

Phase 0 ended with questions the brief did not settle. The owner answered
them all on 2026-12-08, and Phase 0.5 acted on the answers. The nine below
keep the numbers they had as questions, because other documents refer to
them by number.

1. **Four material families or six?** *Keep six in the data. Version 1 must
   have finished end-to-end jobs for powder coat, wood, slate, stone and
   glass, leather and acrylic. Bare and anodized metal and plastics on the
   infrared module are supported by the data and are not required for
   version 1.* Nothing in the data changed: `MaterialFamily` keeps the six
   rows of the brief's table. What the answer settles is what "done" means:
   a finished end-to-end job on each of the five families named, which is
   what Phase 2's golden jobs and Phase 3's real ones are counted against.
   The sixth family can be chosen, and a job on it is checked like any
   other, but version 1 is not held to having proved one.
2. **The do-not-laser list** belonged to no workstream. *Built in Phase 0.5,
   in `ember-core` beside `Material`.* Decision 22.
3. **Reading image files** belonged to no crate. *A new crate, built in
   Phase 0.5.* Decision 18.
4. **Writing files before Phase 2.** *The two writers of `ember-export` and
   their contract tests were brought forward; the job sheet stays in Phase
   2.* Decision 19, and decision 23 for how the command line uses them.
5. **`libm`.** *Approved for any engine code whose results must be the same
   on every platform, and added to the workspace.* Decision 10.
6. **`serde` and `serde_json`.** *Approved.* Decision 15.
7. **Dot gain**, and with it the tone chain: linear light, a tone curve as a
   measured response, dot gain as its gain at 50%. *Approved as defined.*
   Decision 6.
8. **Who warps a photo for a tapered tumbler?** Section 4.4 has geometry
   pre-scale each row of the design; section 4.2 makes the resample to the
   machine grid the one resample there is. The proposal was that geometry
   describe the warp as a function from a point of the engraved result to
   the point of the design that lands there, and that the photo resample
   take any such function. *Approved, with the function's shape pinned in
   `ember-core`.* Decision 21.
9. **Must the line interval be a whole number of lines per cm, and how high
   may it go?** *Offer only whole numbers of lines per cm, from 10 to 300,
   until the owner has tried other values in xTool Studio. `LineInterval`
   keeps accepting any spacing.* Decision 20.

Answered at the same time, and asked elsewhere:

- **The shared types beyond the brief's list.** *Approved.* Decision 3.
- **The two guards against network calls that go beyond the brief.** *Keep
  both.* Decision 17.
- **RivaTuner on the development PC.** *Leave it as it is.* Decision 17.
- **Spheres and rings.** *Not in version 1. `ObjectShape` stays as it is.*
  The rotary's sphere and ring modes stay in the machine profile, because
  they are facts about the RA2 Pro, and `RotaryMode` goes on naming them.
  `ObjectShape` describes a flat piece, a cylinder and a tapered tumbler,
  and no shape, fit check or warp is built for a sphere or a ring in
  version 1.

The brief's own open questions (its section 10) stand. Three of them are
about xTool Studio: whether it splits a multi-colour SVG into layers by
colour (3), whether its lines-per-cm field takes a fraction or a value above
300 (6), and whether an imported PNG lands on the canvas at the size its
recorded resolution says (7). `emberline-cli export calibration` writes the
files for finding out the first and the third, and `xtool-facts.md` lists
those and what else xTool's documentation leaves open.

## 17. What keeps the app off the network

Rule 6 is "no network calls in the shipped app". The interface makes none.
Five things stand in the way of one being made by mistake, each for what the
ones before it cannot stop:

1. **The content security policy** names no remote origin, so a page can
   fetch, load or post nothing outside the app.
2. **The page refuses to leave.** `app/src/lib/stay.ts` cancels a navigation
   to any other origin before it begins, through the browser's Navigation
   API, so a stray link or a mistake in the code asks nothing of anyone.
3. **The app refuses a foreign page**: a navigation guard, for whatever the
   page did not stop, and no second window (wry's default when an app sets
   no handler for the request).
4. **Capabilities** grant Tauri's core defaults and window handling: no HTTP,
   shell, updater or other plugin. The dialog plugin is loaded (decision
   15), and the page is given none of its permissions: the app's own
   commands (`picture_choose`, `text_file_choose`, `folder_choose`) open
   the dialogs on the Rust side and hand back a path, which the engine then
   reads. A dialog shows the computer's own folders and nothing else.
5. **On Windows the web view's requests lead nowhere.** It is started with a
   proxy for every address, this computer's included, at `127.0.0.1:1`, where
   nothing is expected to listen. The app's own pages and its commands are
   answered inside the app and never come to the proxy.

Numbers 2 and 5 were added after the other three were measured in the running
app. Everything below is from 2026-12-08, on Windows 11 with WebView2 runtime
158.0.4370.61, Tauri 2.13.0 and wry 0.58.2, looking into the real app through
its debugging port.

**The guard keeps the window, not the request.** When a script set
`location.href` to another address, the app's guard refused the page and the
window stayed, but a test server at that address had already been asked.
WebView2 does not hold the request back until the app has answered.

**The web view makes calls of its own.** Left idle for 45 seconds behind a
proxy that logged what it was asked, it asked twice for
`config.edge.skype.com:443`. That is WebView2's doing, not the interface's,
but it comes from the app's processes.

**A proxy that leads nowhere stops both.** With it, a navigation's request
ends at once in `ERR_PROXY_CONNECTION_FAILED` and a server on the same
machine hears nothing, while the app starts and runs as before. The web
view's own calls go by the proxy too, as the logging one showed.

**On this PC, refusing a navigation from outside sometimes ends the web
view.** The first time in a session that the app's guard refused a
navigation, the web view's own browser process sometimes ended, leaving a
crash report and a window with nothing in it, while the app's process lived
on. Counted over fresh starts of the app:

| Conditions | Web view ended |
|---|---|
| guard, proxy, debugger attached | 22 of 350 |
| guard, proxy, debugger disconnected before the attempt | 1 of 70 |
| guard, no proxy, debugger attached | 1 of 70 |
| guard and proxy, later refusals in one session | 0 of 79 |
| no guard, with or without the proxy (the window then leaves the app) | 0 of 200 |

Neither waiting six seconds before the attempt nor an already used data
folder made a difference.

Four of the crash reports were opened, and all four say the same: an access
violation inside `RTSSHooks64.dll`. That is the hook library of RivaTuner
Statistics Server, the overlay tool that comes with MSI Afterburner. Both
were running on this PC, and the library loads itself into other programs'
processes. So the fault is not WebView2's, Tauri's or the app's, and there
is no reason to expect it on a machine without that tool; that has not been
tried, and why the refusal in particular sets it off is not known. It
matters all the same: tools of that kind are common on the PCs of people who
would use this app, and a web view that ends leaves an empty window. The
guard is still right to have: without it the window is lost every time, not
one time in twenty. (With no guard but with the proxy, two runs of a hundred
left a crash report while the web view kept running. Those two were not
opened.)

**The page can refuse first, and then nothing is begun.** With the guard
taken out and the proxy switched off, so that nothing else stood in the way,
a listener on the page's own `navigate` event cancelled every attempt a page
can make: `location.href`, `assign` and `replace`, a link, a form, a `<meta>`
refresh, and `window.open` into the same window. No request was announced,
the test server heard nothing, and there was nothing left to refuse from
outside. Only a navigation the page cannot see got through, such as one the
debugger makes. That is what numbers 3 and 5 remain for.

What is covered by a test and what is not:

- The smoke test checks, in the built app, that the page is refused every
  command of the dialog plugin it tries (`open`, `save`, `message`,
  `ask`, `confirm`) and of the file plugin the dialog one brings; that
  the page refuses a script's and a link's attempt before anything is begun; that no second window
  opens; that a navigation from outside the page is refused by the app; and
  that a server on the same machine, which all of them aim at, hears
  nothing. Unit tests hold the policy, the capabilities, the guard's rule,
  the page's rule and the web view's arguments.
- The check of the navigation from outside is the one that, on this PC, ends
  the web view in about one run in twenty. The test says so when it happens
  and makes the attempt again on a fresh start; three times running fails it.
- That the web view's own calls end at the proxy was measured by hand, once,
  as above. No test watches for it: they come when the web view chooses.

What it does not do:

- It is a setting, not a wall. A script could still send UDP through WebRTC,
  which neither the proxy nor the policy governs; the only scripts are the
  app's own, and none does. Someone who controls the environment the app
  starts in can give the web view other arguments, unless the app runs
  elevated (decision 14). And "where nothing listens" is an expectation: a
  program on the same computer could listen on `127.0.0.1:1`, and would be
  handed what the web view sends.
- ~~A web view that has ended is not started again.~~ Since decision 29 the
  app makes its window again, or loads its page again, and says so.
- **On macOS and Linux none of this has been measured.** The proxy is set on
  Windows only; the page's refusal needs the Navigation API, which the web
  views there may not have, and then the app's guard stands alone; and there
  is no smoke test on those systems yet. `PLAN.md` carries it.

Details that follow:

- Giving the web view any arguments replaces the two that wry gives by
  default, so `browser_arguments` in `app/src-tauri/src/lib.rs` repeats
  them. **When Tauri is upgraded, compare them with wry's**
  (`src/webview2/mod.rs`).
- `tauri dev` serves the interface from `localhost`, so there `localhost` is
  exempt from the proxy and allowed by the guard. Because WebView2 will not
  share a data folder between web views started with different arguments,
  the app under `tauri dev` keeps its web view data in a folder of its own
  (`dev`, inside the app's local data folder), and so starts while an
  installed copy is open.

**The dialog plugin (2026-12-10).** The owner approved Tauri's official
dialog plugin for Phase 2, with only what it needs to open and save files.
What it needs, as the app uses it, is nothing on the page's side, so the
capability file is unchanged and its unit test still allows no plugin
permission. The smoke test's check that the guards hold was run with the
plugin loaded, and every check passed.

**The owner's answers (2026-12-08).** Numbers 2 and 5 go beyond what the
brief asked of Phase 0: number 5 is `browser_arguments` and the lines in
`run` that use it, with one unit test and the smoke test's check that the
server hears nothing; number 2 is `stay.ts`, its call in `main.tsx` and its
tests. **Keep both.** As for RivaTuner on the development PC, which has
profiles per program and could be told to leave the app alone: **leave it as
it is.** Nothing on the PC was changed, and the smoke test goes on saying so
and trying again when it meets the fault.

## 18. Reading image files

Trace, photo and the card read-back all start from an image file, and Phase 0
found that no crate read one (decision 16). The owner asked for a new crate,
which is `ember-import`: a PNG or a JPEG in, an `ember_core::raster::Picture`
out, the right way up. Engine crates never open files; the command line and
the app read with this crate and hand the picture on.

**The decoders** are plumbing under brief section 6: the `png` crate, which
the fixtures already used, and `zune-jpeg`. Both are pure Rust and MIT or
Apache-2.0 licensed. `zune-jpeg` was chosen over `jpeg-decoder`, the other
pure-Rust JPEG decoder, after measuring both on a 45-megapixel file on the
development PC: 0.21 s and 136 MB against 0.28 s and 202 MB.

**What a file is turned into.** One of the eight layouts of `Picture`: grey,
grey with alpha, RGB or RGBA, at 8 or 16 bits. A PNG's palette becomes RGB,
grey of fewer than eight bits becomes eight, a transparent colour becomes an
alpha channel, 16 bits stay 16. A JPEG is grey or RGB at 8 bits.

**The orientation tag is applied**, for both formats, so nothing downstream
ever sees a photo lying on its side. The eight values are implemented from
the Exif standard's own statement of each (where the stored picture's first
row and first column lie in the upright one), and a value that is not one of
the eight is ignored.

**A damaged file is refused.** The JPEG decoder has a tolerant mode and a
strict one. Tried on the 28 JPEG wallpapers that come with Windows, both
decoded every file to the same bytes; cut to 60% of their length, every file
was returned by the tolerant mode as a picture, with the missing part filled
in grey and nothing said, and refused by the strict mode. The strict mode is
used: a photo cut short in transfer should be found out when it is opened,
not on a finished tumbler.

Not all damage can be told, and the documents say so. A JPEG has no
checksums. An independent review changed bytes at random in JPEGs and found
that about three in ten still decoded, to a wrong picture; and a file cut
short and then given the two bytes of an end marker reads as a whole picture
with its lower part blank, because the decoder takes the marker at its word.
A download that stopped has no such marker and is refused. Telling the rest
would mean checking the decoder's work inside its own loop. The preview
shows what was read, and is where such a file is caught. A PNG checks every
chunk and is refused.

A JPEG whose three components are named R, G and B is refused with the
files that store plain RGB, whatever else it says of itself: the decoder
goes by the names, so a file that also claims the usual colour transform
would be read one way by its names and another by its claim.

The decoders' own messages are not passed on. They are written for
programmers and change between versions; the person is told the file is
damaged, or that it ends early, and no more.

**The same bytes on every platform** (decision 10). A decoded photo is the
start of everything made from it. `zune-jpeg` is built without its
processor-specific code, so that none of it is even compiled, and is told
not to use any; its plain code is integer arithmetic. On the development PC
the two gave identical bytes for the 28 files above and for three
45-megapixel ones, and the plain code was a fifth slower (0.21 s against
0.17 s), so little is given up. A test pins the fingerprints of four decoded
photos, and CI checks them on Windows and Linux.

**Embedded colour profiles are not converted.** Every file's values are read
as sRGB. What the file declares is found and reported (`ColorProfile`:
nothing, sRGB, or another space by its name), and `ColorProfile::warning`
gives the sentence to show a person when it is another space.

- Why not convert. The other spaces a person is likely to meet are Display
  P3, from phones, and Adobe RGB, from cameras set to it. P3 has sRGB's tone
  curve and Adobe RGB's is close to it, so a grey comes out the same or
  within a hundredth of the scale; what shifts is the brightness of strongly
  coloured areas, by a few per cent, which is less than a material varies
  from one piece to the next. Converting properly is a colour-management
  engine: a library that would be a new kind of dependency and whose maths
  is not the same on every platform, or a piece of work much larger than the
  rest of this crate. Neither is justified by a few per cent in saturated
  colours.
- What is done instead. The person is told, so that a picture in a space
  whose tone curve really differs (a linear one, say) is not engraved
  unawares; converting it to sRGB first, in whatever made it, is exact.
- How a profile is judged. By what it contains, not what it is called: its
  primaries and its tone curve are compared with sRGB's. Most photos have an
  sRGB profile embedded, and an alarm on each would teach people to ignore
  it; and there are wide-gamut profiles with "sRGB" in their names. Where a
  JPEG has no profile, the camera's own Exif tags are read, which is how
  cameras mark Adobe RGB.
- What would change this. If the owner finds real jobs coming out wrong for
  this reason, the conversion belongs here, in this crate, and nothing that
  uses it needs to change: a `Picture` is sRGB either way.

**A limit, for the file that is not what it seems.** A picture may take a
gibibyte once opened (`MAX_DECODED_BYTES`), which is seven 45-megapixel
photos in 8-bit RGB. A few hundred bytes can claim to be a picture of a
hundred thousand pixels a side; the claim is refused from the header, before
any memory is asked for. A claim under the limit is held against the file's
own length before memory is taken: a JPEG cannot hold more than 512 pixels
in a byte (a block of 64 costs at least a bit), nor a PNG more than 1032
bytes of picture in a byte (the most its compression can do), so a file of
a few hundred bytes cannot ask for a gigabyte. The limit is on the opened
picture; opening a colour JPEG holds two copies for a moment (the budget
below), so twice the limit is the most ever held.

**The budget.** A 45-megapixel colour JPEG (8192 x 5464, a 20 MB file) that
was stored on its side, so that it must be turned as well as decoded, opens
within **4 seconds** and **2.1 times the opened picture** in memory, which is
282 MB for 134 MB of pixels. `crates/ember-import/tests/budget.rs` holds it
to that in the release build, with the fixtures' counting allocator. Measured
on the development PC: 0.30 s and 256 MB, exactly two copies. The two are
the decoder's output, which is bytes, and the upright picture made from it,
which is pixels; without `unsafe` code bytes cannot be relabelled as pixels,
so there is one copy, and turning the picture is done in that same pass. The
time limit is generous because CI runners are several times slower and
uneven, and a budget that fails by chance teaches nothing.

**What it refuses** is in its README: other kinds of file, named where they
can be told (HEIC among them, until decision 33), and the rare kinds of JPEG (CMYK, twelve bits, arithmetic coding,
lossless, colour stored as plain RGB). Every refusal is an `Error::Format`
worded for the person who chose the file.

**Not done.** Colour management, as above. Reading at reduced size for a
quick preview, which the decoder can do and nothing needs until the app is
wired to the engine in Phase 2. Formats other than PNG and JPEG, of which
HEIC is now read (decision 33).

## 19. The files Emberline writes

Phase 0 found that workstreams would each need a writer before `ember-export`
existed (decision 16). The owner had the two writers brought forward. They
are in `ember-export`, with their read-back and the checks of the export
contract; the job sheet stays in Phase 2.

**SVG, from `VectorArt`.**

- Millimetres on the root and a viewBox that matches, so one unit is one
  millimetre; paths only, with no text, groups, styles or transforms (brief
  section 4.7).
- **One colour per layer, as the colour of the line.** xTool Studio defines
  layers by the colours of vector lines and has eight preset colours
  (`xtool-facts.md`). So every path carries its layer's colour as its
  `stroke`. A filled layer carries it as `fill` too, with a line a hundredth
  of a millimetre wide so that a viewer shows the shape as it is; a scored
  layer has no fill and a line a tenth of a millimetre wide, about what the
  laser burns.
- The colours are the plain forms of the eight names xTool gave for the
  software under its former name (black, red, orange, yellow, green, cyan,
  blue, purple), taken in an order that puts the four furthest apart first.
  xTool gives no values for its own, and said then that an imported colour
  goes to the closest of them; whether all eight stay apart on the owner's
  copy is what the calibration files are for. A ninth layer is refused.
- Four decimals, a tenth of a micrometre. The artwork is rounded to that
  first and validated second, so nothing invalid is written and what is
  checked is exactly what is written. Because rounding can move a curve that
  touches the edge of its page by a twentieth of a micrometre, the tolerance
  of that check in `ember-core` went from a millionth of a millimetre to a
  thousandth: artwork that was valid when written must be valid when read
  back.
- Each path names its layer in a `data-layer` attribute. That is for reading
  the file back. An importer has no use for it; the files Illustrator
  exports carry attributes of the same kind.

**PNG, from `BurnRaster`.**

- Exact pixel size; one bit a pixel for dithered output and eight for
  power-modulated; black for laser on.
- The resolution is recorded, as the format records it: whole pixels per
  metre. Every interval Emberline offers is a whole number of them (decision
  20). A pitch that is not is **refused, not rounded**: a rounded resolution
  is a file that claims a size it does not have, which is the "resampling
  surprise" the brief's goals rule out.
- Nothing about colour is written, so that no importer has a reason to
  adjust values that are instructions to a laser.
- Since xTool Studio 1.10 there is a bitmap mode, "Passthrough", that
  engraves an already dithered image pixel by pixel (`xtool-facts.md`). That
  is the mode this file is for; before it, Studio would have processed the
  image again.

`png::write_picture` writes any `Picture` as an ordinary PNG marked sRGB, for
previews.

**Reading back.** `svg::read` and `png::read_burn` return the types the
files were written from. That was not in the brief's list for this crate. It
is here because the command line is a product whose subcommands pass files
to each other (a name from `text` to `geom`, a raster from `photo` to
`sim`), because the brief has the preview "rendered from the actual output
file" (section 4.5), and because without it a workstream would write a
reader of its own. They read Emberline's own two files and nothing else:
`svg::read` is not an SVG importer.

**The export contract** (brief section 7). `svg::inspect` and `png::inspect`
hold a file to it and say what is in it; `tests/contract.rs` applies them to
every fixture that knows its artwork, and checks each file a second way that
shares nothing with the crate's own reader. "Every SVG parses" needs an XML
parser, and one from elsewhere would be a dependency outside what the brief
allows, so a small one is written here, from the XML specification rather
than to suit the writer; it refuses what it does not handle instead of
skipping it. The readers may be handed any file a person picks, so they
have limits a file Emberline wrote never meets: elements nested 32 deep, 64
attributes on one, 8 layers, 64 MB of SVG, and for a PNG a gibibyte of
pixels and a length plausible for its size. An independent review found
that without them a 7 KB file of nested tags ended the program and a file
of a megabyte kept it busy for half a minute. `svg::inspect` and `read`
also refuse any attribute that could change how the file is drawn (a
`transform`, a `style`, a `fill-rule`), since what they say of a file must
be what a viewer draws from it; `id` and `data-` attributes draw nothing
and pass. Once, outside the repository, on 2026-12-08: .NET's XML parser
read four fixture SVGs as well-formed, and Microsoft Edge drew three of them
to within a third of a grey level, on average, of the fixtures' own pictures
of the same artwork, holes and shapes nested three deep included.

**A file is written whole or not at all** (`save`): to a temporary file
beside the destination, then renamed onto it, so a failure leaves the old
file or none, never half of one for Studio to open. The bytes are handed to
the disk before the rename, the temporary file's name is used by no other
save in this program or another, and it is never a file that was already
there; the app saves from more than one thread.

**Calibration artwork.** The brief asks for a 100 mm square to import once
(section 4.7), and leaves two questions to "a file Emberline generates"
(open questions 3 and 7). `ember_export::calibration` makes them and
`emberline-cli export calibration` writes them: the square as an SVG and as
a PNG, and a swatch in each of the eight layer colours, filled and scored.
The app's first-run checklist will use the same artwork.

**What is still only assumed about Studio** is listed in `xtool-facts.md`:
that darker means more laser, that the recorded resolution sizes the image,
whether a fill is taken as a fill, whether a hole stays a hole, and what the
eight colours are.

## 20. Only whole numbers of lines per cm are offered

The owner's rule of 2026-12-08: offer only whole numbers of lines per cm,
from 10 to 300, until other values have been tried in xTool Studio.
`LineInterval` keeps accepting any spacing.

xTool's software states the density of scan lines in lines per cm, and its
documentation's examples run from 10 to 300 without saying whether a fraction
or a larger value is accepted (`xtool-facts.md`). An interval that cannot be
typed into the software exactly is one the software has to resample for,
which is what brief section 4.2 exists to prevent. A PNG adds a reason of its
own: it records whole pixels per metre, which every whole number of lines
per cm is and most other spacings are not.

- `LineInterval::offered(n)` makes one of the offered intervals,
  `all_offered()` lists them, and `offered_lines_per_cm()`, `is_offered()`,
  `nearest_offered()` and `check_offered()` judge any other. An interval a
  few last bits away from a whole number, as 25.4 divided by 254 DPI is
  from 0.1 mm, counts as that number, **and is made that number exactly**
  when it is built (`LineInterval::from_mm`, which every way of making one
  goes through). Otherwise two crates holding "143 lines per cm" reached
  two ways could build rasters a pixel apart; an independent review found
  lengths where they did. The tolerance is a part in a thousand million.
- The refusal names the nearest offered interval in lines per cm and in
  millimetres in full. Five decimals, which is how an interval is shown,
  are not enough to type one back: 0.06667 mm is not 150 lines per cm. In a
  job file an interval is written as 10 divided by its lines per cm, in
  full, which is how Emberline writes it.
- `Job::validate` refuses a layer whose interval is not offered, and says
  which offered one is nearest. That is the one place the rule is enforced;
  everything that lets a person choose an interval builds it with
  `offered`.
- `LaserModule::spot_matched_interval` returns the offered interval nearest
  to the spot: 125 lines per cm for the blue module's 0.08 mm, as before;
  167 for 0.06 mm, should its orientation be confirmed that way (it would be
  166.67); and 300 for the infrared module's 0.03 mm (it would be 333.33),
  the finest offered, where the lines no longer quite touch.
- The rule is a constant in `ember-core`, not a setting in the machine
  profile. It is Emberline's caution about software it has not yet been
  tried against, not a known fact about that software. When the owner has
  tried a fraction and a value above 300 in Studio, the result goes into
  `xtool-facts.md`, and the constant is widened, removed, or made a property
  of the control software in the profile, whichever the result calls for.
- **Tried on 2026-12-10, and kept.** Studio rounds 166.67 to 167 and sets
  333 to 300 (`xtool-facts.md`, "Checked on the owner's Studio"): it takes
  whole numbers only, at most 300, for the S1. The rule is no longer only
  caution; at the top it is Studio's own limit, and the constant stays as
  it is. The bottom, 10, is still Emberline's own and was not tried.

## 21. The warp

Brief section 4.4 has geometry pre-scale each row of a design for a tapered
tumbler. Section 4.2 makes the resample to the machine grid the only
resample there is, and a dithered image cannot be resampled at all. So for a
photo the two are one step, inside the photo pipeline; and neither crate may
depend on the other. Phase 0 proposed that geometry describe the correction
as a function and the photo resample take any such function. The owner
approved that, with the function's shape pinned in `ember-core`.

`ember_core::warp::Warp` is that shape:

- **Two pages.** The *design* is the artwork as it should look on the object,
  flat and undistorted. The *output* is the artwork as the machine is given
  it: the raster or the paths in the file Studio opens. Phase 0's wording
  for the output was "the engraved result"; "output" is used in the code
  because, on the object, the engraved result is the design again, which is
  the point of the correction.
- **The function.** `design_point(output)` is the point of the design that
  lands at a point of the output. A raster is made by asking it for the
  centre of every output pixel and sampling the picture there, which is the
  photo pipeline's one resample.
- **And its inverse**, `output_point(design)`, which vector artwork needs:
  a path is moved point by point from the design to the output. The brief's
  test of geometry is that the two undo each other within a tenth of a
  pixel.
- **The sizes of both pages** are part of the warp, because the output of a
  pre-scaled design is wider than the design, and whoever makes the raster
  or the SVG has to know how large to make it.
- **`Identity`** is the warp of a flat job, and `is_identity()` lets code
  that applies a warp skip the work, provided it gives the same result
  either way.

- **Outside the pages.** Both functions answer for any point and never
  panic: a raster's last pixel centres can lie half a pixel outside the
  output page, since its size is rounded to whole lines. Where nothing of
  the design lands, `design_point` returns a point outside the design page,
  which may be far away or not finite; whoever applies the warp treats any
  point not within the design page as blank.
- **`Send` and `Sync`.** Rows can then be resampled on several threads and
  the app can keep a warp between commands. A warp is plain numbers, so it
  costs an implementation nothing, and it could not be added once the trait
  is frozen.

It is a trait, so that geometry implements it for whatever it works out and
`ember-core` knows nothing of tumblers. It can be used as an object
(`&dyn Warp`) or generically. Implementations must give the same result on
every platform, so they use `libm`, not the standard library's maths.

Not here: the algorithm that warps vector artwork, which has to subdivide a
curve before moving its points and belongs to geometry; and anything about
which way round the rotary turns, which is a fact about the machine for
geometry to look up.

## 22. The do-not-laser list

Brief section 5 asks for a list of materials not to laser, built from
reputable published sources and cited in the repository, with PVC and vinyl
at its head, and a warning when a material's name matches it. Phase 0 found
that no workstream owned it; the owner had it built in Phase 0.5, in
`ember-core` beside `Material`.

- **The data** is `ember_core::safety`: fifteen kinds of material, each with
  the names it is matched by, the danger as the sources state it, a note
  where sources disagree, and the pages it rests on. `safety::check(name)`
  returns the entries a name matches; `Material::do_not_laser()` asks it of
  a material.
- **The sources** are cited in [`do-not-laser.md`](do-not-laser.md): xTool's
  own safety pages, three other laser makers, the safety offices of four
  universities, and two NIOSH studies that measured what lasered PVC gives
  off. Each page was read twice on 2026-12-08, once to build the list and
  once more to check each statement attributed to it. The second reading
  changed the first in several places: one xTool page turned out to be a
  list of materials to be careful with, not of materials to refuse; one
  university permits what the others forbid; one maker names a different
  gas for PVC than everyone who measured.
- **What is on it.** A material that published sources say not to laser, or
  to avoid. Every entry rests on at least two sources from at least two
  publishers, and a test holds the list to that. Where a reputable source
  allows what others forbid, the entry says so and is listed all the same:
  the person decides.
- **It matches names**, as the brief says, as whole words, and leniently,
  because a warning missed costs more than one too many: capitals,
  punctuation, accents and full-width letters make no difference ("P.V.C."
  is PVC), letters and digits run together are taken apart, a plural
  matches its singular, and a name of eight letters or more matches written
  as one word or several. A short name such as "abs" must stand as a word
  of its own. That makes it wrong both ways at the edges: "PVC-free" in a
  name still matches PVC, a glass milk bottle matches the plastic kind, and
  an offcut with no label matches nothing. One false alarm is taken out by
  name: ethylene-vinyl acetate (EVA foam), which is commonly lasered and is
  not vinyl.
- **It is a warning, not a lock, and not a list of what is safe.** Nothing
  refuses a job because of it. A name that matches nothing has not been
  cleared, and the best advice in the sources, not to laser a material you
  cannot identify, is one that matching a name cannot give. The module, the
  document and the command line each say so, and the app should.
- **On the command line**: `materials check <NAME>`, `materials
  do-not-laser`, and a warning in `job check`.
- A test holds the list and the document together, which is why the document
  is on the engine's line of the CI rules (decision 14).

## 23. The command line reads and writes files in one place

The owner asked for one shared way for every subcommand to read its inputs
and write its outputs, so that no workstream writes a reader or a writer of
its own. It is `crates/emberline-cli/src/io.rs`:

| To read | | To write | |
|---|---|---|---|
| a photo, drawing or logo | `read_picture` | vector artwork, as SVG | `write_art` |
| vector artwork Emberline wrote | `read_art` | a raster for the laser, as PNG | `write_burn` |
| a raster for the laser Emberline wrote | `read_burn` | a preview or other picture, as PNG | `write_picture` |
| either of those two | `read_export` | a document, as JSON | `write_document` |
| a job, a profile, any document | `read_document` | | |

Each writer returns what it wrote, and `report` prints it: one line a file,
or a `wrote` list under `--json`. `Context::note` tells a person what they
should know that is neither the result nor an error, such as a colour
profile that is not sRGB, on standard error. `read_text` reads a list of
names or any other plain text.

Three things the layer does for every subcommand, so that none has to
remember them (an independent review found each missing):

- **No input is overwritten.** Every file read through it is remembered,
  the `--profile` file included, and every writer refuses to write onto
  one. `keep_apart(input, output)` says so before the work is done.
- **A failure part of the way says what was written.** A subcommand that
  writes a file per name just writes them in turn; if one fails, the person
  is told which files exist.
- **Text for a person cannot carry an escape sequence** from a name in a
  file: it goes through `context::print_text`, and notes and errors
  likewise.

A command line that cannot be parsed is an error in JSON under `--json`,
like any other.

Two subcommands were built on it so that all of it is used before six
sessions depend on it: `import`, which is the reader from the command line,
and `export`, which checks a file against the export contract and writes
the calibration files. Exporting a whole job in one step, and the job sheet,
stay in Phase 2.

`CLAUDE.md` makes it a rule under "Working in parallel".


## 24. The photo pipeline's choices, accepted

Workstream 2 listed the choices it made in building `ember-photo` for the
owner to overrule. **The owner accepted all of them** in the Phase 2
prompt (`docs/kickoff-prompts.md`), which speaks of six choices. The list
had eight items: the seven below, and the two dependencies the crate
added, which decision 15 had already approved. All seven are taken as
accepted. As accepted:

1. **A photo is reproduced in linear light** (decision 6). A mid-grey of
   128 in a file is a fifth of the light of white, so on a material with no
   tone curve yet it asks for about four fifths of full burn; the tone
   curve from the grey-ramp card brings a real material to the right tone,
   and until one has been read, exposure and a dot-gain figure do.
2. **The one resample weighs the picture by the Catmull-Rom cubic kernel**,
   stretched to each pixel's footprint. It lets through a hundredth of a
   pattern of one-pixel stripes where a plain average let through a third,
   at the cost of a few hundredths of overshoot beside a hard edge.
3. **Sizes are millimetres on the piece**: the radii of sharpening and
   local contrast, and the fineness of a halftone screen, so the same
   settings look the same at any line interval.
4. **Error diffusion is walked back and forth and started 32 rows above
   every top edge**, which is why it takes a seed.
5. **A tenth method, a plain threshold**, beside the nine the brief lists,
   for art that is already black and white.
6. **Atkinson is left as it is**: it passes on three quarters of the error
   by design, and the tests pin what that does to light and dark tones.
7. **The pipeline uses every thread the machine has**, up to 32, and gives
   the same result on one.

`PLAN.md`, workstream 2, no longer lists them as open.

## 25. A whole job is a crate of its own: `ember-job`

Phase 2 had to answer the app's job commands (`job_new`, `job_check`,
`job_preview`, `trace_inspect`, `job_export_plan`, `job_export`) with the
real engine. What they do is mostly choosing: which crate makes the
artwork, with which of the draft's values, what the settings and interval
of each layer are, which warp the export draws through, what goes on the
job sheet. That choosing is logic, so it cannot live in the interface
(brief section 6), and the command line must reach all of it (section 6,
"the command line is a product").

- **It is a crate, `ember-job`, that both stand on.** The app's commands
  and `emberline-cli job new`, `report`, `preview` and `export` call the
  same functions, so a job behaves the same in both, and the golden jobs
  test what the app does. Putting it in the app's shell would have left
  the command line short; putting it in the command line would have made
  the app depend on a binary.
- **It holds no algorithm.** Each step is the crate that owns it; this one
  decides which, with what. It writes no file either: it returns each
  file's name and contents, and the command line writes them through
  `io.rs` (decision 23), the app through `ember-export`.
- **The draft is a document**, `emberline.draft`, the interface's
  `JobDraft` key for key, so a job set up in the app can be run from the
  command line and the golden jobs are drafts anyone can open. It names its
  picture by an id in the app and by a path, from the draft's own folder,
  on the command line.
- **Checking is not failing**: `check` returns problems by field of the
  draft and never refuses; `plan` and `make` refuse a draft that is not
  ready, with the same problems.
- **Previews are of the design page; the export is of the object.** The
  previews reduce a large photo to what the view or the grid needs; the
  export works from the full picture through `ember-geom`'s warp.
- **The steps for the control software are the engine's**, and state only
  what `docs/xtool-facts.md` records, because they are facts about Studio
  (rule 4).

## 26. The Windows installer

Phase 2 is asked for a Windows installer (brief, "Phase 2"). `npm run installer` in
`app/` checks the notices and makes it:
`target/release/bundle/nsis/Emberline_<version>_x64-setup.exe`, about
4.5 MB.

- **One installer, NSIS, for the user who runs it.** Tauri's NSIS bundle,
  with `installMode` `currentUser`: it asks for no administrator rights,
  installs for that user alone with an uninstaller, and keeps its
  uninstall entry under the user's own registry key. No MSI: one installer is what the brief asks for, and
  MSI needs WiX besides. `bundle.targets` stays `all` for the macOS build
  to come; the script asks for NSIS alone.
- **The installer reaches nothing on the network.** Tauri's default is to
  download Microsoft's WebView2 bootstrapper when the runtime is missing;
  `webviewInstallMode` is `skip` instead, and the installer checks for the
  runtime itself (`app/src-tauri/windows/hooks.nsh`), the way Microsoft
  documents: a `pv` value other than `0.0.0.0` under the runtime's client
  key, the machine's or the user's ("Distribute your app and the WebView2
  Runtime", "Detect if a WebView2 Runtime is already installed", Microsoft
  Learn, read 2026-12-10). Without it the installer says what to install
  and stops, rather than leave an app with an empty window. Windows 11
  comes with the runtime, and Windows 10 has been given it with Edge. The
  alternative, the runtime's offline installer inside ours, adds well over
  100 MB for a case that should not arise; it is the owner's to choose if
  it does.
- **The tools that make it are fetched once.** Building the bundle, Tauri's
  command line downloads NSIS and its `nsis_tauri_utils` plugin from
  Tauri's own releases on GitHub, checks their hashes and keeps them in the
  user's local data folder. That is the build, as `npm ci` is, not the
  shipped app. It happened on this PC on 2026-12-10 (NSIS 3.13,
  `nsis_tauri_utils` 0.6.1).
- **Third-party notices travel with the app.**
  `app/scripts/notices.mjs` writes
  `app/src-tauri/notices/THIRD-PARTY-NOTICES.txt` from what the Windows
  build is made of: the nine fonts with their OFL texts, the 237 crates the
  shell reaches through normal dependencies (`cargo metadata`, offline),
  and the npm packages of the interface's production build, each with the
  licence files its package carries, each distinct text once. It installs
  beside `emberline.exe`. CI checks it is current on the Windows runner,
  where those crates have been downloaded; a change to `Cargo.lock` or to
  the interface's dependencies means running `npm run notices` again. Five
  crates carry no licence file (`alloc-stdlib`, `selectors` and the three
  `webview2-com` crates); they are listed with the licence their manifest
  names. `selectors` is under the MPL 2.0, whose text is in the file
  through `cssparser`, and whose source is on crates.io.
- **It is not signed.** Signing needs a code-signing certificate, which is
  the owner's to obtain. Until then Windows SmartScreen warns when the
  installer is first run, and "More info", "Run anyway" goes on.

What was tried, on 2026-12-10, on this PC: the installer was built, run
silently into a scratch folder (`/S /D=`), and installed the app, the
notices and the uninstaller; the installed app started and opened its
window; the uninstaller, run silently, left neither files nor the
uninstall entry. The installer's refusal when
the runtime is missing has not been seen: every PC to hand has the
runtime. A unit test holds the settings, the hook's keys and the notices
in place (`the_installer_fetches_nothing_and_carries_the_notices`).

**A web view whose own process ends** (decision 17) was not started again
when this was written. WebView2 reports it through its `ProcessFailed`
event, which Tauri does not pass on. The owner allowed `webview2-com` on
2026-12-11, and decision 29 is what was built.

## 27. Two themes, Ember and Aurora

On 2026-12-10 the owner asked for a theme picker (issue #12), with a new
neutral theme as the default and Aurora kept as a choice. This reverses the
2026-12-08 decision in decision 13 and brief section 6.

- **Two choices, apart.** Settings, Appearance, has *Theme* (Ember or
  Aurora) and *Light or dark* (System, Light or Dark). Every theme has both
  modes. On `<html>`, `data-theme` names the theme (Ember also applies
  without it) and `data-mode` forces a mode (none: the system decides).
  Before there were themes, `data-theme` and the stored key `theme` held the
  mode. A stored mode found under that key is still read as the mode, so the
  owner's earlier choice of light or dark survives the change. The native
  window is told the mode only, since its chrome knows nothing of themes
  (`app/src/lib/theme.ts`).
- **Ember, the default.** Neutral zinc greys and one warm ember orange,
  `#f97316`, for buttons, the active choice, selection and focus. Dark text
  sits on the orange (6.2:1). Orange as text is deeper: `#b63d0b` on
  light, `#fb923c` on dark. There is no wash of colour behind the window
  chrome. Caution is yellow and danger red, kept apart from the orange so a
  warning never looks like something to press. The owner chose the orange
  and the greys (A and 1) from a mockup of the real screens, side by side
  with Aurora. The smaller choices were left as the mockup proposed them:
  the name, no wash, orange section headings, and yellow and red.
- **Aurora, kept.** Marklet's values, but five in light deepened to pass AA
  (below). [`aurora-theme.md`](aurora-theme.md) lists them with Marklet's
  originals.
- **Every pair that carries text meets WCAG AA, in every theme and mode.**
  The text is small (11 to 13 px), so that is 4.5:1; what is seen but is
  not text (focus rings, outlines, a banner's icon) needs 3:1.
  `app/tests/tokens.test.ts` works out each theme in each mode the way the
  cascade does and checks the pairs: text, secondary text, orange or accent
  text and danger text on the sheet and the bar; each coloured chip on its
  tint; text in each kind of banner; text on the selection and behind
  pictures; secondary text in a segmented control; and the text on each
  stop of the glow. Checked first on 2026-12-10, Aurora's light theme fell
  short in about twenty places, the small coloured chips worst (2.9:1), and
  so did a few of Ember's first values. The owner chose to fix Aurora rather
  than keep it unchanged. Each failing colour was darkened by mixing in
  black, in steps of one per cent, until it passed: Aurora's `--muted`
  (5 %), accent (11 %), pink (13 %), amber and green (22 %); Ember's orange
  text (6 %), red (11 %), amber (9 %) and green (8 %). Hues are unchanged.
- **The chips' tint is lighter.** A chip, and a done step's badge, put
  coloured text on a tint of the same colour. The tint went from 16 % (22 %
  for badges) to 10 %, which the owner allowed, so that the colours
  themselves needed less darkening.
- **Each theme has its icon.** The owner asked for an Ember icon on
  2026-12-10 and chose it from three candidates: the same mark, three
  lines and a dot on Ember's charcoal, with the lines in three of Ember's
  oranges, deepest at the top, and the dot a hot pale core in an orange
  ring (`app/src/assets/icon-ember.svg`). Aurora's is the old icon,
  unchanged (`icon-aurora.svg`). The title bar shows the icon of the theme
  in use. The app's own icon files (`app/src-tauri/icons`, made with
  `npx tauri icon src/assets/icon-ember.svg`, without the Android and iOS
  folders it also makes) are Ember's, the default's, because Windows shows
  them before any theme is read. Each icon is drawn only in its own theme's
  colours (`tokens.test.ts`).

## 28. Overlapping outlines are welded at export

On 2026-12-10 the owner found that xTool Studio engraves a crossing of two
outlines as a hole (`xtool-facts.md`, "Overlapping outlines cut holes"):
its fill behaves like the even-odd rule, and Emberline's artwork is drawn to
the non-zero rule (decision 9). Issue #15 asked for a union of the outlines
of each filled layer, so that what is exported has no overlaps and its holes
read the same by either rule.

- **Every filled layer is welded by `svg::write`**, after the rounding to
  the file's grid and its check, so every file Emberline writes is welded,
  whichever crate drew the artwork. The weld is `ember_export::weld`, also
  callable on its own; `weld::has_overlaps` says whether a layer needs it.
  Scored layers are lines, not areas, and are never touched. Decision 9
  stands: the artwork in memory is still non-zero, and the weld makes the
  file mean the same under Studio's rule.
- **A layer with nothing covered twice is left exactly as it is.** Most
  artwork is: a trace, a font without overlapping parts. Its file is
  byte for byte what it was. The test is the same computation as the weld,
  so the two cannot disagree. Because a welded layer has nothing covered
  twice, welding a second time changes nothing.
- **Overlapping outlines are flattened; the rest keep their curves.** An
  outline that nothing touches or comes within twice the tolerance of is
  written with its own curves, turned round if need be. The outlines that
  overlap become straight lines within `weld::TOLERANCE_MM`, 0.002 mm, of
  their curves, and the union is taken of those. The alternative, keeping
  Béziers, would mean cutting cubics where they cross other cubics: that
  has no exact answer, so the welded edges would be as good as a numerical
  root-finder and no better, and the checks below could not be exact. Two
  micrometres is a fifteenth of the infrared module's 0.03 mm spot and a
  fortieth of the blue module's; the price is a longer file where outlines
  were welded. The two narrow cases where keeping curves falls short of
  exact, a sliver below the tolerance and a theoretical one, are set out
  beside `CLEARANCE` in `weld.rs`.
- **Exact arithmetic on the file's grid.** Every point is first put on the
  SVG's grid of a tenth of a micrometre, as `i64`, and every test after
  that (orientation, crossing, which side, which pixel) is exact in `i128`.
  Coordinates are limited to 2^38 units (27 km from the page's corner),
  which keeps every product in range; artwork beyond that is refused by
  name. Floating point is used only to judge how near outlines come, for
  keeping curves, and only with + − × ÷ and square roots, which round the
  same everywhere; so the result is the same on every platform (decision 10).
- **The method**, each step written here from its paper:
  1. *Iterated snap rounding* (J. D. Hobby, "Practical segment
     intersection with finite precision output", Computational Geometry
     13, 1999; D. Halperin and E. Packer, "Iterated snap rounding",
     Computational Geometry 23, 2002): crossings are rounded to the grid
     as "hot pixels", and every edge that passes through a hot pixel is
     bent through its centre, each new piece checked again in turn. The
     rounded edges cannot cross anew, and every point stays on the grid.
  2. *The arrangement* (M. de Berg, O. Cheong, M. van Kreveld and
     M. Overmars, *Computational Geometry: Algorithms and Applications*,
     3rd ed., 2008, chapter 2): the pieces become a doubly connected edge
     list, edges drawn twice merged with their counts added, and the
     winding number of every face found by one ray per connected piece and
     a walk across the edges.
  3. *The result* (F. Martínez, A. J. Rueda and F. R. Feito, "A new
     algorithm for computing Boolean operations on polygons", Computers &
     Geosciences 35, 2009): the union is the edges with a winding number
     other than zero on one side and zero on the other, joined into
     contours that turn inward where two meet at a point, so that shapes
     touching at a corner stay two. A contour that passes through a point
     twice, as where a hole touches its outline, is cut there into
     contours that pass through each point once.
  No code was taken from any library.
- **Laid out the same way every time.** Each outline runs clockwise as
  drawn, with its holes after it, running the other way, as one path; paths
  come in the order of the artwork they came from.
- **Checked, not trusted.** The arrangement checks that it is planar before
  winding numbers are taken, and the snap rounding has a budget; either
  failing is an error that names a fault in Emberline, not a wrong file.
  The tests fill every welded layer by both rules, with the fixtures'
  rasterizer, which shares no code with the weld, and compare it with the
  artwork as drawn: in the weld's own tests, on random layers, in the
  export contract and in the text and geometry crates' tests.
- **What it changed.** Ten golden SVGs changed (the drawing and the text
  for each material). Measured before the change, the text files would
  have engraved 3.4 mm² of holes each, where letters of the script overlap,
  and the drawings had specks: small loops the trace's curve fitter leaves
  at sharp corners. Welded, both rules agree. The arced "Happy Birthday" in
  Pacifico is four shapes, not thirteen: letters that join are one outline.
- **Cost.** A layer of 600 overlapping shapes welds in 0.2 s in a release
  build; the budget, `perf_weld_a_crowded_layer`, is 3 s.

## 29. The window is brought back when its web view ends

The owner asked on 2026-12-11 for the window to recover when its web view's
own process ends, rather than stay empty (decision 17 found the cause on
the development PC: an overlay tool's hook library), and allowed
`webview2-com` as a direct dependency of the shell (decision 15). None of
the five guards of decision 17 was loosened.

- **What WebView2 says, and what is done about it.** WebView2 raises
  `ProcessFailed` with the kind of process that ended. What to do is
  Microsoft's advice ("Handling process-related events in WebView2", and
  the reference for `ICoreWebView2ProcessFailedEventArgs`, Microsoft Learn,
  read 2026-12-11):
  - the *browser process* (kind 0) holds every web view, and they are all
    closed with it and have to be made again. The app closes its window
    and makes it again;
  - the *page's own process* (kind 1, the main frame's renderer) is put
    back with an error page in it, and Microsoft suggests reloading. The
    app loads its page again;
  - the GPU's, a utility's and the other helper processes (4 to 9) are
    started again by WebView2 itself, and a subframe's (3) does not arise:
    the app's page has no frames. Nothing is done;
  - an *unresponsive page* (2) is reported every few seconds for as long as
    it lasts, and Microsoft leaves the threshold to the app. Nothing is
    done: the app's long work runs on the Rust side, so a page that does
    not answer is busy with something it will finish, and loading it again
    would throw away the job.
- **The window is made by the one function that made it**, `open_main_window`
  in `app/src-tauri/src/lib.rs`, with the same label, title, proxy
  arguments and data folder; the navigation guard is a plugin of the app
  and applies to it as it did. Two windows cannot share the label that the
  capabilities name, so the old one is closed first and the new one made
  once it has gone, on the app's `ExitRequested` event; the closing that is
  part of a restart is the one closing that does not end the app.
- **The work is never done inside WebView2's call.** Microsoft asks for
  work to be scheduled for after the handler; the handler hands it to a
  thread, and Tauri carries it back to the window's thread in good order.
- **The page says so.** `app_info` counts the restarts of the run, and the
  page, which is a fresh one each time, shows a notice above the screen:
  the window was started again, a job that was open is not there any more,
  files already written are as they were. What the page held of a job is
  lost; pictures the engine had opened stay open on the Rust side but are
  no longer named by any page.
- **Not for ever.** Three restarts within a minute are the last. A fourth
  failure is met with the system's own message box, saying the window
  stopped working three times within a minute and could not be shown
  again, naming a tool that hooks into other programs as a likely cause,
  and the app closes. A web view that ends at every start would otherwise
  flicker without end. It gives up once: anything that ends while the box
  is up, or after, is left alone, so there is never a second box.
- **The three calls need `unsafe`.** Reading the event's kind, finding the
  web view behind the controller Tauri hands over, and adding the handler
  are COM calls, which the `windows` crate declares unsafe; there is no
  safe way to make them. Everything that ships forbade `unsafe` (decision
  2), and `forbid` cannot be lifted in one place. So the shell writes the
  workspace's lints out, with `unsafe_code = "deny"`, as `ember-fixtures`
  does, and allows the two blocks that make the calls by name, each with
  its reason. Tests in `lib.rs` fail if the shell's lints and the
  workspace's drift apart in any other way, or if an allowance appears
  anywhere but those two blocks of the Windows listener. Every engine
  crate and the command line still forbid `unsafe`.

What was tried, on 2026-12-11, on this PC, in the smoke test's build:
through the web view's debugger, the page's process was ended
(`Page.crash`) and the app loaded the page again; then the browser process
was ended (`Browser.crash`) and the app, the same process, made its window
again, with a new web view started with the proxy that leads nowhere, whose
page refused to leave as the first did, and whose close button ended the
app. The smoke test does both on every run. The message box that gives up
has not been seen: it needs the web view to end four times within a
minute, and the rule that decides it is held by unit tests.

On macOS and Linux nothing listens: the web views there have no such
event in Tauri, and no fault of this kind has been seen on them.

## 30. A picture dropped on the window

The owner asked on 2026-12-11 for a picture dropped on the window to be
opened, through Tauri's own drag-and-drop event handled on the Rust side,
with its path passed to `source_open`, and for a dropped file never to
navigate the web view.

- **Who hears the drop.** Tauri's handling of drops is on by default. While
  it is, wry tells WebView2 to take no drop from outside
  (`ICoreWebView2Controller4::SetAllowExternalDrop(false)`, in wry 0.58's
  `webview2/mod.rs`) and registers the window's own drop target, so the
  system hands every drop to the Rust side and the web view is handed
  nothing. `app/src-tauri/src/dropped.rs` listens for the window's
  `DragDrop` events; a test in `lib.rs` fails if the window ever turns
  Tauri's handling off, or stops listening.
- **What is judged where.** The Rust side judges what was dropped: one
  file, not a folder, whose first 512 bytes begin as a kind the reader
  reads, as `ember_import::format_of` tells it (a PNG or a JPEG, and a
  HEIC since decision 33). Such
  a file's path goes to the page in the event `picture_dropped`, and the
  page opens it with `source_open`, exactly as a path from the file
  dialog; whether it reads is the reader's to say. Anything else is
  refused in the event with a sentence: for a file of another kind, the
  reader's own refusal (`ember_import::decode` of those first bytes, with
  the path put in front as `ember_import::read` puts it), word for word
  what opening it would have said, without reading the rest of a large
  file. Nothing in `ember-import` changed. `drop_hover` tells the page
  while files are held over the window, and the page says a picture may be
  dropped.
- **Which job it goes to.** A drop takes the owner to the job's first
  step. If the job's kind of source starts from a picture, the picture is
  opened there; if not, or if no kind is chosen yet, it is kept and opened
  as soon as one that starts from a picture is chosen. Whether a picture is
  a photo, clip art or a drawing is the owner's to say, so the app does
  not guess it.
- **The page refuses a drop too** (`refuseDrops` in `app/src/lib/stay.ts`):
  it takes any file dragged over it and does nothing with it, which keeps
  a browser from loading the file. It is a backstop, not a sixth guard:
  no drop from the system reaches the page while Tauri hears drops, and on
  this PC, with Tauri's handling turned off and the backstop left out
  together, a real drop of an HTML file still loaded nothing and the app's
  navigation guard was asked about nothing. It is held to its job by unit
  tests alone.

What was tried, on 2026-12-11, on this PC, in the smoke test's build. The
smoke test drops two files on the window from the system, as from
Explorer: `app/tests/smoke/drop.ps1` begins an OLE drag in a window of its
own and moves the mouse onto the app's, after making the app's window
topmost and checking that every point the drag crosses is the app's or its
own, and puts the mouse back. An HTML page that would ask the test's
listening server for a picture is refused by name, nothing is loaded or
asked for, and the server hears nothing; the page says a picture can be
dropped while the file is held over it; then a PNG is opened by the engine.
With Tauri's handling turned off, the refusal, the notice and the opening
all fail, so the checks do hold the drop to the Rust side. The check that
nothing is loaded could not be made to fail in any setting tried. Before
that, a drop through the web view's debugger (`Input.dispatchDragEvent`)
was tried; it reaches the page behind the system's drop handling, and
loaded nothing whatever was turned off, so it tested nothing and was
dropped.

On macOS and Linux Tauri hears drops the same way; it has not been tried
there.

## 31. Finding the calibration card in a photo

The owner asked on 2026-12-11 for the grey ramp's corners to be found in a
photo of it, reusing the page finder where it fits, with the person able to
correct them before the card is read. Until then a photo had to be cropped
to the card's outer corners first.

- **What is looked for.** The ramp has a solid square in each corner, the
  top-left one larger (4 mm against 2.5 mm), and its corners are the outer
  corners of those squares (`ember_sim::card::ramp`). The page finder's
  way, the largest light area away from the border, does not fit: the
  card is burned on a piece of material that may reach well past it, and
  the material, not the card, is that area. The squares are what is
  certainly the card's, so they are what is found
  (`ember_trace::marks`). It knows nothing of ramps: a `MarkedCard` is a
  size, the two square sizes and the places that are solid or bare, and
  `ember_job::calibration` builds one from the ramp's ticket.
- **How.** A pixel is a mark if it is darker (or, for a material that
  burns light, lighter) than the mean round it by a share of that mean.
  Uneven light scales both alike, so the share holds across a shadow.
  The share is tried at three depths: a desk only a little darker than
  the material, beside a card cut flush to its corners, is a mark at the
  first and runs into the squares there, but not at the others. Each area
  of marks is reduced to four corners by the page finder's own convex
  hull and corner choice; the squares are matched four at a time, the
  larger first and the others clockwise, and the projective map from the
  card is fixed by their middles (Heckbert's square-to-quadrilateral map,
  composed). A guess is kept only if each square is the size the map
  makes it and the card's solid and bare places, read through the map,
  look as they should; the best agreeing guess wins. Each side is then
  measured along the outer edges of its two squares with the page
  finder's own edge search and line fit, to a fraction of a pixel. Those
  were split out of `page.rs` for it, not copied.
- **Which way up.** The larger square says where the top-left is, however
  the card lies in the photo, so a found card is handed to the read-back
  the right way up. The read-back's own turning of an upside-down card
  (`read_ramp`) is still there for corners given by hand.
- **The person checks.** In the app the card is found when the photo is
  chosen and its corners are shown on it, not read at once: the larger
  handle sits on the larger square, any handle can be dragged, and the
  card is read when the person asks. A card that is not found starts from
  corners a little inside the photo's, with a sentence saying to place
  them. The photo is kept open while that happens and let go of when
  another is chosen or the screen is left. The trace workspace's corner
  handles became the same component.
- **What it does not do.** No card is reported unless all four squares
  are found and the card's own marks agree: a corner square cut off,
  covered or lost in glare gives none, and so does a card cut flush on a
  desk as dark as its marks, where the outer edges of the squares cannot
  be seen. Those cases are the person's. A guess whose sides cannot be
  measured is still given, with `measured` false, from the squares'
  middles, a pixel or two out.
- **Testing.** The fixtures photograph the material through a
  perspective map with uneven light, grain and blur (`ember-fixtures`
  `paper`); `photograph_over` lays it on any desk, and `busy_desk` draws
  one of wood grain and scattered dark and light shapes, from a seed. The
  real ramp is burned into such a photo from its own raster in
  `ember-job`'s tests, found, and read, and the reading compared with the
  one the true corners give. A 12-megapixel photo is searched in 0.05 s
  here, and in 0.19 s on a cloth covered in dark squares in the card's own
  proportions, the hardest desk for the search, against a budget of 3 s.

## 32. The fonts installed on the computer

The owner asked on 2026-12-11 for the fonts installed on the computer to be
offered, through a search of the system's font folders with no dependency,
read by `ember-text`'s own parser; the bundled fonts to stay, listed first;
and a job set in an installed font to say so plainly where the font is
missing.

- **Where the search lives.** An engine crate opens no file and knows no
  platform, so the search is a crate of its own outside the engine,
  `emberline-fonts`, which the command line and the app shell both use. It
  depends on `ember-core`, `ember-text` and `ember-job` alone. The
  folders: on Windows `%WINDIR%\Fonts` and
  `%LOCALAPPDATA%\Microsoft\Windows\Fonts`, where Windows puts a font
  installed for one person; on a Mac `/System/Library/Fonts`,
  `/Library/Fonts` and `~/Library/Fonts`; on Linux `/usr/share/fonts`,
  `/usr/local/share/fonts`, the data folder's `fonts` and `~/.fonts`.
  Each is searched four folders deep, in the order of the files' paths, so
  the result is the same each time. `EMBERLINE_FONT_FOLDERS`, a list in
  the form of `PATH`, takes their place; the tests use it. Nothing asks
  the system what it has registered, so a font kept elsewhere is not found
  (listed in `PLAN.md`).
- **What is offered** (`ember_text::installed`, which opens nothing: it is
  handed each file's name and bytes). Files ending `.ttf`, `.otf`, `.ttc`
  and `.otc` are read. Each face of a collection is offered by its number.
  A variable font is offered once, at the regular weight (400) if its
  weight axis reaches it and its default otherwise, and named for that
  weight; its other axes stay at their defaults. A bitmap font (`.fon`,
  `.fnt`), a PostScript Type 1 font, a web font, a Mac suitcase, a file
  over 256 MB, and a file the parser refuses are listed with the reason,
  which the app shows on request and `text fonts --installed` prints. The
  same family and style twice is offered once, the first met.
- **What a job records.** `TextAdjust.font` became `FontName`: a bundled
  font is still its id, a string, so every draft written before reads as
  it did; an installed one is `{"family", "style"}`, the name a person
  knows it by and the one that finds it on another computer. A file path
  would not: the same font sits in different places on different
  computers. The document's version did not change, since nothing that
  read before reads differently.
- **Setting it.** `check::Inputs` gained `fonts`, an `InstalledFonts`: the
  job asks it for a font by name and gets it set as offered, or none.
  `emberline-fonts::ThisComputer` searches once, the first time a font is
  wanted, and reads a font's file only when the font is used, keeping it
  for the next time. `NoInstalledFonts` stands for a computer with none.
- **Missing.** Where the computer has no font of the name, the check puts a
  problem on `text.font`: the job is set in that font, a font installed on
  the computer it was made on, this one has none of that name, and the
  person should install it or choose another. The job is not ready and
  nothing is exported; nothing else is put in its place, since lettering
  in another font is a different design. In the app, the font list still
  shows the missing font, as "(not on this computer)", so the problem
  under it reads true.
- **Speed.** This computer's 543 font files, 412 MB, are searched in 2.8 s
  the first time after a restart, almost all of it reading the disk, and
  in 0.16 s once they are in the system's cache; parsing them takes 5 ms.
  The app searches away from the window's thread the first time the font
  list is asked for, while the workspace says it is fetching the fonts.
  Reading only the tables the catalogue needs would make the first search
  quicker, at the cost of a reader of our own; it was not worth it.
- **The command line.** `text fonts --installed` lists the catalogue, in
  words or JSON; `--font` takes an installed font by its full name or
  family when the name is not a bundled font's, which is looked for first.
  The one file used is announced with `io::input` like `--font-file`'s
  (approved on 2026-12-09), so nothing is written over it. `job` commands
  hand the job the computer's fonts.

## 33. Reading HEIC, an iPhone's own photos

An iPhone saves its photos as HEIC unless it is set to "Most Compatible",
and Phase 0.5 refused them by name ("For the owner", 4). On 2026-12-11 the
owner asked for the options to be compared before anything was added, and
chose the one recommended: `heic-rs`, a decoder written in Rust, in
`ember-import`.

- **The options.** A pure-Rust decoder: `heic-rs` (MIT or Apache-2.0)
  reads the HEIF container and decodes HEVC itself, with no dependencies
  of its own when built without its optional thread pool, no `unsafe` code
  (`forbid(unsafe_code)`), and a `no_std` core. Windows' own decoder (WIC),
  called from the shell: it needs Microsoft's HEVC extension, which a
  person may not have and which is sold, and it would put platform code
  where the engine has none, leaving the command line on macOS and Linux,
  and CI, unable to read the files. A C library: `libheif` with `libde265`,
  both LGPL-3.0, which brings a C build into every platform and the
  LGPL's terms into the shipped app. Only the first reads the same on
  every platform from the engine itself.
- **How it is used.** Built with `default-features = false`: one thread, no
  dependencies. `heic::decode` asks the decoder for 8-bit RGB, or 16-bit
  for a 10-bit file (scaled to the full 16 bits, which a test holds), with
  alpha where the file has an alpha picture. The decoder is strict: a
  property marked essential that it cannot act on refuses the file, since
  what is shown would depend on it. Its messages are not passed on; a file
  is damaged or incomplete, or of a kind not read, with the kind named
  (decision 18's rule). The size is checked against `MAX_DECODED_BYTES`
  from the container before anything is decoded.
- **Orientation.** A HEIC states how to show its picture in its `irot`
  (rotate) and `imir` (mirror) properties, to be applied in the order the
  file lists them. Their sum is always one of Exif's eight orientations; it
  is worked out from the properties and applied by the reader as for a
  JPEG, in the one pass that also makes the decoder's bytes into pixels. A
  file that also crops (`clap`) has the decoder apply every property
  instead. The Exif block an iPhone also writes carries the same turn as a
  tag; it is not applied as well, which would turn the photo twice. The
  orientation is reported in Exif's terms, and the command line and the
  app say the file asked for it, not its tag.
- **What else is in the file.** An iPhone's HEIC holds the photo in tiles
  of 512, a thumbnail, a depth map and an HDR gain map. Only the photo is
  read; the gain map is not applied, so an HDR photo is read as the
  ordinary picture every other viewer shows. AVIF, built on the same
  container with another codec, is still refused by name.
- **Colour.** As decision 18: reported, not converted. An ICC profile is
  judged as for any file; without one, the container's `nclx` code points
  are, and an iPhone's say Display P3, so an iPhone's photo gets the same
  note as an iPhone's JPEG.
- **Test files.** None can be taken from a camera and kept in the
  repository (brief section 7), and no encoder was to be added, so
  `ember-fixtures` writes HEIC itself (`heic.rs`, with `hevc.rs`): the
  container as ISO/IEC 23008-12 lays it out, in a single picture or a grid
  of tiles, with turns, mirrors, crops, alpha, 10 bits, ICC and `nclx`,
  Exif, a thumbnail, a depth map and a gain map; the pictures in HEVC's
  PCM mode, which stores the samples as they are, so that a writer a few
  hundred lines long is enough. Every kind it writes was read by Windows'
  own decoder as well as by `heic-rs`. `heic-rs` gave back what was written
  within one level everywhere; Windows within two on the tiled files and
  within one at 10 bits. Windows reads an untiled 8-bit file about 26
  levels off, because it applies BT.709's matrix where the file states
  BT.601's, and converts a Display P3 file's colours, as it should; neither
  is a fault of the file. `testdata/fixtures/phone/photo.heic` is one such
  file, as an iPhone held upright writes it, written by `cargo fixtures`
  and checked byte for byte; the command line's tests and the smoke test
  open it.
- **What that does not test.** PCM leaves out everything that makes HEVC
  small: prediction, transforms, the coded residuals, and the deblocking
  and SAO filters. Those are tested by `heic-rs`'s own suite, not here.
  The owner's own iPhone photos are the check that remains, by hand; the
  testing checklist in `PLAN.md` asks for portrait, landscape and a photo
  with depth. A failure there would be `heic-rs`'s to fix, or the point to
  reconsider.
- **The same bytes on every platform.** HEVC decoding is defined in
  integers, `heic-rs` converts colour in fixed point (its coefficients are
  worked out with plain multiplication and division, which round the same
  everywhere), and a `no_std` crate cannot reach the platform's maths
  library, so nothing in it rounds differently by platform. A test pins
  the fingerprints of two decoded files, and CI checks them on Windows and
  Linux.
- **The budget.** A 12-megapixel iPhone photo (4032 x 3024, stored on its
  side in tiles of 512) opens within **2 seconds** and **2.5 times the
  opened picture** in memory; `tests/budget_heic.rs` holds it to that in
  the release build. Measured on the development PC: 0.18 s and 2.03 times.
  The time is the reader's and the container's: the test file is PCM, so
  the decoding a camera's file needs is not in it.
- **For the owner: patents.** `heic-rs`'s NOTICE says that it grants no
  patent licence for HEVC. HEVC is covered by patents that are licensed
  through pools, which is one reason Microsoft charges for its extension;
  shipping a decoder in a program is the kind of thing such licences
  concern. Whether that matters for Emberline is a question for the owner,
  not one this record answers.

## 34. A Studio project file, beside the other files

The owner asked on 2026-12-11 whether Emberline could write an xTool Studio
project with every layer's settings filled in, so that nothing has to be
typed in from the job sheet. The research is in
[`xtool-facts.md`](xtool-facts.md), "Studio's project files (.xcs and .xs)",
and the proposal in [`xcs-proposal.md`](xcs-proposal.md). The owner accepted
the proposal the same day, answering its six questions:

1. **Build it**, as an extra file beside the SVG, the PNG and the job
   sheet, never in their place. The job sheet stays the record of where
   each setting came from, which the project file cannot carry.
2. **Write `.xcs`**, Studio's legacy format: one JSON file, simpler to
   write and to check than `.xs`, which Studio has saved by default since
   1.7. If Studio ever stops opening `.xcs`, the design moves to `.xs`.
3. **The changes to shared code are approved**: a module `xcs` in
   `ember-export`, a writer `io::write_project`, and a reader for
   Emberline's own `.xcs`, for the read-back. No other session is working
   on that code.
4. **The refusals are approved.** No `.xcs` is written unless every layer
   has a power, a speed and a number of passes. Studio's defaults and the
   values in xTool's own files are never used in their place, so the rule
   never to ship an invented power or speed holds (brief section 5).
   Greyscale pictures, two modules in one job and rotary jobs are refused
   until the owner's samples, and for the rotary the burn of
   `docs/geometry.md` section 15, have settled them.
5. **The owner's sample files go into the repository**, under
   `testdata/xtool/`, after the session has checked them for a PC name, a
   serial number and account details, as `xcs-proposal.md` section 8 says.
6. **The app does not read which Studio version is installed.** Reading
   another program's installation is fragile platform code. The owner
   checks again after each Studio update, and the job sheet names the
   Studio version the `.xcs` was checked against.

Nothing is built yet. The order of work is `xcs-proposal.md` section 10; it
starts with the owner's sample files.

## 35. A photo's subject is found by a graph cut, not by a learned model

Brief section 4.2 asks for subject isolation, by hand at least, with
automatic detection as a stretch that must run on the computer. On
2026-12-11 the owner asked for it to be built: written here from published
papers, with a graph cut seeded by a rough box as the expected approach, an
automatic first guess and refined edges; and for work to stop and ask
before any learned model or inference library was added.

No model was added, and nothing was asked for. Nothing is downloaded, no
dependency is new, and the app's size is unchanged.

- **The method**, in `ember_photo::subject`, each part written in this
  repository from its paper:

  | Part | From |
  |---|---|
  | The cut: the colours of each side kept as a mixture of five Gaussians, the picture divided to fit them, and the two learnt again by turns, eight rounds at most | Rother, Kolmogorov and Blake, "GrabCut: Interactive Foreground Extraction using Iterated Graph Cuts", ACM Transactions on Graphics 23(3), 2004 |
  | How a mixture is started, by splitting the group of colours that spreads most | Orchard and Bouman, "Color Quantization of Images", IEEE Transactions on Signal Processing 39(12), 1991 |
  | The minimum cut itself | Boykov and Kolmogorov, "An Experimental Comparison of Min-Cut/Max-Flow Algorithms for Energy Minimization in Vision", IEEE PAMI 26(9), 2004 |
  | The border cut again at the mask's size, in a band along the small cut | Lombaert, Sun, Grady and Xu, "A Multilevel Banded Graph Cuts Method for Fast Image Segmentation", ICCV 2005 |
  | The soft edge, which keeps strands of hair in part | He, Sun and Tang, "Guided Image Filtering", ECCV 2010; with Crow, "Summed-Area Tables for Texture Mapping", SIGGRAPH 1984 |
  | The first guess, when no box is given: the picture's border taken for background and colours that keep together for subject | Wei, Wen, Zhu and Sun, "Geodesic Saliency Using Background Priors", ECCV 2012; Zhu, Liang, Wei and Sun, "Saliency Optimization from Robust Background Detection", CVPR 2014; Perazzi, Krähenbühl, Pritch and Hornung, "Saliency Filters", CVPR 2012; Cheng, Zhang, Mitra, Huang and Hu, "Global Contrast Based Salient Region Detection", CVPR 2011; Otsu, "A Threshold Selection Method from Gray-Level Histograms", IEEE SMC 9(1), 1979 |

  No code was taken from any implementation of them.
- **Why not a learned model.** The box-seeded cut does what was asked: on
  pictures with a known subject it keeps the whole subject inside a box in
  every scene tried, and a stroke or a few put right what a crowded
  background lets in. A model would do better in one place, the guess with
  no box, and at a price the brief counts: a file of weights to ship (from a
  few megabytes for the smallest published for this to well over a
  hundred; remembered, not looked up afresh for this record), an inference
  library as a dependency (the pure-Rust ones are large trees of crates;
  the usual one is a C++ library built for each platform), weights and
  training pictures whose licences must be read one by one, and results
  that are the same on every platform only if the library's arithmetic
  is. If the guess proves too weak on the owner's own photos, that is the
  question to put, with the size, the licence and the dependencies made
  exact for the model proposed.
- **What it does and does not do**, measured on generated scenes
  (`ember_fixtures::subject`): a figure in front of crowded shelves, a
  portrait with strands of hair, and a tan dog on a carpet of nearly its
  own colour.
  - *With a box*, the subject is kept whole in all of them (over 99% of
    the figure, over 97% overlap on the portrait and its strands, over 93%
    on the dog). In front of the shelves, things beside the figure of
    nearly its colours come with it: up to 4.5% of the background.
  - *With strokes of the brush as well*, a stroke through what is wrong
    puts it right: the crowded scenes took one stroke to six to pass 97.5%
    overlap.
  - *With no box*, the portrait is found whole. In the crowded scene the
    guess finds part of the figure, or takes some of the shelves with it,
    or finds nothing; of the dog it finds all or nothing. It never returns
    the surroundings in place of the subject: a guess that lies along more
    than three tenths of the picture's top and sides is thrown away, and
    then nothing is found, which the job's check reports as a problem.
  - It tells subject from background by colour and by where the picture
    changes. It does not know what a person is.
  - **It has not been tried on a real photograph.** None may be kept in
    the repository (brief section 7), and the scenes are drawings. The
    owner's own photos are the check that remains (`PLAN.md`, "For the
    owner").
- **Choices made here, not in the papers.**
  - The cut is made on the picture reduced to 512 pixels on its longer
    side and the mask is at most 1024 (`CUT_PX`, `MASK_PX`). Engraved
    200 mm wide at 125 lines to the centimetre, a pixel of the mask is two
    and a half laser lines, and the mask is stretched smoothly over the
    picture. That is what makes a 12-megapixel photo take a quarter of a
    second, and the cost not grow with the photo.
  - The bottom of the picture is not taken for background, in the guess
    or under a box: a subject leaves a photo at the bottom, as the
    shoulders of a portrait do. The guess leaves the bottom edge out of
    its border. Under a box that stops within a twentieth of the picture's
    height of its bottom, the sliver below teaches the cut nothing; left
    in, it taught that a portrait's jacket was background, and a box drawn
    a fiftieth short found 13% of the picture where the subject is 40%.
    The running app showed that, not the tests, which now hold it.
  - Where the picture is already clear (alpha below a half) there is no
    subject, and the colours the file holds there teach neither side.
  - Pieces of subject under 3% of the largest are dropped and holes under
    0.2% filled, so that a fleck of the subject's colour on a shelf is not
    engraved and the gap under an arm is kept.
  - A box round the whole picture says nothing and counts as none.
  - A mark of the brush is never overruled, and one that keeps outside
    the box makes the box larger.
  - The arithmetic is of the kinds that round the same everywhere, with
    `libm` for the rest, and the work is divided among threads the same
    way whatever their number, so the mask is the same bytes on every
    platform (decision 10); a test compares one thread with seven.
- **The budget.** A 12-megapixel photo within **10 seconds** and **160 MB**
  beyond the picture, in a release build
  (`crates/ember-photo/tests/subject_budget.rs`). Measured on the
  development PC: 0.23 s and 97 MB.
- **In the job.** The mask is part of the job and saved with it: the draft
  gains `photo.subject`, which holds the box it was looked for in, whether
  the box was a guess, the subject's share of the picture, and the mask as
  an 8-bit grey PNG in base64 (some tens of kilobytes). Kept, not found
  again, so that a job opened later engraves what it engraved before even
  if the method has changed since. The field is left out when there is no
  subject, so drafts written before read as they did, the golden jobs are
  unchanged, and the draft's format version stays. What is engraved is the
  found mask with every stroke of the brush laid over it in order; with no
  found subject the strokes stand alone, as they always did. A subject
  looked for and not found is a problem at `photo.subject`, and nothing is
  exported until a box, a stroke or forgetting it answers.
- **Shown without the engine choosing a colour.** A new preview stage,
  `subject`, is the photo as it was opened with everything left out made
  clear, on the page of `source`. The app lays it over the source, which
  it shades with the theme's own scrim. The engine draws no tint, and the
  interface no mask.
- **In the app** the photo workspace has "Find the subject", a box drawn
  over the original, and the two brushes. While there is a found subject,
  each change to the strokes has it looked for again in the same box, with
  the strokes as what is known: the brush corrects the cut and does not
  only paint over it. That is one new command, `subject_find`
  (`docs/app-commands.md`).
- **On the command line**: `photo convert|preview --isolate`, with
  `--isolate-box X,Y,W,H` in the photo's pixels and `--isolate-mask FILE`
  to see what was found; `job subject DRAFT [--box X,Y,W,H | --clear]`,
  which keeps it in a draft; and `job preview --stage subject`.
- **What changed in shared code, and why.** The owner allowed changes to
  `ember-core`, `ember-import`, `ember-export` and the command line's
  `src/io.rs` for this work. None was needed, and none of the four was
  touched. What did change outside `ember-photo`:
  - `ember-job`: the draft's new field, `subject.rs`, the `subject` stage
    and the check. It now depends on `ember-import`, which it used only in
    tests, to read the mask's PNG back; and holds a base64 reader and
    writer of thirty lines, as the app's shell does, where a dependency
    would need asking for.
  - `ember-fixtures`, whose catalog is shared: a module `subject` that
    draws the scenes with their true masks, a fifth family of committed
    fixtures (`subject/figure`, `subject/portrait`, `subject/pale-dog`),
    and `Truth::subject_box`. Existing fixtures are byte for byte as they
    were.
  - The app's picture pane takes a second picture laid over the first.

## 36. The engine keeps building for the browser

The web spike (`docs/web-spike.md`, 2026-12-11) found that every engine
crate builds for `wasm32-unknown-unknown` unchanged, and that the engine in
a browser writes the command line's files byte for byte. It recommended
building a web app later, if ever, and meanwhile keeping that possible. On
2026-12-11 the owner asked for a CI job to do it: a build only, run only
when the engine or the workspace's manifests change, folded into
"CI result".

- **What it builds.** The nine engine crates (`ember-core`, `-import`,
  `-export`, `-trace`, `-photo`, `-geom`, `-text`, `-sim`, `-job`), as
  libraries, in a debug build, for `wasm32-unknown-unknown`, on Linux.
  Not the command line, the fixture generator or `emberline-fonts`: a web
  target would use none of them, and they reach for the computer's files.
  Not tests, which read files and clocks a browser does not have.
- **What it does not check.** It runs nothing in a browser, and it does
  not compare bytes. The engine job's golden files hold the bytes natively;
  the spike found the browser's equal to them, and checking that in CI
  would need the spike's page or a WebAssembly runner, which were not
  asked for. A change that builds but behaves differently in a browser
  (one that relies on threads, the clock or files at run time) would not
  be caught here.
- **When it runs.** A change to an engine crate or to anything shared
  (decision 14's "shared": the manifests, the build settings and the
  workflow). Two of the shared files are not manifests, `rust-toolchain.toml`
  and the workflow itself, but either can break this build: a new
  toolchain can drop or change the target, and a change to the job has to
  run the job to be checked. A change to the test data, the command line,
  the fixture generator, the app or the documents runs nothing here.
- **One list.** The crates are named once, on the `WASM=` line of
  `.github/scripts/changed-areas.sh`. The job builds them from that line
  (`--wasm-packages`), and then checks cargo's own report of what it
  compiled (`--wasm-built`): a workspace crate the engine comes to depend
  on, built but not on the line, fails the job and names the line to add
  it to, as the app's test does for the app's rule. The script's
  self-test checks both, and that every crate on the line exists.
- **Cost.** One Linux job, and only for engine changes. The target is
  added in the job, not in `rust-toolchain.toml`, so no one else downloads
  it. No dependency was added.
