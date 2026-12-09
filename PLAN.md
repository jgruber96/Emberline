# Emberline — plan

What is done, what is next, and how to test it. Keep this current (brief
section 9). The specification is [`docs/brief.md`](docs/brief.md); the rules
are in [`CLAUDE.md`](CLAUDE.md).

**Status:** Phase 0 is built and awaiting the owner's review of the shared
types. Phase 1 must not start until it is merged.

---

## Phase 0 — foundation

Branch `phase-0`.

### Done

- [x] Rust workspace with the eight crates of brief section 6, plus
      `ember-fixtures` for test support. The toolchain is pinned.
- [x] `ember-core`: units and the machine grid, the machine profile seeded
      from brief section 2, materials with their burn result, settings with
      their origin, the tone curve and the sRGB crossing to linear light, the
      job, raster and vector containers, the JSON document form, and the
      shared error type. Every public item is documented.
- [x] `emberline-cli`: shared options, exit statuses, six stubbed engine
      subcommands, and three working ones over the shared types (`profile`,
      `materials`, `job`).
- [x] Fixture generator: 23 synthetic test images in `testdata/fixtures`
      (shapes, ramps, text, photographed paper), each with its ground truth,
      and a test that the committed files are what the generator makes.
- [x] CI: format, lint, tests and documentation on Windows and Linux, for the
      engine and for the app; a smoke test of the running app on Windows.
- [x] App shell in `app/`: Tauri 2, React and TypeScript, in the Aurora look,
      dark and light. It launches, shows an empty shell and reads the engine's
      version through a command. It makes no network calls, and five things
      stand in the way of one being made by mistake (decision 17).
- [x] `CLAUDE.md`, this file, `docs/decisions.md`, `docs/shared-types.md`,
      `docs/aurora-theme.md`, and `docs/xtool-facts.md`, where every fact
      about xTool's software that the code relies on is recorded with its
      source.

### How to test it

```
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo fixtures --check
cargo run -p emberline-cli -- profile show
cargo run -p emberline-cli -- job example

cd app
npm ci
npm run build
npm test
cargo clippy -p emberline-app --all-targets -- -D warnings
cargo test -p emberline-app
npm run smoke          # Windows: builds and starts the real app
npm run tauri dev      # to look at it
```

### Testing checklist

| Feature | Proved by |
|---|---|
| Sizes snap to the machine grid in one place | `ember-core` `units::tests` |
| The default profile is brief section 2, value for value | `machine::tests::default_profile_matches_the_brief` |
| An unconfirmed spot is treated as its longer axis both ways | `machine::tests::unconfirmed_spot_is_treated_as_the_longer_axis_both_ways` |
| The open riser takes the setup out of Class 1 | `machine::tests::the_open_riser_takes_the_setup_out_of_class_1` |
| Material families and burn results match brief section 3 | `material::tests::families_match_the_brief` |
| Light-burning materials invert, dark-burning ones do not | `material::tests` |
| Settings are optional, carry their origin, and a published one names its source | `settings::tests` |
| The tone curve inverts its own response, flat stretches included | `tone::tests` |
| The sRGB crossing is exact at the ends, keeps every code through a round trip, and uses no platform maths | `color::tests` |
| A job is checked against the machine, every problem listed | `job::tests` |
| A job's module must be of a kind that marks its material | `job::tests::the_module_must_be_of_a_kind_that_marks_the_material` |
| Profile and job JSON shapes are stable | `json_shape_is_stable` in `machine`, `job`, `material`, `settings`, `object` |
| The wrong kind of file, or a newer one, is refused plainly | `json::tests` |
| A file whose contents do not read is invalid input, and says where | `json::tests::contents_that_do_not_read_are_invalid_and_located`, `a_value_out_of_range_is_invalid_and_located`; `emberline-cli` `tests/job.rs` |
| An unknown key is refused everywhere, inside tagged enumerations too | `machine::tests::unknown_fields_are_rejected`, `object::tests::unknown_shapes_and_fields_are_rejected`, `settings::tests::a_source_on_any_other_origin_is_refused` |
| Numbers come back from JSON bit for bit | `json::tests::numbers_round_trip_exactly` |
| Path bounds, area and flattening are exact or within tolerance | `vector::tests` |
| Artwork outside its page, or with a layer name used twice, is refused | `vector::tests::artwork_outside_its_page_is_refused`, `layer_names_must_be_unique` |
| A raster is never empty and `BurnRaster` means laser on | `raster::tests` |
| The fixture generator is repeatable and its rasterizer is exact | `ember-fixtures` unit tests |
| The committed fixtures are what the generator makes, on both systems | `ember-fixtures` `tests/committed.rs` |
| The command line's help, options and exit statuses | `emberline-cli` `tests/cli.rs` |
| `profile`, `materials` and `job` work end to end | `emberline-cli` `tests/profile.rs`, `materials.rs`, `job.rs` |
| Each engine subcommand is a stub that exits 3 | `emberline-cli` `tests/trace.rs` and its five siblings |
| The theme is dark and light only, with Aurora's values | `app/tests/tokens.test.ts`, `theme.test.ts` |
| No colour is written out in a stylesheet, the icon or a string of the interface's code, other than in the theme file; the system's colours only in high-contrast mode | `app/tests/tokens.test.ts`, "colours outside the theme file" |
| The shell renders, and shows the engine's version | `app/tests/app.test.tsx` |
| The page cancels a navigation that would leave the app, and no other | `app/tests/stay.test.ts` |
| The app allows no remote origin and has one name | `app/src-tauri/src/lib.rs` tests |
| The configuration the tests read is the only one there is | `lib.rs` `the_configuration_is_one_file` |
| No capability file grants more than core defaults and window handling | `lib.rs` `capabilities_grant_core_defaults_and_window_handling_only` |
| The window may load the app's pages only; the dev server under `tauri dev` alone | `lib.rs` `the_window_stays_on_the_app` |
| The Windows web view is started with a proxy that leads nowhere, and with nothing else that wry would not give it | `lib.rs` `the_web_view_is_given_a_proxy_that_leads_nowhere` |
| The smoke test's build is the app, but for its identifier and a debugging port that no other build can have | `lib.rs` `the_smoke_tests_configuration_changes_the_identifier_only`, `the_debugging_port_is_never_on_by_default`; a release build with the feature does not compile |
| The real app launches, looks right and asks for nothing outside itself | `app/tests/smoke/launch.mjs`, "The window" to "The network" |
| In the real app the page refuses a script's or a link's attempt to leave before anything is begun, and no second window opens | `launch.mjs`, "No way out", first four checks |
| A navigation the page cannot stop is refused by the app, and a server on the same machine hears nothing of any attempt | `launch.mjs`, "No way out", last two checks |
| The app's own close button ends it | `launch.mjs`, "Closing" |

