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

Image files are not in linear light: their 8-bit values follow the sRGB curve.
`ember_core::color` is the one crossing between the two (`srgb_to_linear`,
`linear_to_srgb`, and `luminance` with the BT.709 weights), shared because
the photo pipeline, the preview and the card read-back must all cross the
same way, and written without the platform's `powf` so that they cross the
same way on every system (decision 10).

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
- `ember-core` has one such need, the power of 2.4 in the sRGB curve, and
  meets it the same way: `color` builds its tables from multiplication,
  division and a fixed number of Newton steps.
- **Needs the owner's answer:** the engine will need trigonometry and powers
  (taper maths, text on arcs, halftone angles, gamma). The clean way is the
  `libm` crate, a pure-Rust maths library that gives the same result on every
  platform. It is outside the brief's plumbing categories, so it needs a yes.
  Until then: lookup tables, integer arithmetic, or a hand-written function
  as in `ember_fixtures::math`.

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
  Dark as overrides. See [`aurora-theme.md`](aurora-theme.md).
- **No plugins.** The shell needs none yet; the theme choice is kept in the
  web view's own storage.
- **The window is made in code**, not in `tauri.conf.json`, so its title
  comes from `APP_NAME`. On Windows it has no native frame and the interface
  draws the title bar, as Marklet does; on macOS the title bar is
  see-through.
- **No network.** See decision 17.
- The dev server uses port 1430, so it can run beside Marklet's on 1420.
- The identifier is `us.darkstardev.emberline`, after Marklet's.
- The icon is a placeholder drawn from the Aurora glow colours.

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
both jobs.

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
8. **Who warps a photo for a tapered tumbler?** Section 4.4 has geometry
   pre-scale each row of the design; section 4.2 makes the resample to the
   machine grid the one resample there is, and a dithered image cannot be
   resampled at all. For a photo the two have to be one step: the warp must
   happen inside the photo pipeline's resample, before the dither. Neither
   crate may depend on the other. Proposed, and needing no shared type:
   `ember-geom` describes a warp as a function from a point of the engraved
   result to the point of the design that lands there (both in millimetres);
   `ember-photo`'s resample takes any such function, the identity for a flat
   job; the command line and the app pass one to the other. Workstreams 2 and
   3 both need to know before they start.
9. **Must the line interval be a whole number of lines per cm?**
   `LineInterval` accepts any spacing. xTool's software states the setting in
   lines per cm, and its documentation does not say whether fractions are
   accepted (`xtool-facts.md`). If they are not, an interval that is not a
   whole number of them could not be entered exactly, and the software would
   resample the image, which is what section 4.2 exists to prevent. Both
   modules raise the question. The blue module's spot is 0.08 by 0.06 mm, and
   0.06 mm is 166.67 lines per cm. The infrared module's is 0.03 mm, which is
   333.33, and that is also above 300, the largest value in xTool's own
   examples. A PNG records its resolution in whole pixels per metre, which is
   exact for a whole number of lines per cm and for neither of those. Until
   this is sourced or tried on the machine, the safe choices are whole
   numbers of lines per cm; the blue module's default, 0.08 mm, is 125.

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
   shell, updater or other plugin.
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

- The smoke test checks, in the built app, that the page refuses a script's
  and a link's attempt before anything is begun; that no second window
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
- A web view that has ended is not started again. The window stays empty
  until the app is restarted, and nothing yet tells the user so.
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

**For the owner:** numbers 2 and 5 go beyond what the brief asks of Phase 0.
Number 5 is `browser_arguments` and the lines in `run` that use it, with one
unit test and the smoke test's check that the server hears nothing. Number 2
is `stay.ts`, its call in `main.tsx` and its tests. As for RivaTuner on this
PC: it has profiles per program, and one that tells it to leave the app and
`msedgewebview2.exe` alone should take them out of what it hooks. That has
not been tried, nothing on the PC has been changed, and nothing has been
reported to anyone; all three are yours to decide.
