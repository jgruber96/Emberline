# Emberline — plan

What is done, what is next, and how to test it. Keep this current (brief
section 9). The specification is [`docs/brief.md`](docs/brief.md); the rules
are in [`CLAUDE.md`](CLAUDE.md).

**Status:** Phase 0 and Phase 0.5 are built. Phase 0.5 awaits the owner's
review of what it changed in the shared types (`docs/shared-types.md`, "What
Phase 0.5 changed"). Phase 1 must not start until it is merged.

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
      `materials`, `job`). (Phase 0.5 has since built `export` and added
      `import`.)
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
| Each engine subcommand that is not built yet is a stub that exits 3 | `emberline-cli` `tests/trace.rs`, `photo.rs`, `geom.rs`, `text.rs`, `sim.rs` |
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

### The questions Phase 0 raised

All twelve were answered by the owner on 2026-12-08. The answers are in
`docs/decisions.md`, decision 16 and the decisions it points to, and Phase
0.5 acted on them.

---

## Phase 0.5 — shared plumbing

Branch `phase-0-5`. The pieces no Phase 1 workstream owns, built before the
shared code is frozen.

### Done

- [x] **The owner's answers recorded**: decision 16 lists them, and decisions
      3, 6, 10, 15 and 17 each carry the one that concerns them.
- [x] **Reading image files**: a new crate, `ember-import`. PNG and JPEG
      into an `ember_core::raster::Picture`: 8-bit and 16-bit, grey, colour
      and alpha, the orientation tag applied, a plain error for anything it
      cannot read. Embedded colour profiles are reported and not converted.
      A 45-megapixel JPEG opens within 4 seconds and 2.1 times its opened
      size in memory (decision 18).
- [x] **Writing files**: the two writers of `ember-export`, brought forward
      from Phase 2 with their contract tests. SVG from `VectorArt` and PNG
      from `BurnRaster`, a plain PNG writer for previews, and readers that
      take both files back. The job sheet stays in Phase 2 (decision 19).
- [x] **The do-not-laser list**: `ember_core::safety`, fifteen kinds of
      material with their sources, a lookup by name, and
      `docs/do-not-laser.md` (decision 22).
- [x] **The warp**: `ember_core::warp::Warp`, with `Identity` for a flat job
      (decision 21).
- [x] **Offered line intervals**: whole numbers of lines per cm from 10 to
      300, offered and checked the same way by every crate, and enforced in
      `Job::validate` (decision 20).
- [x] **The command line reads and writes files in one place**,
      `crates/emberline-cli/src/io.rs`. New on it: `import`, `export check`
      and `export calibration`; `materials check` and `materials
      do-not-laser`; `job example --output`; a do-not-laser warning in `job
      check` (decision 23).
- [x] **`libm`** is in the workspace, and `cargo clippy` refuses the standard
      library's trigonometry and powers in its favour (decision 10).
- [x] **CI cost**: a job runs only for a change that can affect it, and a
      skipped job cannot keep a pull request from merging (decision 14).
- [x] **Test support**: `ember-fixtures` makes JPEG files (baseline and
      progressive, every chroma layout, with orientation tags and colour
      profiles) and has a counting allocator for memory budgets.