### Stubs and placeholders

Everything that is deliberately unfinished. Nothing else is.

| What | Where | Replaced by |
|---|---|---|
| `trace` subcommand exits 3 | `crates/emberline-cli/src/commands/trace.rs`, `tests/trace.rs` | workstream 1 |
| `photo` subcommand exits 3 | `.../commands/photo.rs`, `tests/photo.rs` | workstream 2 |
| `geom` subcommand exits 3 | `.../commands/geom.rs`, `tests/geom.rs` | workstream 3 |
| `text` subcommand exits 3 | `.../commands/text.rs`, `tests/text.rs` | workstream 4 |
| `sim` subcommand exits 3 | `.../commands/sim.rs`, `tests/sim.rs` | workstream 5 |
| `export` subcommand exits 3 | `.../commands/export.rs`, `tests/export.rs` | Phase 2 |
| Six empty engine crates | `crates/ember-{trace,photo,geom,text,sim,export}` | Phase 1 and 2 |
| The app is an empty shell | `app/src/App.tsx` | workstream 6 |
| The theme control sits in the title bar | `app/src/components/TitleBar.tsx` | workstream 6 moves it to Settings |
| The app icon is a placeholder | `app/src/assets/icon.svg`, `app/src-tauri/icons/` | the owner's choice |
| No performance-budget tests yet | CI step "Performance budgets" runs none | workstream 2 |
| No golden files yet | `testdata/golden/` does not exist | Phase 1 and 2 |
| No JSON migration yet | `ember_core::json::from_json` refuses older versions | the first format change |
| No do-not-laser list (brief section 5) | nowhere yet | whoever the owner names (question 6 below) |
| Line intervals are not limited to what xTool's software accepts | `LineInterval` takes any spacing | the answer to question 10 below |
| The app's network behaviour is measured on Windows only | no smoke test on macOS or Linux | the macOS build (Phase 4) |
| A web view whose own process has ended is not started again; the window stays empty | nothing handles it (decision 17) | Phase 2, with the installer |

### For the owner to decide before Phase 1

Details and reasons are in `docs/decisions.md`, section 16 and as noted.

1. **Review the shared types** in `docs/shared-types.md`, in particular the
   ones beyond the brief's list: rasters, vectors, the tone curve, the sRGB
   crossing, settings with their origin (decision 3).
2. **`serde` and `serde_json`** are in use and are outside the brief's four
   plumbing categories (decision 15).
3. **`libm`** for trigonometry and powers that give the same result on every
   platform (decision 10). Workstreams 3 and 4 need an answer; 2 and 5 likely
   do.
4. **The tone chain**: luminance, mark and burn are in linear light, a tone
   curve is a material's measured response, and dot gain is that curve's gain
   at 50% (decision 6). Workstreams 2 and 5 both build on these.
5. **Four material families or six?** (16.1)
6. **Who owns the do-not-laser list?** (16.2)
7. **Who reads image files?** (16.3)
8. **How do Phase 1 workstreams write files before `ember-export` exists?**
   (16.4)
9. **Who warps a photo for a tapered tumbler?** Geometry's warp and the photo
   pipeline's one resample have to be a single step. Proposed: geometry
   describes the warp as a function, and the photo resample takes it (16.8).
   Workstreams 2 and 3 need the answer.
