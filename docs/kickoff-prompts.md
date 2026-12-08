# Emberline — kickoff prompts for Claude Code

Run every session on Fable at max effort (`/effort max`, set per session), or
xhigh if max is not offered. Quality matters more than speed on this project.
If six sessions at max use the allowance too quickly, drop the app UI and text
sessions to xhigh first. Start Phase 0 alone and merge it before opening the
Phase 1 sessions. The six Phase 1 sessions can then run at the same time, each
in its own worktree.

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
After Phase 0 is merged:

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

## Phase 1 — shared preamble (paste at the top of each workstream prompt)

```
Read docs/brief.md and CLAUDE.md fully first. You own exactly one workstream.
Touch only your own crate, its tests and testdata/ fixtures you add. If you
need a change to ember-core, stop and describe it instead of making it.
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
inversion from the material's burn result. Prove it with the dither property
tests and the performance budget in section 7. Expose everything through
emberline-cli photo.
```

### Workstream 3 — geometry (branch: ws-geom)

```
Build ember-geom per section 4.4: flat placement and margin checks, cylinder
wrap math, tapered-tumbler compensation for chuck and roller modes, focus
error reporting, the fit check (with rotary stack heights as inputs, since
they are not yet measured), and the rotary mode advisor using the RA2 Pro
ranges in section 2. Derive the taper math in docs/geometry.md with worked
examples, then test against those examples and the warp round-trip test.
Expose everything through emberline-cli geom.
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
Aurora theme, dark and light. Keep all logic out of the UI; define the
command interface you need in docs/app-commands.md so integration can wire
it to the real engine.
```

---

## Phase 2 — integration (after the six pull requests are merged)

```
Read docs/brief.md, CLAUDE.md, PLAN.md and docs/app-commands.md. Build
ember-export per section 4.7, replace every mocked command in the app with
the real engine, add end-to-end golden jobs (one per source type per material
family), and produce a Windows installer. Then write docs/first-burn.md: the
exact steps for Phase 3 on the real laser, starting with the 100 mm square
calibration import.
```