- [x] **Documents**: `docs/shared-types.md`, `docs/xtool-facts.md` (what was
      found in xTool's documentation, and what it leaves open), every
      crate's README, `CLAUDE.md`, and the "Starts from" lines below.

### How to test it

Everything under Phase 0, and:

```
cargo test --release --lib --bins --tests -- --ignored    # the reader's budget
bash .github/scripts/changed-areas.sh --self-test         # the CI rules against their examples

cargo run -p emberline-cli -- import testdata/fixtures/ramps/photo.png
cargo run -p emberline-cli -- export calibration -o out/calibration
cargo run -p emberline-cli -- export check out/calibration/layers-filled.svg
cargo run -p emberline-cli -- export check out/calibration/square-100mm.png
cargo run -p emberline-cli -- materials check "white vinyl sticker"
cargo run -p emberline-cli -- materials do-not-laser
```

### Testing checklist

| Feature | Proved by |
|---|---|
| An interval that counts as offered is the offered one bit for bit, however it was reached, so the grid is the same in every crate | `units::tests::an_interval_that_counts_as_offered_is_the_offered_one_exactly`, `the_tolerance_is_a_part_in_a_thousand_million` |
| A do-not-laser name matches however it is written (P.V.C., plurals, one word or two, accents), and EVA foam is not vinyl | `safety::tests::a_name_matches_however_it_is_written`, `eva_foam_is_not_vinyl` |
| A file far too short for the picture it claims is refused before memory is taken; files damaged at random are read or refused and never crash | `ember-import` `tests::a_file_far_too_short_for_what_it_claims_is_refused`, `damaged_files_are_read_or_refused_and_never_crash` |
| A hostile SVG (nested tags, a great many attributes or layers) is refused quickly; an attribute that changes the drawing is refused | `ember-export` `svg::tests::a_hostile_file_is_refused_and_quickly`, `an_attribute_that_changes_the_drawing_is_refused`; `xml::tests::nesting_and_attributes_have_limits`, `what_the_specification_forbids_is_refused` |
| Saves at the same moment do not trip over each other | `ember-export` `tests::saves_at_the_same_moment_do_not_trip_over_each_other` |
| The profile in use, like every input, is never written over; a failure part of the way names what was written | `emberline-cli` `tests/cli.rs`, `the_profile_in_use_is_never_written_over`; `tests/export.rs`, `a_failure_part_of_the_way_names_what_was_written`; `io::tests` |
| Under `--json` a usage error is JSON; a name in a file cannot send the terminal an escape sequence | `tests/cli.rs`, `with_json_a_usage_error_is_json_too`; `tests/job.rs`, `control_characters_in_a_job_file_do_not_reach_the_terminal` |
| Only whole lines per cm from 10 to 300 are offered; any other interval is named with the nearest that is | `ember-core` `units::tests`, `offered_intervals_are_whole_lines_per_cm_from_10_to_300` to `the_refusal_says_what_is_offered_and_what_is_nearest` |
| A job with an interval that is not offered is refused, layer by layer | `job::tests::a_line_interval_must_be_one_that_is_offered` |
| A module's starting interval is always an offered one | `machine::tests::the_spot_matched_interval_is_always_one_that_is_offered` |
| A picture of any of the eight layouts gives its luminance in linear light, its alpha, the two over a background, and an 8-bit copy | `raster::tests`, `a_picture_describes_its_layout` to `a_raster_becomes_the_picture_of_its_layout` |
| 16-bit values cross to linear light exactly as 8-bit ones do | `color::tests::sixteen_bits_agree_exactly_with_eight`, `sixteen_bits_agree_with_the_standard_curve` |
| A warp's two directions undo each other, the identity changes nothing, and a warp can be passed by reference, boxed or as an object | `warp::tests` |
| Artwork survives the four decimals of a file at the edge of its page | `vector::tests::artwork_outside_its_page_is_refused` |
| PVC and vinyl head the do-not-laser list; names match as whole words; nothing built in is on it | `safety::tests` |
| Every entry of the list rests on two publishers, and the document cites every source and names every entry | `safety::tests::every_entry_rests_on_at_least_two_sources_and_every_source_is_used`, `the_document_cites_every_source_and_names_every_entry` |
| Every PNG layout is read exactly: palette, low bit depths, transparency, 16 bits, interlacing | `ember-import` `tests`, `every_png_layout_comes_back_exactly` to `an_interlaced_png_is_read` |
| JPEGs of every kind are read: grey and colour, every chroma layout, progressive, restart markers, odd sizes | `tests::jpegs_of_every_kind_are_read`, `a_jpeg_at_full_quality_is_nearly_exact`, `sizes_that_are_not_whole_blocks_are_read_whole` |
| The orientation tag is applied, all eight values, in both formats and every layout | `orient::tests`; `tests::a_png_orientation_tag_is_applied`, `a_jpeg_orientation_tag_is_applied`, `an_orientation_tag_turns_every_layout` |
| A decoded JPEG is the same bytes on every platform | `tests::a_decoded_jpeg_is_the_same_bytes_everywhere` (pinned fingerprints, checked on Windows and Linux) |
| A damaged or truncated file, another kind of file, a rare kind of JPEG and an enormous claimed size are each refused plainly | `tests::a_damaged_png_is_refused_plainly`, `a_jpeg_cut_short_is_refused`, `a_file_that_is_neither_is_named_for_what_it_is`, `a_jpeg_of_a_kind_that_is_not_read_is_refused_before_it_is_decoded`, `a_png_that_claims_an_enormous_size_is_refused_before_it_is_opened` |
| A colour profile is judged by its primaries and curve, not its name, and only another space is worth a warning | `color::tests`, `exif::tests`; `tests::what_a_png_says_of_its_colour_is_reported`, `what_a_jpeg_says_of_its_colour_is_reported` |
| A 45-megapixel JPEG opens within 4 s and 2.1 times its size | `ember-import` `tests/budget.rs`: `perf_a_45_megapixel_jpeg_opens_within_its_budget` (release build), and the memory rule at a small size in every run |
| The counting allocator counts what it should | `ember-fixtures` `tests/alloc.rs` |
| Every SVG parses, declares millimetres, contains only paths and has the stated size | `ember-export` `tests/contract.rs`, first test; `svg::tests` |
| An SVG read back is the artwork that was written, to four decimals | `tests/contract.rs`, second test; `svg::tests::what_is_written_reads_back_as_the_same_artwork` |
| One colour per layer, taken in order; a ninth layer is refused | `svg::tests::layers_take_the_colours_in_order` |
| Every PNG has the stated pixel size and resolution; dithered is 1-bit and black means laser on | `tests/contract.rs`, third test; `png::tests` |
| Every offered interval is recorded exactly in a PNG, and any other pitch is refused, not rounded | `png::tests::every_offered_interval_is_recorded_exactly`, `a_pitch_that_is_not_whole_pixels_per_metre_is_refused` |
| The XML reader refuses what is not well formed, and what it does not handle | `xml::tests` |
| A file is saved whole or not at all | `ember-export` `tests::a_file_is_saved_whole_and_nothing_else_is_left_behind`, `a_failure_names_the_path_and_leaves_nothing` |
| The calibration artwork is the stated size, with a swatch for every layer colour | `calibration::tests` |
| The fixtures' JPEG encoder writes what the standard says | `ember-fixtures` `jpeg::tests`; read back by `ember-import`'s tests |
| `import` describes a file, turns a photo upright, notes another colour space | `emberline-cli` `tests/import.rs` |
| `export calibration` writes four files that pass `export check`; bad arguments write nothing | `tests/export.rs` |
| `materials check` warns for a name on the list and does not clear one that is not | `tests/materials.rs` |
| `job check` warns of a material not to laser | `tests/job.rs`, `a_job_on_a_material_not_to_laser_is_checked_with_a_warning` |
| A result is never written over its input; each written file is reported in one line, or as JSON | `emberline-cli` `io::tests`; `tests/import.rs`, `the_output_may_not_be_the_input` |
| The fixture crate's lints are the workspace's but for the one `unsafe` it allows | `ember-fixtures` `tests/lints.rs` |
| The CI rules give the expected jobs for every example | `.github/scripts/changed-areas.sh --self-test`, run first in every CI run |
| The app's CI rule names every crate the app is built from | `app/src-tauri/src/lib.rs`, `the_ci_rules_name_every_crate_the_app_is_built_from` |

### For the owner

Nothing here blocks Phase 1. Decisions are in `docs/decisions.md`.

1. **Review what changed in the shared types**: `docs/shared-types.md`, "What
   Phase 0.5 changed".
2. **Five minutes in xTool Studio would settle most of what its
   documentation leaves open.** `emberline-cli export calibration -o
   <folder>` writes four files and says what to look for in each;
   `docs/xtool-facts.md`, "Open", lists the questions, among them the brief's
   open questions 3, 6 and 7. Trying 166.67 and 333 in the lines-per-cm
   field is what would lift the rule of whole numbers from 10 to 300.
3. **Choices made in Phase 0.5 that are yours to overrule:**
   - Colour profiles are reported, not converted; every file is read as
     sRGB (decision 18).
   - A damaged JPEG is refused, not opened as far as it goes (decision 18).
   - `ember-export` also reads its own two files back, which the brief did
     not list for it (decision 19).
   - The values of the eight layer colours are Emberline's own, because
     xTool publishes none (decision 19).
   - The do-not-laser list warns and never blocks a job (decision 22).
4. **iPhone photos.** An iPhone saves HEIC unless it is set to "Most
   Compatible", and Phase 0.5 was asked for PNG and JPEG. A HEIC file is
   refused by name, with advice to save it as JPEG. Reading it would need a
   decoder of a kind the brief's plumbing rule would have to allow.
5. **Rotary modes.** `Job::validate` accepts any mode the machine has for a
   cylinder or a tumbler, sphere and ring included. It was left alone,
   since the answer was that `ObjectShape` stays as it is; say if a job
   should be refused for naming one in version 1.
6. **If a status check is ever made a condition of merging, require "CI
   result" and no other** (decision 14).
7. The brief's list of crates (section 6) does not show `ember-import`.

---

## Stubs and placeholders

Everything that is deliberately unfinished, in the whole repository. Nothing
else is.

| What | Where | Replaced by |
|---|---|---|
| `trace` subcommand exits 3 | `crates/emberline-cli/src/commands/trace.rs`, `tests/trace.rs` | workstream 1 |
| `photo` subcommand exits 3 | `.../commands/photo.rs`, `tests/photo.rs` | workstream 2 |
| `geom` subcommand exits 3 | `.../commands/geom.rs`, `tests/geom.rs` | workstream 3 |
| `text` subcommand exits 3 | `.../commands/text.rs`, `tests/text.rs` | workstream 4 |
| `sim` subcommand exits 3 | `.../commands/sim.rs`, `tests/sim.rs` | workstream 5 |
| Five empty engine crates | `crates/ember-{trace,photo,geom,text,sim}` | Phase 1 |
| No job sheet, and no export of a whole job in one step | `ember-export`; `emberline-cli export` checks files and writes calibration files only | Phase 2 |
| The app icon is a placeholder | `app/src/assets/icon.svg`, `app/src-tauri/icons/` | the owner's choice |
| The app shows the do-not-laser warning and the colour-profile note from the stand-in engine's answers, not yet the engine's | `app/src/mock` | Phase 2 (wiring) |
| One performance budget so far, the reader's | `crates/ember-import/tests/budget.rs` | workstream 2 adds the dither's |
| No golden files yet | `testdata/golden/` does not exist | Phase 1 and 2 |
| No JSON migration yet | `ember_core::json::from_json` refuses older versions | the first format change |
| Colour profiles are reported, not converted | `ember-import` (decision 18) | only if real jobs come out wrong for it |
| Not all damage to a JPEG is told: flipped bits often still decode, and a file cut short and given an end marker reads as whole with its lower part blank | `ember-import` (decision 18); the format has no checksums | the preview, where the picture is seen; a check inside the decoder if it ever proves needed |
| Artwork between 0.9 and 1 thousandth of a millimetre outside its page is valid and can still be refused by the SVG writer, once rounded | `ember_export::svg::write` | nothing planned: such artwork is already off its page |
| Pictures are always read at full size | `ember-import` has no reduced-size read for a quick preview | Phase 2, when the app is wired to the engine |
| Only PNG and JPEG are read; HEIC and the rest are refused by name | `ember-import` | the owner's decision ("For the owner", 4) |
| Line intervals are limited to whole lines per cm from 10 to 300 | `LineInterval::OFFERED_LINES_PER_CM` (decision 20) | the owner's trial in Studio |
| What xTool's documentation leaves open about Studio's import is assumed, not known | `docs/xtool-facts.md`, "Open" | the owner's trial with the calibration files, or Phase 3 |
| The app's CI rule names `ember-core` only | `.github/scripts/changed-areas.sh`, the `APP=` line | Phase 2 widens it when the app is wired to the engine; a test fails until it does |
| The app's network behaviour is measured on Windows only | no smoke test on macOS or Linux | the macOS build (Phase 4) |
| A web view whose own process has ended is not started again; the window stays empty | nothing handles it (decision 17) | Phase 2, with the installer |

---

## Phase 1 — six parallel workstreams

Each runs in its own worktree on its own branch and touches only what
`CLAUDE.md` lists under "Working in parallel". Each keeps its own section
here: what is done, what is next, how to test it, and its lines of the testing
checklist.

**What every workstream has since Phase 0.5** (`docs/shared-types.md` is the
map):

- Files are read and written through `crates/emberline-cli/src/io.rs` and
  nowhere else: `read_picture`, `read_art`, `read_burn`, `read_document`;
  `write_art`, `write_burn`, `write_picture`, `write_document`; `report`
  and `keep_apart`. The `import` and `export` subcommands are worked
  examples. An engine crate takes and returns `ember-core`'s types and never
  touches a file.
- In tests, `ember_export::svg::inspect` and `png::inspect` hold a file to
  the export contract, and `ember_import::decode` reads one from memory.
- Line intervals come from `LineInterval::offered` or `all_offered`: whole
  lines per cm from 10 to 300 and nothing else.
- `libm` for trigonometry, powers, exponentials and logarithms: add
  `libm = { workspace = true }` to your crate. `cargo clippy` refuses the
  standard library's.
- `ember-fixtures` also makes JPEG files (`jpeg::encode`) and measures
  memory (`alloc::Counting`).
- CI runs the engine jobs for a change under `crates/` or `testdata/`, and
  the app jobs for a change under `app/`; "CI result" is the check that
  says a pull request passed.

### Workstream 1 — trace (`ws-trace`, `ember-trace`)

Done when outline and centreline tracing pass the round-trip suite.

Starts from: a `Picture` from `io::read_picture` (a PNG or a JPEG, already
upright), with `Picture::luminance`, `alpha` and `luminance_over` for
pictures on a transparent or non-white background; `shapes/*`, `text/*` and
`paper/*` fixtures with their exact artwork
(`ember_fixtures::catalog::build`), and the reference rasterizer
(`ember_fixtures::render::rasterize`) for the round trip;
`ember_fixtures::jpeg::encode` to give any fixture JPEG artifacts at a chosen
quality; `LaserModule::effective_spot` for the minimum feature; and
`io::write_art` for the SVG, which holds at most eight layers.

- Not started.

### Workstream 2 — photo (`ws-photo`, `ember-photo`)

Done when every dither method passes the property tests and the machine-grid
resample is exact.

Starts from: a `Picture` from `io::read_picture`, 8-bit or 16-bit, with
`Picture::luminance` as the crossing to linear light; `ember_core::warp::Warp`
for the one resample (take any warp; `Identity` for a flat job; the raster
has `interval.grid_size(warp.output_size())` pixels, and each is sampled at
`warp.design_point` of its centre); `LineInterval::offered` and
`all_offered` for the intervals to offer; `ramps/*` fixtures with their flat
patches, `ember_fixtures::ramps::synthetic_photo` at any size for the
45-megapixel budget and `ember_fixtures::alloc::Counting` if it has a memory
budget (`crates/ember-import/tests/budget.rs` shows how);
`BurnResult::mark_for_luminance`, `ToneCurve::burn_for`, and `BurnRaster` as
the output; `io::write_burn` for the PNG and `io::write_picture` for
previews; `libm` for halftone angles.

- Not started.

### Workstream 3 — geometry (`ws-geom`, `ember-geom`)

Done when cylinder, taper and fit checks pass hand-computed cases.

Starts from: `ObjectShape`, `MachineProfile` (working area, riser, rotary
ranges); `ember_core::warp::Warp` to implement for every correction, with
`Identity` as the pattern and `libm` for the maths; `shapes/checkerboard`
for warps; `io::read_art` and `io::write_art` for warping vector artwork;
and `docs/xtool-facts.md`, "The rotary on the S1", for what xTool documents
about the rotary's axes and what is only inferred. Spheres and rings are not
in version 1: the advisor may name those modes, and no geometry is built for
them. Derive the taper maths in `docs/geometry.md` first.

- Not started.

### Workstream 4 — text (`ws-text`, `ember-text`)

Done when straight, arced and batch names export as valid path-only SVG.

Starts from: `VectorArt`, `Contour::quad_to` for font curves; `libm` for
text on arcs and circles; `io::write_art` for the SVG (paths only, at most
eight layers) and `ember_export::svg::inspect` to hold "valid path-only SVG"
in tests. Font file parsing is plumbing and may use a third-party crate;
ask first, as for any dependency. Choose and bundle SIL OFL fonts and record
each licence.

- Not started.

### Workstream 5 — preview and calibration (`ws-sim`, `ember-sim`)

Done when the preview renders both burn types, the cards generate, and
reading a ramp back yields a tone curve.

Starts from: `io::read_burn` and `io::read_art`, so that the preview is
rendered from the actual output file; `io::read_picture` for a photographed
card and `io::write_picture` for a preview; `BurnRaster`, `VectorArt`,
`Material::burn_result`, `LaserModule::effective_spot`, `ToneCurve`;
`LineInterval::all_offered` for the line-interval card;
`ember_export::calibration` as an example of card artwork made from the
shared types; and the document wrapper in `ember_core::json` for the
logbook. First record in `docs/` what Studio's own material test covers;
`docs/xtool-facts.md` has what is known of its bitmap modes.

- Not started.

### Workstream 6 — app UI (`ws-app`, `app`)

Done when all screens are navigable against mocked engine commands.

Starts from: the shell in `app/`, the tokens in `app/src/styles/theme.css`
(dark and light only; no accent presets), the command pattern in
`app/src/lib/engine.ts`, and the way `app/tests/app.test.tsx` mocks commands.
What the engine will hand the interface is already settled where Phase 0.5
built it, and `emberline-cli --json` prints each as it will arrive: what a
picture file said of itself (`import`), the do-not-laser entries a material's
name matches (`materials check`), the checks of a job (`job check`) and what
was written (`export calibration`). The interface has to show a
do-not-laser warning wherever a material is named, a note when a picture is
not sRGB, and line intervals as whole lines per cm from 10 to 300. Define
the commands needed in `docs/app-commands.md`.

**Done when is met:** every screen is built and navigable against the
stand-in engine (`app/src/mock`). Phase 2 replaces the stand-in with the
engine; the stubs it leaves are listed below.

- [x] **The command interface**: `docs/app-commands.md` describes every
      command the interface asks of the engine, `app/src/lib/engine.ts` has
      a typed function for each, and `app/src/lib/engine-types.ts` the
      values that cross. A test holds the document and the code together.
- [x] **A stand-in engine** (`app/src/mock`) that answers every command but
      `app_info` until Phase 2, reached from `engine.ts` alone. Its copies
      of the machine profile, the materials, the do-not-laser list and the
      lists of choices are data files that tests in the app crate hold to
      `ember-core`; its do-not-laser check is held to the engine's answers
      for 26 names. It writes no files and ships no power or speed.
- [x] **The window, Settings and the first-run checklist.** A sidebar for
      the job, the workshop and the setup; the screens addressed after the
      `#`, so that the page never goes anywhere; the shared controls. Settings
      edits every figure of the machine profile (the engine checks it as it
      is typed and says what is wrong by field), keeps what has been measured
      for the fit check and the limits to warn at, and holds the theme, which
      has left the title bar. A first run opens on the checklist: safety with
      the open riser, one calibration import with what to look for in each
      file, what is unconfirmed about the machine, and the logbook's folder.
- [x] **The first two steps of a job.** What it starts from (the reader's
      facts about a picture, its colour-profile note, its refusal in its own
      words); then the material, with the do-not-laser warning wherever one
      is named, the laser module, and the object: flat on the bed, or a
      cylinder or tapered tumbler, with the engine's wrap, handle, taper, focus
      and fit figures and the turnable 3D view.
- [x] **Adjust**: the photo workspace, the trace workspace for clip art and
      drawings, and the text workspace, each beside a picture the engine
      draws to order for the part in view at the size shown (zoom, move,
      and dot for dot at the layer's line interval). Photo: turn,
      straighten, crop and the subject brush drawn on the original, tone,
      the tone-curve correction, dither or greyscale, halftone screens, and
      inversion by the material. Trace: the page's corners (found or placed
      and dragged), clean-up, filled shapes, centre lines or grey levels,
      and the check of what the laser can hold, marked on the picture.
      Text: a line, a monogram or a batch of names (typed or from a file,
      looked at one by one or as a sheet), fonts bundled and installed,
      spacing and the arc. Under each, every layer's line interval, its
      size on the machine grid, its colour in the SVG, and power, speed and
      passes, with where each came from and nothing suggested.
- [x] **Preview**, with the side-by-side comparison, and **Export**. The
      preview shows the predicted burn or what goes to the laser, the burn on
      a round object in 3D, and two dither methods or two line intervals
      side by side at the same place and size, either of which can be kept;
      it says once that it is a model, not a promise, and sums up the job,
      its layers and its warnings. Export lists what stands in the way with
      the way to each step; otherwise it asks for a folder (the last one
      first), says which files it will write and which are there already,
      writes over nothing unasked, can be stopped, and then lists what it
      wrote and what to do next in the control software.
- [x] **Calibration**: the cards, and reading a ramp back. The engine's
      cards, each drawn to order once a material is chosen (it labels the
      card), for a module and at the interval that matches its spot or
      another offered one; written a file for each operation, with nothing
      written over unasked; the grey ramp read back from a photo of it or
      from two steps picked by eye, into a tone curve drawn against the
      straight line and a dot gain, and kept in the logbook entry for the
      material, module and operation (new, or updated keeping its power,
      speed and notes). Which cards Studio's own material test makes
      unnecessary is still open in `docs/xtool-facts.md`; the screen shows
      the cards the engine offers.
- [x] **The logbook.** Entries by material, each with its settings, tone
      curve and dot gain, notes and a photo of the result; written and
      changed in an editor that puts the engine's problems beside each
      field and lets a setting stay empty; deleted only when confirmed; its
      folder shown, with the way to change it in Settings. A job on a
      material in it starts from its entry.

How to test what is committed: `npm run build` and `npm test` in `app/`,
`cargo test -p emberline-app`, and `npm run smoke` on Windows. To walk the
screens, `npm run tauri dev` (or `npm run dev` for the interface alone in a
browser): the stand-in answers with sample files, and opens a dialog of its
own where the system's would be.

| Feature | Proved by |
|---|---|
| Every command the interface calls is answered by the stand-in or by the Rust side, and is described in the document | `app/tests/engine.test.ts`, `commands.test.ts` |
| The stand-in is reached from `engine.ts` alone | `engine.test.ts`, "the stand-in" |
| A command that takes a while is given a task and a progress channel, and is told to stop when called off | `engine.test.ts`, "a command the Rust side answers" |
| Line intervals are offered as whole lines per cm from 10 to 300, and any other is refused with the nearest | `stand-in.test.ts`, "what can be chosen", "a job in the making" |
| The do-not-laser check answers as the engine does; a match warns and stops nothing | `stand-in.test.ts`, "the do-not-laser list", "a job in the making" |
| A picture that is not sRGB is noted when opened and in the job | `stand-in.test.ts`, "opening a picture", "a job in the making" |
| The stand-in's data is `ember-core`'s own | `app/src-tauri/src/lib.rs`, the four `the_stand_ins_*` tests |
| The window goes where the sidebar says, opens on the checklist the first time, says it shows sample data, and says why it could not start | `app/tests/app.test.tsx`, "the window" |
| The theme is in Settings, offers System, Light and Dark, and tells the native window | `app.test.tsx`, "the theme, in Settings" |
| Every figure of the machine profile can be edited; the engine's problem shows beside its field and stops the save; going back to the built-in profile is asked first | `app.test.tsx`, "the machine profile, in Settings" |
| What is measured for the fit check is kept as it is typed; no focus limit is assumed; a refused value stays on screen with the engine's reason | `app.test.tsx`, "keeps what was measured as it is typed" |
| A number field never sends half a number, and shows a value changed from outside it | `app.test.tsx`, "puts the engine's problem beside the field"; `job.test.tsx`, "asks for a cylinder's measurement" |
| A picture is opened and described; a picture that is not sRGB is noted; a refused file is refused in the reader's words | `app/tests/job.test.tsx`, "the source" |
| The material and the object go with the owner to another kind of source; a new job puts everything away | `job.test.tsx`, "the source" |
| A material on the do-not-laser list is warned of wherever it is named, with its sources, and nothing is stopped; one that matches nothing is not called cleared | `job.test.tsx`, "the material" |
| No power or speed is suggested; the logbook's are used where it has them | `job.test.tsx`, "the material" |
| The engine chooses a module that marks the material, or says why the owner's does not | `job.test.tsx`, "the laser module" |
| Flat placement, size by either side, cylinder and taper figures, wrap and handle warnings, the advisor, and the fit check that waits for measurements, all from the engine | `job.test.tsx`, "the object" |
| The first-run checklist: Class 1 or not, the calibration files written and not written over unasked, what to do when an import is not so, the logbook's folder | `app/tests/checklist.test.tsx` |
| The picture is asked for the part in view, at the size shown; zooming asks for less of it, and the wheel zooms about the pointer without scrolling the page; dot for dot is one laser line to a pixel; a picture that could not be drawn says why and leaves no picture of something else | `app/tests/adjust.test.tsx`, "the picture, drawn to order" |
| Photo: every adjustment reaches the engine; turns, the crop and the brush drawn on the original; dither methods by group and halftone settings; inversion by the material, or as told | `adjust.test.tsx`, "the photo workspace" |
| A layer offers the offered intervals only, shows its size on the machine grid, starts empty with no suggestion, says where each value came from, and puts the engine's problem beside the field | `adjust.test.tsx`, "the layer settings" |
| Trace: grey levels make a layer each; the check of what the laser can hold marks what is too thin, goes stale when the job changes, and waits for a material; a drawing's corners are found, placed, dragged or dropped | `adjust.test.tsx`, "the trace workspace" |
| Text: asks for text, takes a monogram of two or three letters, a batch from a file shown one by one or as a sheet, refuses a file that is not a list in the engine's words, and lists bundled fonts first | `adjust.test.tsx`, "the text workspace" |
| The preview: the model notice shown until read, the burn or the output, two dither methods or two intervals side by side with one view, the one chosen kept, the object in 3D, the summary, a batch name by name | `app/tests/preview.test.tsx`, "the burn preview" |
| The export: what stands in the way with the way there, the files it will write, nothing written over unasked, the last folder first, stopping it, its failure in the engine's words, and what to do next | `preview.test.tsx`, "the export" |
| Calibration: the cards listed, drawn once a material is chosen, for a module and an interval; written a file for each operation, asking before writing over; a ramp read by eye or from a photo (which is let go of), the engine's problems beside the steps, and the curve kept in the logbook | `app/tests/calibration.test.tsx` |
| The logbook: its folder and the way to fill it while empty; a new entry listed by material; the engine's problems by field, with the editor kept open; empty settings allowed; no line interval for a score; an entry changed in place; deleted only when confirmed; a photo added, taken away, or refused in the engine's words; a job's settings taken from it | `app/tests/logbook.test.tsx` |
| In the real app, a first run opens on the checklist and the theme is chosen in Settings | `app/tests/smoke/launch.mjs`, "The window" and "The look" |
| In the real app, a photo job goes from Adjust to Export: the picture drawn to order loads under the content security policy, two dither methods show side by side, and the export plan is listed | `launch.mjs`, "A job" |
| In the real app, a calibration card is drawn for the material chosen, and the logbook opens an entry to write | `launch.mjs`, "The workshop" |

Stubs, all to be replaced in Phase 2 unless said otherwise:

| What | Where |
|---|---|
| Every command but `app_info` is answered by the stand-in, with sample pictures, simple geometry and no files written | `app/src/mock` |
| The system's file dialogs are not opened; Phase 2 must first decide what opens them (a dependency and a permission) | `docs/app-commands.md`, "For Phase 2"; `app/src/mock/SampleDialog.tsx` stands in for them |

---

## Phase 2 — integration

After the six pull requests are merged: finish `ember-export` (the job sheet,
and exporting a whole job in one step; the SVG and PNG writers exist), replace
every mocked command with the real engine, add end-to-end golden jobs (one
per source type for each of the five material families version 1 requires),
produce a Windows installer, and write `docs/first-burn.md`.

Carried forward from Phase 0.5:

- When the app comes to depend on more of the engine than `ember-core`, add
  those crates to the `APP=` line of `.github/scripts/changed-areas.sh`; a
  test in the app crate fails until they are there (decision 14).
- The app must show the do-not-laser warning and the colour-profile note
  that the command line shows (decisions 22 and 18).
- A reduced-size read for a quick preview of a large photo belongs in
  `ember-import` (decision 18).
- What the owner finds with the calibration files goes into
  `docs/xtool-facts.md`, and `docs/first-burn.md` starts from it.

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