10. **Must the line interval be a whole number of lines per cm, and how high
    may it go?** Not known for xTool's software. If fractions are refused,
    the intervals that match either module's spot (0.06 and 0.03 mm) would
    make it resample the image (16.9, `docs/xtool-facts.md`). Workstreams 2
    and 5 offer intervals.
11. **Two guards against network calls go beyond the brief** (decision 17):
    the page cancels any navigation that would leave the app, and on Windows
    the web view is started with a proxy that leads nowhere. Both came from
    measuring the running app, which showed that on Windows a navigation's
    request has gone out by the time the app's guard refuses the page, and
    that WebView2 calls a server of its own. Say if you would rather not
    have either.
12. **RivaTuner on the development PC can take the web view down**
    (decision 17): when the app refuses a navigation that comes from outside
    the page, the web view's process sometimes ends there, about one first
    refusal in twenty, with an access violation inside RivaTuner's hook
    library (`RTSSHooks64.dll`, installed with MSI Afterburner). It is not a
    fault of the app, Tauri or WebView2. The page's own guard keeps the app
    clear of it in normal use, and the smoke test says so and tries again
    when it meets it. Whether to exclude the app in RivaTuner is yours to
    decide; nothing on the PC was changed.

The brief's own open questions (section 10) stand: the riser's real clearance
at each base plate position, the rotary stack heights, whether Studio splits
a multi-colour SVG into layers, the final name, and where the logbook lives.

---

## Phase 1 — six parallel workstreams

Each runs in its own worktree on its own branch and touches only what
`CLAUDE.md` lists under "Working in parallel". Each keeps its own section
here: what is done, what is next, how to test it, and its lines of the testing
checklist.

### Workstream 1 — trace (`ws-trace`, `ember-trace`)

Done when outline and centreline tracing pass the round-trip suite.

Starts from: `shapes/*`, `text/*` and `paper/*` fixtures with their exact
artwork (`ember_fixtures::catalog::build`), and the reference rasterizer
(`ember_fixtures::render::rasterize`) for the round trip.

- Not started.

### Workstream 2 — photo (`ws-photo`, `ember-photo`)

Done when every dither method passes the property tests and the machine-grid
resample is exact.

Starts from: `ramps/*` fixtures with their flat patches,
`ember_fixtures::ramps::synthetic_photo` at any size for the 45-megapixel
budget, `LineInterval::grid_size`, `BurnResult::mark_for_luminance`,
`ToneCurve::burn_for`, and `BurnRaster` as the output.

- Not started.

### Workstream 3 — geometry (`ws-geom`, `ember-geom`)

Done when cylinder, taper and fit checks pass hand-computed cases.

Starts from: `ObjectShape`, `MachineProfile` (working area, riser, rotary
ranges), `shapes/checkerboard` for warps. Derive the taper maths in
`docs/geometry.md` first.

- Not started.

### Workstream 4 — text (`ws-text`, `ember-text`)

Done when straight, arced and batch names export as valid path-only SVG.

Starts from: `VectorArt`, `Contour::quad_to` for font curves. Choose and
bundle SIL OFL fonts and record each licence.

- Not started.

### Workstream 5 — preview and calibration (`ws-sim`, `ember-sim`)

Done when the preview renders both burn types, the cards generate, and
reading a ramp back yields a tone curve.

Starts from: `BurnRaster`, `VectorArt`, `Material::burn_result`,
`LaserModule::effective_spot`, `ToneCurve`, and the document wrapper in
`ember_core::json` for the logbook. First record in `docs/` what Studio's own
material test covers.

- Not started.

### Workstream 6 — app UI (`ws-app`, `app`)

Done when all screens are navigable against mocked engine commands.

Starts from: the shell in `app/`, the tokens in `app/src/styles/theme.css`
(dark and light only; no accent presets), the command pattern in
`app/src/lib/engine.ts`, and the way `app/tests/app.test.tsx` mocks commands.
Define the commands needed in `docs/app-commands.md`.

- Not started.

---

## Phase 2 — integration

After the six pull requests are merged: build `ember-export`, replace every
mocked command with the real engine, add end-to-end golden jobs, produce a
Windows installer, and write `docs/first-burn.md`.

Carried forward from Phase 0:

- Widen nothing in the app's permissions, content security policy or web
  view arguments without the tests in `app/src-tauri/src/lib.rs` being
  changed on purpose. When Tauri is upgraded, compare `browser_arguments`
  there with wry's defaults (decision 17).
- Ship third-party notices with the installer: the bundled fonts are under
  the SIL Open Font License, which asks that its text travel with them, and
  the Rust and npm dependencies are MIT or Apache-2.0.
- Add the measured clearances and rotary stack heights to the machine profile
  once ember-geom has settled what must be measured (decision 7).

## Phase 3 — the real-world loop (needs the laser)

Calibration import in Studio, burn the cards, read them back, one real job
per material family, and fix what the real world disagrees with.

## Phase 4 — later

macOS build and signing, automatic subject isolation, direct Studio project
output if the format proves safe to write, more machine profiles.

With the macOS build: a smoke test there, and the measurements of decision 17
(does the web view send a navigation's request before asking the app, and
does it make calls of its own?), with whatever they call for.
