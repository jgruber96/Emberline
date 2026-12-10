# Emberline — kickoff prompts for Claude Code

Run every session on Fable at max effort (`/effort max`, set per session), or
xhigh if max is not offered. Quality matters more than speed on this project.
If six sessions at max use the allowance too quickly, drop the app UI and text
sessions to xhigh first.

The order is Phase 0, then Phase 0.5, then Phase 1. Phase 0 and Phase 0.5 each
run alone and are merged before the next step starts. The six Phase 1 sessions
then run at the same time, each in its own worktree.

---

## Running everything on the home PC, steered remotely

The sessions run on the home Windows PC and are steered from another machine.
There are two ways to start them; the folders and prompts are the same for both.

- **From Claude Code on another machine that is connected to the home PC**:
  open a session on each folder below. Skip the `claude --remote-control`
  lines; they are only for the second way.
- **On the home PC itself** (for example over remote desktop): run the
  `claude --remote-control` lines below, then follow the sessions from
  claude.ai/code or the Claude app.

Before fanning out, check with Phase 0 that a session keeps working when the
steering machine disconnects or sleeps. If it does not, keep that machine
awake and connected, or use the second way.

**One-time setup on the home PC (PowerShell)**

```
git clone https://github.com/jgruber96/Emberline.git D:\Claude\Emberline
powercfg /change standby-timeout-ac 0
```

The second line stops the PC from going to sleep while plugged in, which would
cut every session off.

**Phase 0**

```
cd D:\Claude\Emberline
claude --remote-control "Emberline phase 0"
```

**Phase 1: one folder per session**

Six sessions in the same folder would overwrite each other's files, so each
workstream gets its own working copy (a git worktree) on its own branch.
After Phase 0.5 is merged:

```
cd D:\Claude\Emberline
git pull
git worktree add ..\Emberline-trace -b ws-trace
git worktree add ..\Emberline-photo -b ws-photo
git worktree add ..\Emberline-geom  -b ws-geom
git worktree add ..\Emberline-text  -b ws-text
git worktree add ..\Emberline-sim   -b ws-sim
git worktree add ..\Emberline-app   -b ws-app
```

Then start one session per folder, each in its own terminal window:

```
cd D:\Claude\Emberline-trace
claude --remote-control "Emberline trace"
```

Repeat for photo, geom, text, sim and app. The branch already exists in each
folder, so the session should work on it as-is and not create another.

**Cleaning up afterwards**

Once a workstream's pull request is merged:

```
cd D:\Claude\Emberline
git worktree remove ..\Emberline-trace
```

---

## Phase 0 — foundation (run first, alone)

```
Read docs/brief.md fully before doing anything.

Quality matters more than speed here. Think the design through before
writing code. Run the full test suite before every commit. Never weaken or
skip a test to make it pass. Leave no stubs or TODOs without listing them in
PLAN.md. Before opening the pull request, review your own diff as a strict
reviewer would and fix what you find.

First check this machine has what the project needs (Rust toolchain, Node,
the Visual Studio C++ build tools and WebView2 for Tauri on Windows). Tell me
what is missing and how to install it before going further.

Build Phase 0 from section 8:
1. A Rust workspace with the crates listed in section 6. Only ember-core and
   emberline-cli need real content; the others are empty crates with a README
   stating their scope.
2. ember-core: units (mm, pixels, line interval), MachineProfile (seeded with
   the default profile in section 2), Material (with burn result light/dark),
   Job, and a shared error type. Document every public type.
3. emberline-cli skeleton with subcommands stubbed for trace, photo, geom, text,
   sim, export.
4. A fixture generator that produces the synthetic test images described in
   section 7 into testdata/.
5. CI on GitHub Actions: format, lint, tests, on Windows and Linux.
6. A Tauri 2 + React + TypeScript app in app/ that launches and shows an empty
   shell in the Aurora theme. Take the theme tokens from the public
   jgruber96/marklet repo; do not invent colours.
7. CLAUDE.md capturing the working rules in section 9, and PLAN.md.

Work on a branch named phase-0 and open a pull request. Stop there and
summarize the shared types so I can review them before other sessions start.
```

---

## Phase 0.5 — shared plumbing (run alone, after Phase 0 is merged)

Phase 0 found pieces that belong to no workstream and decisions the six
sessions need before they start. This session builds those pieces and records
the owner's answers, because the shared code is frozen once Phase 1 begins.

```
Read docs/brief.md, CLAUDE.md, PLAN.md, docs/shared-types.md and
docs/decisions.md fully before doing anything.

Quality matters more than speed here. Think the design through before
writing code. Run the full test suite before every commit. Never weaken or
skip a test to make it pass. Leave no stubs or TODOs without listing them in
PLAN.md. Before opening the pull request, review your own diff as a strict
reviewer would and fix what you find.

This is Phase 0.5: the shared pieces that no Phase 1 workstream owns. Work on
a branch named phase-0-5 from the latest main and open a pull request.

The owner has answered the questions Phase 0 raised. Record each answer in
docs/decisions.md and take the question out of PLAN.md:

- The shared types beyond the brief's list: approved.
- serde and serde_json: approved.
- libm: approved for any engine code whose results must be the same on every
  platform. Add it to the workspace.
- The tone chain as defined (linear light; a tone curve is a measured
  response; dot gain is its gain at 50%): approved.
- Material families: keep six in the data. Version 1 must have finished
  end-to-end jobs for powder coat, wood, slate/stone/glass, leather and
  acrylic. Bare and anodized metal and plastics on the infrared module are
  supported by the data but are not required for version 1.
- Warping a photo for a tapered tumbler: the proposal in decision 16.8 is
  approved, with the function's shape pinned in ember-core (item 4 below).
- Line intervals: offer only whole numbers of lines per cm, from 10 to 300,
  until the owner has tried other values in xTool Studio. LineInterval keeps
  accepting any spacing; add what is needed in ember-core so every crate
  offers and checks intervals the same way, and update docs/xtool-facts.md.
- The two extra guards against network calls: keep both.
- RivaTuner on the development PC: leave as it is.
- Spheres and rings: not in version 1. ObjectShape stays as it is.

Then build:

1. Reading image files. A new crate that reads PNG and JPEG into ember-core
   rasters: 8-bit and 16-bit, grey, colour and alpha, with the photo's
   orientation tag applied, and a plain error for anything it cannot read.
   A 45-megapixel JPEG must load within a stated time and memory budget.
   Say what is done about embedded colour profiles and record the decision.
   Decoding crates are plumbing under brief section 6; choose pure-Rust,
   MIT or Apache ones and list them in decision 15.
2. Writing files. Bring forward from Phase 2 the two writers of ember-export
   and their contract tests (brief sections 4.7 and 7): SVG from VectorArt
   (millimetres on the root, a matching viewBox, paths only, one colour per
   layer) and PNG from BurnRaster (1-bit for dithered, black means laser on,
   exact pixel size, resolution written into the file). Also a plain PNG
   writer for preview images. The job sheet stays in Phase 2.
3. The do-not-laser list (brief section 5), in ember-core beside Material:
   the data, a lookup that matches the common names of a material, tests, and
   the sources cited in docs/.
4. The warp. A shared type in ember-core for a function from a point of the
   engraved result to the point of the design that lands there, both in
   millimetres, with the identity for a flat job. Geometry will implement it;
   the photo resample and vector artwork will take it.
5. The command line. One shared way for every subcommand to read its inputs
   and write its outputs through items 1 and 2, so no workstream writes a
   reader or writer of its own. Say so in CLAUDE.md under "Working in
   parallel".
6. CI cost. The repository is private and Windows runners cost more. Make the
   app jobs run only when the app, ember-core, the workspace manifests or the
   workflow change, and the engine jobs only when the crates, test data,
   manifests or workflow change. A skipped job must not leave a pull request
   unable to merge; explain the approach in decision 14.
7. Update docs/shared-types.md, each crate's README and the "Starts from"
   lines in PLAN.md so the six workstreams see what they now have.

Stop at the pull request and summarize what changed in the shared types, so I
can review it before the six workstreams start.
```

---

## Phase 1 — shared preamble (paste at the top of each workstream prompt)

```
Read docs/brief.md, CLAUDE.md, PLAN.md, docs/shared-types.md and
docs/decisions.md fully first. You own exactly one workstream. Touch only
what CLAUDE.md lists under "Working in parallel". If you need a change to
ember-core or to any other shared crate, stop and describe it instead of
making it. Read and write files only through the shared reader and writers;
do not write your own. Offer line intervals only as CLAUDE.md and
docs/xtool-facts.md allow.
Work on the named branch, commit often, keep PLAN.md updated for your
workstream, and open a pull request when the "done when" condition in
section 8 is met. Write the algorithms yourself; see the rule in section 6.
Quality matters more than speed here. Think the design through before
writing code. Run the full test suite before every commit. Never weaken or
skip a test to make it pass. Leave no stubs or TODOs without listing them in
PLAN.md. Before opening the pull request, review your own diff as a strict
reviewer would and fix what you find.
Keep going until the test suite for your crate passes, then look for
weaknesses: add harder fixtures, tighten tolerances, and improve until you
run out of meaningful gains.
```

### Workstream 1 — trace (branch: ws-trace)

```
Build ember-trace per section 4.1: background flattening, perspective
correction, thresholding and speck cleanup, outline tracing to smooth Bezier
paths, centerline tracing, multi-tone layers, and the minimum-feature check.
Prove it with the trace round-trip tests in section 7. Expose everything
through emberline-cli trace.
```

### Workstream 2 — photo (branch: ws-photo)

```
Build ember-photo per section 4.2: linear-light tone pipeline, sharpening
sized to output resolution, exact resampling to the machine grid, every
dither method listed, dot-gain compensation, grayscale output, and automatic
inversion from the material's burn result. The one resample takes the shared
warp from ember-core (the identity for a flat job), so a tapered tumbler is
corrected in the same step and nothing is resampled twice. Prove it with the
dither property tests and the performance budget in section 7. Expose
everything through emberline-cli photo.
```

### Workstream 3 — geometry (branch: ws-geom)

```
Build ember-geom per section 4.4: flat placement and margin checks, cylinder
wrap math, tapered-tumbler compensation for chuck and roller modes, focus
error reporting, the fit check (with rotary stack heights as inputs, since
they are not yet measured), and the rotary mode advisor using the RA2 Pro
ranges in section 2. Express every correction as the shared warp from
ember-core, so the photo resample and vector artwork can both apply it.
Derive the taper math in docs/geometry.md with worked examples, then test
against those examples and the warp round-trip test. Spheres and rings are
not in version 1: the advisor may name those modes, but no geometry is built
for them. Expose everything through emberline-cli geom.
```

### Workstream 4 — text (branch: ws-text)

```
Build ember-text per section 4.3: font loading, glyph outlines to paths,
straight, arced and circular layout, spacing, monograms, and batch names
from a list with auto-fit to a target width. Choose and bundle a small set
of SIL OFL fonts and record each licence in the repo. Output must be
path-only. Expose everything through emberline-cli text.
```

### Workstream 5 — preview and calibration (branch: ws-sim)

```
Build ember-sim per sections 4.5 and 4.6: the burn preview renderer for
light-burning and dark-burning materials using real spot size and overlap,
the comparison view data, the four calibration cards, grey-ramp read-back
that produces a tone curve and dot-gain value, and the logbook file format
(JSON plus images). First check xTool's current documentation for what
Studio's built-in material test covers and record the finding in docs/ so
the cards do not duplicate it. Expose everything through emberline-cli sim.
```

### Workstream 6 — app UI (branch: ws-app)

```
Build the app UI in app/ against mocked engine commands: the job flow
(choose source, choose material and object, adjust, preview, export), the
four source-type workspaces, the object geometry panel with a turnable 3D
tumbler view, the calibration and logbook screens, Settings with the
editable machine profile, and the first-run checklist from section 4.7.
Aurora theme, dark and light only, with no accent presets. Keep all logic out
of the UI; define the
command interface you need in docs/app-commands.md so integration can wire
it to the real engine.
```

---

## Phase 2 — integration (after the six pull requests are merged)

```
Read docs/brief.md, CLAUDE.md, PLAN.md, docs/decisions.md and
docs/app-commands.md. Finish ember-export per section 4.7 (the SVG and PNG
writers exist from Phase 0.5; the job sheet does not), replace every mocked
command in the app with the real engine, add end-to-end golden jobs (one per
source type for each material family that version 1 requires), and produce a
Windows installer. Then write docs/first-burn.md: the
exact steps for Phase 3 on the real laser, starting with the 100 mm square
calibration import.

The owner accepts all six choices listed under "For the owner" in
workstream 2 of PLAN.md. Record that in docs/decisions.md and remove them
from the open list.
```
