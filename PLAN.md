# Emberline — plan

What is done, what is next, and how to test it. Keep this current (brief
section 9). The specification is [`docs/brief.md`](docs/brief.md); the rules
are in [`CLAUDE.md`](CLAUDE.md).

**Status:** Phases 0, 0.5, 1 and 2 are built and merged, and so are the
theme picker (issue #12) and welding overlapping outlines (issue #15), whose
sections follow Phase 2's. Five stubs the owner approved on 2026-12-11 are
being built on the branch `owner-requests` ("The owner's requests of
2026-12-11", below). Subject isolation for photos (brief 4.2) is built on
the branch `subject-isolation` ("Subject isolation", below). Next is
Phase 3, at the laser ([`docs/first-burn.md`](docs/first-burn.md)). A
Studio project file (`.xcs`) was approved on 2026-12-11 and waits for the
owner's sample files ("A Studio project file", below).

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
| Each engine subcommand that was not built yet was a stub that exited 3 | replaced in Phase 1 by the real subcommands and their tests |
| The theme was dark and light only, with Aurora's values | replaced by the theme picker (issue #12), whose rows are in its section below |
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
2. ~~**Five minutes in xTool Studio would settle most of what its
   documentation leaves open.**~~ Done on 2026-12-10, in two checks: sizes,
   layers, fills and holes on the canvas all come through as written, and
   Studio takes whole lines per cm up to 300, so that rule stays
   (`docs/xtool-facts.md`, "Checked on the owner's Studio"; the brief's
   open questions 3, 6 and 7 are answered). What is left needs a burn:
   `docs/first-burn.md`.
3. **Choices made in Phase 0.5 that are yours to overrule:**
   - Colour profiles are reported, not converted; every file is read as
     sRGB (decision 18).
   - A damaged JPEG is refused, not opened as far as it goes (decision 18).
   - `ember-export` also reads its own two files back, which the brief did
     not list for it (decision 19).
   - The values of the eight layer colours are Emberline's own, because
     xTool publishes none (decision 19).
   - The do-not-laser list warns and never blocks a job (decision 22).
4. **iPhone photos** are read since 2026-12-11, with the decoder you chose,
   `heic-rs` (decision 33). Two things are yours: try a few of your own
   iPhone photos (the tests can only use files the fixtures write, which
   store their pictures uncompressed); and `heic-rs` says it grants no
   patent licence for HEVC, which decision 33 sets out for you to weigh.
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
| ~~Overlapping outlines are not welded~~ | done: `svg::write` welds every filled layer (issue #15, decision 28) | |
| ~~The app icon is a placeholder~~ | done: each theme has an icon the owner chose (`app/src/assets/icon-ember.svg`, `icon-aurora.svg`; decision 27) | |
| No JSON migration yet | `ember_core::json::from_json` refuses older versions | the first format change |
| Colour profiles are reported, not converted | `ember-import` (decision 18) | only if real jobs come out wrong for it |
| Not all damage to a JPEG is told: flipped bits often still decode, and a file cut short and given an end marker reads as whole with its lower part blank | `ember-import` (decision 18); the format has no checksums | the preview, where the picture is seen; a check inside the decoder if it ever proves needed |
| Artwork between 0.9 and 1 thousandth of a millimetre outside its page is valid and can still be refused by the SVG writer, once rounded | `ember_export::svg::write` | nothing planned: such artwork is already off its page |
| Pictures are always read at full size | `ember-import` has no reduced-size read; the app keeps the picture open and draws each preview to order from it (`ember_job::render`) | a reduced read, if opening the owner's largest photos proves slow |
| ~~The fonts installed on the computer are not offered; only those bundled with the engine are~~ | done: the system's font folders are searched without a dependency, and the installed fonts are offered after the bundled ones (decision 32) | |
| Fonts installed outside the system's font folders are not found, such as those some design software keeps in its own folder and registers with Windows | `emberline-fonts`; `EMBERLINE_FONT_FOLDERS` names other folders | asking Windows what is registered, if the owner misses such a font |
| ~~A photo of a burned grey ramp must be cropped to the card's outer corners before it is read back~~ | done: the card is found by its corner squares, and the person can drag its corners before it is read (decision 31) | |
| ~~A picture dropped on the window is not opened~~ | done: the Rust side hears the drop and the page opens it with `source_open` (decision 30) | |
| ~~Only PNG and JPEG are read; HEIC and the rest are refused by name~~ | done: HEIC is read with `heic-rs` (decision 33); AVIF, WebP and the rest are still refused by name | |
| HEIC is tested only on files the fixtures write, whose pictures are stored uncompressed (HEVC's PCM mode); the decoding a camera's file needs is tested by `heic-rs`'s own suite | `ember-import`, `ember-fixtures` (decision 33) | the owner's own iPhone photos, by hand ("For the owner", 4) |
| ~~Line intervals are limited to whole lines per cm from 10 to 300~~ | no longer a stand-in: Studio itself takes whole numbers up to 300 (decision 20, tried 2026-12-10) | |
| What is left of Studio's behaviour that its documentation leaves open is assumed, not known: whether "Passthrough" engraves pixel for pixel, whether a hole stays unburned in a fill, and how a greyscale picture is engraved | `docs/xtool-facts.md`, "Open" | the first burn, Phase 3 (`docs/first-burn.md`) |
| The app's network behaviour is measured on Windows only | no smoke test on macOS or Linux | the macOS build (Phase 4) |
| ~~A web view whose own process has ended is not started again; the window stays empty~~ | done: the app makes its window again or loads its page again, and says so (decision 29) | |
| A web view that ends four times within a minute is not tried again: the app says so in a message box and closes; that box has not been seen | `webview::give_up` (decision 29) | nothing planned: the rule is unit-tested, and the cause would be outside the app |
| With no box, a photo's subject is found only where it stands out from a plain background. In front of a crowded background, or one of its own colour, the guess finds part of it, takes some background with it, or finds nothing | `ember_photo::subject` (decision 35); the app and the command line say when the box was a guess and when nothing was found | a box round the subject and the brush, which are what they are for; a learned model only if the owner asks for one |
| Subject isolation is scored on drawn scenes only; it has not been tried on a real photograph | `ember_fixtures::subject`; no photograph may be kept in the repository | the owner's own photos, by hand ("Subject isolation", "For the owner") |
| A search for a photo's subject cannot be stopped once begun, and reports no progress | `subject_find`; it takes about a quarter of a second for a 12-megapixel photo | nothing planned |
| The box round a subject is drawn again to change it; it has no handles to drag | `PhotoWorkspace.tsx` | handles like the page corners', if drawing it again proves a nuisance |
| The installer is not signed, so SmartScreen warns on its first run | `npm run installer` (decision 26) | a code-signing certificate, the owner's to obtain |
| The installer's refusal when the WebView2 runtime is missing has not been seen | `app/src-tauri/windows/hooks.nsh` | a run on a PC without the runtime, if one turns up |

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

Starts from: a `Picture` from `io::read_picture` (a PNG, a JPEG or a HEIC,
already upright), with `Picture::luminance`, `alpha` and `luminance_over`
for pictures on a transparent or non-white background; `shapes/*`, `text/*` and
`paper/*` fixtures with their exact artwork
(`ember_fixtures::catalog::build`), and the reference rasterizer
(`ember_fixtures::render::rasterize`) for the round trip;
`ember_fixtures::jpeg::encode` to give any fixture JPEG artifacts at a chosen
quality; `LaserModule::effective_spot` for the minimum feature; and
`io::write_art` for the SVG, which holds at most eight layers.

#### Checklist

- [x] Threshold and cleanup: a picture as one plane of light with its ink
      side (`source`); automatic (Otsu), given and adaptive (Sauvola)
      thresholds (`threshold`); ink and paper with the edge known to a
      fraction of a pixel (`field`); specks removed and pinholes filled
      (`region`).
- [x] Outline trace (`outline::trace_outline`): outlines followed at
      sub-pixel precision (`contour`), then the fewest lines and cubic
      Béziers within a tolerance, corners kept sharp (`fit`). Passes the
      round-trip suite on the `shapes` fixtures.
- [x] Centreline trace (`centreline::trace_centreline`): thinning, strokes
      and meeting places, each stroke moved to the middle of its ink, then
      the same fitting. Passes the round-trip suite on the `text` fixtures
      and `paper/drawing-even`.
- [x] `emberline-cli trace`: outline and centreline from the command line,
      in place of the stub, with the threshold preview as a PNG.
- [x] The crate's README and this section brought up to date: what is
      built, what is not, how to test it, and the testing checklist.
- [x] Own review of the whole diff, then the pull request. The review found
      one defect, fixed with a test: a centreline curve near the edge of the
      page had its handles pulled onto the page, which bent it
      (`outline::onto_page` is now shared by both tracers).

#### Second pass (`ws-trace-2`): the rest of brief section 4.1

The first pass stopped at its "done when", on the owner's instruction; this
one builds what it left, in the owner's order.

- [x] Flattening of uneven lighting, and background removal
      (`flatten::flatten`): the background's tone is read off each tile of
      the picture and divided out in linear light, so the paper comes out
      white; the grain is measured and blurred down to what the contrast can
      bear. `paper/drawing-shadow` and `paper/pencil-faint` now trace with
      the automatic threshold and nothing set by hand. `emberline-cli trace
      --flatten`, and `--prepared FILE` for the picture as it was traced.
- [x] Perspective correction (`page`): `straighten` redraws the page
      square from four corners, in linear light; `find_page` is the first
      guess at them, to a tenth of a pixel on `paper/drawing-perspective`;
      `page_size` and `trimmed` choose the size and clear the margin.
      `emberline-cli trace --straighten auto` or `--straighten
      x,y,x,y,x,y,x,y`; with both `--width-mm` and `--height-mm` the page
      is redrawn in that shape.
- [x] The minimum-feature check and its thicken step (`feature`):
      `check_features` finds strokes and gaps narrower than the minimum
      feature and says where; `thicken` widens strokes, gaps or both and
      checks again. `emberline-cli trace` runs the check on every outline
      trace that has `--min-feature-mm` or `--module`, with `--highlight
      FILE` for the marked picture and `--thicken strokes|gaps|both`.
- [x] Multi-tone trace (`tones::trace_tones`): 2 to 4 grey levels as
      separate filled layers, `Tone 1` the strongest, that do not overlap;
      soft edges between tones leave no rings. `emberline-cli trace --mode
      tones --tones N`.
- [x] A performance budget for a drawing at camera resolution
      (`tests/budget.rs`): a 12-megapixel photograph of the drawing, in
      shadow, is made ready within 5 s and traced within 10 s, as
      centrelines and as outlines (measured: 0.25 s, 0.4 s, 0.5 s). No
      speed work was needed to meet it.

#### No loops at sharp corners

The fitter could leave a small loop at a sharp corner, or a hook where a
curve ran past its corner and came back. Studio fills by the even-odd rule,
so each loop was cut out of the artwork as a speck (the weld of issue #15
hid them in the golden drawings as islands).

- [x] A traced contour never crosses itself, and no outline or hole of a
      filled layer crosses another (`fit`, `crossing`, `outline`). Every
      fitted curve is checked to stay within the tolerance of the points,
      not just the points within the tolerance of it; none may leave or
      reach a corner turned back against its side. A path that still
      crosses itself is mended a stretch at a time with straight lines
      through its points. The golden drawing SVGs changed: there are no
      overlaps left to weld, so they keep their fitted curves.
- [x] A corner of an outline lies on the ink, or no further from it than
      the tolerance and what a picture loses of a point that sharp
      (`fit::corner_at`). A pen stroke that ended in a round tip a few
      pixels wide used to end in a spike over a millimetre long, where the
      lines of its nearly parallel sides crossed; the rounding and the
      fading of a lost point were also counted twice. The golden drawing SVGs changed
      again: the spikes at their stroke ends are gone.
- [x] Review of the pull request, fixed: no outline wraps a neighbour's speck
      and no hole is left outside its outline, as well as none crossing
      (`outline::apart`); a contour that passes through another exactly at
      a corner of its own is told from one that touches it
      (`crossing::crossing_each_other`); the contours are compared through
      a grid of cells, not sorted along `x` only, which grew with the
      square of their number on a page standing on end; the flattening the
      check looks with is a share of the tolerance, in any units; a
      crossing gives up the corner nearest it and no other
      (`fit::uncrossed`), after drawing the stretches through every point;
      and outlines running the wrong way are left out before they can
      push a neighbour about. A busy page of 5760 stars on a strip 1200 mm
      long now traces in 1.5 s standing on end and lying down; before, it
      took 5.1 s standing and 1.4 s lying. The golden files did not
      change.

#### Not built

Everything of brief section 4.1 is built. The minimum-feature check and
the multi-tone trace have no performance budget of their own.

#### Known limits of what is built

Measured by the round-trip suite and stated in `crates/ember-trace/README.md`:
a hard-edged bitmap is traced to two thirds of a pixel; a centreline rounds
or loses the points of acute letters, terminals shorter than the pen is
wide, and corners on the diagonal; `--ink auto` is a guess from the
picture's edge. Flattening blurs a grainy photograph, which widens a line
only a few pixels across (a faint 0.35 mm pencil line measures up to 0.2 mm
wider, and takes up to two and a half times its true lines and curves); a
solid area that fills most of a tile comes out hollow. A straightened page
has the shape its sides appear to have unless its true shape is given, and
a page is found only where desk shows along all four sides. A stretch
too narrow for the tolerance to fit without crossing, such as a spike or a
bar a pixel or two wide, is drawn as straight lines through its points
rather than the fewest curves. The
minimum-feature check measures in whole pixels and forgives half of one; it
reports the tips of sharp points; a thickened edge is a pixel's edge. A
multi-tone trace loses a band of a middle tone three pixels wide or less
that lies between a stronger and a weaker one, and its layers can overlap
or part by a few hundredths of a millimetre.

#### How to test it

```
cargo test -p ember-trace                    # unit tests and the round trip
cargo test -p ember-trace --test roundtrip   # the round trip alone
cargo test -p ember-trace --test simple      # no traced contour crosses itself
cargo test -p ember-trace --test corners     # no corner beyond the ink
cargo test -p emberline-cli --test trace     # the command, on the fixtures

cargo run -p emberline-cli -- trace testdata/fixtures/shapes/badge.png \
    --width-mm 51.2 --module blue-20w -o out/badge.svg --preview out/badge-ink.png
cargo run -p emberline-cli -- trace testdata/fixtures/paper/drawing-even.png \
    --mode centreline --width-mm 48 -o out/drawing.svg
cargo run -p emberline-cli -- export check out/badge.svg

# A photograph of a drawing: in shadow, and in faint pencil.
cargo run -p emberline-cli -- trace testdata/fixtures/paper/drawing-shadow.png \
    --mode centreline --width-mm 48 --flatten --prepared out/shadow-flat.png \
    -o out/shadow.svg
cargo run -p emberline-cli -- trace testdata/fixtures/paper/pencil-faint.png \
    --mode centreline --width-mm 48 --flatten -o out/pencil.svg
# A page on a desk, photographed at an angle.
cargo run -p emberline-cli -- trace testdata/fixtures/paper/drawing-perspective.png \
    --mode centreline --width-mm 48 --height-mm 36 --straighten auto --flatten \
    --prepared out/page.png -o out/perspective.svg

# What a 0.3 mm laser cannot hold, marked, and then thickened.
cargo run -p emberline-cli -- trace testdata/fixtures/shapes/thin-lines.png \
    --width-mm 38.4 --min-feature-mm 0.3 --highlight out/thin-marked.png -o out/thin.svg
cargo run -p emberline-cli -- trace testdata/fixtures/shapes/thin-lines.png \
    --width-mm 38.4 --min-feature-mm 0.3 --thicken both -o out/thick.svg

# Flat tones, a layer for each.
cargo run -p emberline-cli -- trace testdata/fixtures/ramps/steps-16.png \
    --mode tones --tones 4 --width-mm 40 -o out/wedge.svg

# The performance budget, with what it measured.
cargo test --release -p ember-trace --test budget -- --ignored --nocapture
```

`out/` is ignored by git. Open the SVGs in a browser, or import them into
xTool Studio: the badge should measure 51.2 mm across.

#### Testing checklist

| What is checked | Where |
|---|---|
| Clean shapes come back as drawn: overlap 99.7%, every corner within 0.03 mm and no others, at most twice the true lines and curves, the same shapes and holes | `ember-trace` `tests/roundtrip.rs`, `clean_shapes_come_back_as_they_were_drawn` |
| A noisy colour logo, JPEGs of quality 40 to 75 and hard-edged bitmaps pass the same three measures, each at its own bar | `tests/roundtrip.rs`, `a_noisy_colour_logo_comes_back_clean`, `clip_art_saved_as_a_jpeg_comes_back_clean`, `a_hard_edged_bitmap_comes_back_smooth` |
| A pen drawing comes back as centrelines: overlap 98%, the pen's width measured, square corners within 0.02 mm, diagonal ones within 0.3 mm | `tests/roundtrip.rs`, `a_pen_drawing_comes_back_as_the_lines_that_drew_it` |
| Lettering comes back as pen strokes: overlap 92% with a 0.3 mm pen, 94% with a 1.2 mm pen | `tests/roundtrip.rs`, `lettering_comes_back_as_pen_strokes` |
| Every traced result is artwork the SVG writer takes | `tests/roundtrip.rs` (`trace`, `penned`) |
| Tracing gives the same artwork every time, and light ink traces as dark does | `tests/roundtrip.rs`, `tracing_is_the_same_every_time`, `centreline_tracing_is_the_same_every_time`, `light_artwork_on_a_dark_ground_traces_the_same` |
| Features below a pixel are lost and the rest kept | `tests/roundtrip.rs`, `thin_lines_keep_what_a_pixel_can_hold` |
| The automatic level is half-way between two flat tones; several levels divide several tones; the adaptive threshold follows a shadow | `ember-trace` `threshold::tests` |
| Specks go and pinholes are filled, by extent and not by area; a hairline is not a speck | `region::tests` |
| Outlines are closed, holes run the other way, the edge falls where the values say, diagonal neighbours are joined one way everywhere | `contour::tests`, `field::tests` |
| A square is four lines and four exact corners, a circle a few smooth curves, a rounded rectangle four of each | `fit::tests` |
| Traced drawings (in even light, in shadow, at an angle, faint pencil), shapes and lettering with sharp corners, and needle-sharp stars, soft and hard-edged, at four tolerances: no contour crosses itself and `weld::has_overlaps` finds nothing in any filled layer | `ember-trace` `tests/simple.rs` |
| Every corner of the drawings traced in even light, in shadow and at an angle, at four tolerances, lies within twice the tolerance and a pixel of the traced points, more only by what a point that sharp loses | `ember-trace` `tests/corners.rs` |
| A curve that loops over its points, reaches its corner from beyond it or leaves it across its side is refused; a path that crosses itself is drawn through its points; a thin bar and a sharp spike, turned three ways, never cross themselves at five tolerances | `fit::tests` |
| A figure of eight, a loop in one curve, a hook, a cusp at a corner and a fold are found; a square, a circle and a sharp spike are not | `crossing::tests` |
| Contours that cross are told from those that touch: at a corner, along a side, from inside, and passing through exactly at corners of their own; a point is inside, outside or on; long edges among many short ones are all looked at, and boxes found overlapping are those a pairwise search finds | `crossing::tests` |
| A speck a letter's fitted outline wrapped is let out, a hole left outside its outline is taken back in, contours as they should be are left alone, and an outline running the wrong way pushes nothing about | `outline::tests` |
| A crossing gives up the corner nearest it and keeps the other three | `fit::tests`, `a_crossing_gives_up_the_corner_nearest_it_and_no_other` |
| A busy strip of stars traces as fast standing on end as lying down, within twice; measured 1.5 s each way for 5760 stars | `tests/budget.rs`, `perf_a_busy_page_standing_on_end_is_traced_as_fast_as_lying_down` (release build), and a short strip in every run |
| A stroke comes back down its middle, crossing strokes end at one point, a ring is one loop, a thick stroke grows no whiskers | `centreline::tests` |
| A pen drawing in shadow traces with the automatic threshold once flattened, at the bar of the drawing in even light less half a point (97.5%); as it is, the shadow is traced | `tests/roundtrip.rs`, `a_drawing_in_shadow_traces_once_it_is_flattened` |
| A faint pencil drawing in grain does too: overlap 94%, the same strokes, at most two and a half times its lines and curves, the pencil measured within 0.2 mm | `tests/roundtrip.rs`, `a_faint_pencil_drawing_traces_once_it_is_flattened` |
| Flattening changes nothing of a drawing in even light | `tests/roundtrip.rs`, `flattening_leaves_a_drawing_in_even_light_as_it_was` |
| Paper comes out white and ink keeps its share of the light; light that changes steadily is followed to the picture's edge; a dark ground is evened and keeps its tone; a black background and values that are not numbers do no harm | `ember-trace` `flatten::tests` |
| Grain is measured, a clean picture is not blurred, a grainy one is, and a blur asked for is the blur applied | `flatten::tests` |
| `trace --flatten` traces the drawing in shadow and says how uneven the light was; `--prepared` writes the flattened page, needs something done to the picture, and is a file of its own | `emberline-cli` `tests/trace.rs`, `a_drawing_in_shadow_is_flattened_before_it_is_traced`, `the_prepared_picture_needs_something_done_and_a_file_of_its_own` |
| The page of a photograph taken at an angle is found to a tenth of a pixel at each corner; none is found where the page fills the photograph | `tests/roundtrip.rs`, `the_page_is_found_in_a_photograph_taken_at_an_angle` |
| The drawing on it traces once straightened and flattened, from picked corners and from found ones: overlap 96.5%, the strokes of the drawing in even light, square corners within 0.1 mm; as photographed, the desk is traced | `tests/roundtrip.rs`, `a_drawing_photographed_at_an_angle_traces_once_straightened` |
| A projection takes a rectangle to four corners and back; corners out of order, crossed or dented are refused; a page is sized by its longer sides or its given shape; a slanted page comes back square, a smaller one is the mean of what it covers, and what was out of frame is background | `ember-trace` `page::tests` |
| A light page on a dark desk, a dark one on a light desk, a page turned 35 degrees and one in a large photograph are found; a page that fills the picture, a flat tone, a disc and a shadow's edge are not | `page::tests` |
| `trace --straighten auto` finds the page, redraws it in the shape given and traces the drawing; given corners are used as given, and the ink is guessed from the page, not the desk; no page, too few numbers and corners out of order are refused | `emberline-cli` `tests/trace.rs`, `a_page_photographed_at_an_angle_is_found_and_straightened`, `a_page_that_cannot_be_straightened_is_refused` |
| With `--ink auto` the ink of a straightened page is guessed from the page, not from the desk at the photograph's edge or the cleared margin: chalk on a slate on a light table is traced as light artwork, with no frame | `emberline-cli` `tests/trace.rs`, `the_ink_of_a_straightened_page_is_guessed_from_the_page` |
| For a 0.3 mm laser the 0.2 and 0.1 mm bars and the three narrowest gaps of `shapes/thin-lines` are found and the 0.4 mm ones are not; a finer or coarser laser finds fewer or more; thickened, nothing is left and every bar and gap traces at 0.3 mm or more | `tests/roundtrip.rs`, `strokes_and_gaps_too_thin_for_the_laser_are_found_and_thickened` |
| A board of squares passes the check; a five-pointed star is reported at its five tips only | `tests/roundtrip.rs`, `shapes_with_nothing_thin_pass_the_check_and_sharp_points_do_not` |
| Bars and gaps 1 to 7 pixels wide measure what they are, odd or even; corners, margins and ink that runs off the picture are not reported; specks are cleaned, not reported; a picture too coarse says so; strokes and gaps are thickened to the minimum and wide ink is left; what was found is marked in colour | `ember-trace` `feature::tests` |
| `trace` reports thin strokes and gaps with a minimum feature, notes how to see and widen them, writes `--highlight`, and `--thicken` leaves nothing or says what is left; both need an outline trace and a minimum feature | `emberline-cli` `tests/trace.rs`, `strokes_and_gaps_too_thin_for_the_laser_are_reported_and_thickened`, `thickening_needs_an_outline_trace_and_a_minimum_feature` |
| Artwork in three tones with soft edges comes back as three layers, each its own tone with the holes the darker ones make: overlap 99.2% a layer, at most twice the lines and curves, the lightness of each reported; asked for two tones, the greys are one; the same every time | `tests/roundtrip.rs`, `artwork_in_three_tones_comes_back_as_three_layers` |
| A two-tone logo asked for three tones has no rings: the layers between are empty and the black layer is the outline trace's | `tests/roundtrip.rs`, `a_two_tone_logo_asked_for_more_tones_has_no_rings` |
| A soft edge leaves no ring; a band wider than an edge is kept and a thin line on paper is artwork; the fields of two tones put the edge between them in the same place; hard edges between tones that are not neighbours are shared; light artwork is numbered from the lightest; the options are checked | `ember-trace` `tones::tests` |
| `trace --mode tones` writes a layer for each tone and reports each; three tones unless told; `--tones` without the mode, a count out of range, `--threshold`, `--preview` and `--thicken` are refused | `emberline-cli` `tests/trace.rs`, `artwork_in_flat_tones_is_traced_to_a_layer_for_each`, `a_multi_tone_trace_refuses_what_it_has_no_use_for` |
| A 12-megapixel photograph of a drawing is flattened within 5 s and traced within 10 s, as centrelines and as outlines, and is still the drawing: 19 strokes, 2 loops, its pen (measured: 0.25 s, 0.4 s, 0.5 s) | `ember-trace` `tests/budget.rs`: `perf_a_drawing_at_camera_resolution_is_traced_within_its_budget` (release build), and the same at a tenth of the size in every run |
| `trace` writes an SVG that passes `export check`, for both modes, from a PNG and a JPEG, with the preview | `emberline-cli` `tests/trace.rs` |
| `trace` refuses a missing or bad size, level, module or tolerance with status 2 and writes nothing; never replaces its input | `tests/trace.rs`, `the_size_to_engrave_at_is_needed_and_checked`, `what_is_not_a_picture_is_a_failure_and_the_input_is_never_replaced` |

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

Each item is committed and pushed when it is done.

- [x] **The picture in linear light** (`source`): crossed through
      `Picture::luminance`; its alpha channel, and a mask laid over it by
      hand, become its coverage.
- [x] **The frame** (`frame`): turn, crop and fit, as a description of where
      each point of the design page falls in the picture.
- [x] **The one resample** (`resample`): to the machine grid of an offered
      interval, through any `Warp`. Exact as the brief asks; see the
      checklist below.
- [x] **Tone** (`tone`): exposure, local contrast, contrast and sharpening,
      in linear light on the machine grid, sized in millimetres on the
      piece.
- [x] **Burn** (`burn`): inversion from the material's burn result with the
      owner's override, the material's tone curve, and a curve from a single
      dot-gain figure.
- [x] **Every dither method** (`dither`): Floyd-Steinberg,
      Jarvis-Judice-Ninke, Stucki, Atkinson, Sierra, Bayer, a blue-noise
      mask, line and dot halftone, and a plain threshold; with the property
      tests of brief section 7.
- [x] **One call for the whole pipeline** (`pipeline`): `process`, with the
      photo's own `Settings` as a document and what the job says as a
      `Target`; grayscale output as power by pixel; a preview at screen size.
- [x] **`emberline-cli photo`**: `convert`, `preview`, `methods` and
      `settings`, in place of the stub.
- [x] **The performance budget** (`tests/budget.rs`): a 45-megapixel photo
      to a 45-megapixel raster within 15 s (45 s with every adjustment on),
      any dither alone within 10 s, and 9.5 bytes of memory a pixel.
- [x] **The crate's README**, and what is left for later phases, below.

#### How to test it

```
cargo test -p ember-photo
cargo test -p emberline-cli --test photo
cargo test --release -p ember-photo --test budget -- --ignored --nocapture   # the budget, with what it measured

cargo run -p emberline-cli -- photo convert testdata/fixtures/ramps/photo.png -o out/photo.png --width 40 --material wood
cargo run -p emberline-cli -- export check out/photo.png
cargo run -p emberline-cli -- photo preview testdata/fixtures/ramps/photo.png -o out/preview.png --width 40 --sharpen 1
cargo run -p emberline-cli -- photo methods
cargo run -p emberline-cli -- photo settings
```

#### Testing checklist

| Feature | Proved by |
|---|---|
| The raster is `interval.grid_size(warp.output_size())` pixels at the interval's pitch; only an offered interval makes one | `resample::tests::the_raster_is_the_machine_grid_of_the_output_page`, `only_an_offered_interval_makes_a_machine_grid` |
| A picture already on the grid passes through bit for bit, 16-bit extremes included | `resample::tests::a_picture_already_on_the_grid_passes_through_untouched`, `the_faintest_value_beside_the_brightest_passes_through_untouched` |
| A flat tone stays exactly that tone at any size, turn or warp; a ramp stays a ramp | `resample::tests::a_flat_tone_stays_that_tone_exactly`, `a_ramp_stays_a_ramp_when_enlarged_or_reduced_by_a_whole_number` |
| An edge lands where the page says, to a twentieth of a pixel, with or without a crop | `resample::tests::an_edge_lands_where_the_page_says_to_a_fraction_of_a_pixel` |
| Reducing averages fine detail and does not turn it into false patterns; the light of a picture survives any change of size | `resample::tests::fine_detail_is_averaged_when_reduced_not_skipped`, `the_light_of_a_picture_survives_any_change_of_size` |
| Each row is drawn as wide as the warp says and averaged by as much; a warp that runs wild leaves blanks and breaks nothing | `resample::tests::each_row_is_drawn_as_wide_as_the_warp_says`, `a_row_that_is_drawn_narrower_is_averaged_over_more_of_the_picture`, `a_warp_that_runs_wild_leaves_blanks_and_breaks_nothing` |
| A warp that changes nothing gives what the identity gives, bit for bit | `resample::tests::a_warp_that_changes_nothing_gives_what_the_identity_gives` |
| Quarter turns and whole-pixel crops move pixels and change none | `resample::tests::a_quarter_turn_moves_pixels_and_changes_none`, `a_crop_on_whole_pixels_is_those_pixels`; `frame::tests` |
| A clear pixel adds nothing to its neighbours; a cut-out keeps its tone to its edge | `resample::tests::a_clear_pixel_adds_nothing_to_its_neighbours`, `a_cut_out_keeps_its_tone_to_the_edge`; `source::tests` |
| Every stage gives the same result on any number of threads | `the_result_is_the_same_on_any_number_of_threads` and its like in `resample`, `tone`, `burn`, `blur`, `dither` |
| A stop of exposure doubles the light; contrast turns about middle grey and keeps black and white | `tone::tests::a_stop_of_exposure_doubles_the_light`, `contrast_turns_about_middle_grey_and_keeps_black_and_white` |
| Sharpening is sized on the piece, not in pixels | `tone::tests::sharpening_is_sized_on_the_piece_not_in_pixels`, `sharpening_steepens_an_edge_and_keeps_the_light` |
| Local contrast does the same in shadow and in light; a cut-out is adjusted against itself alone | `tone::tests::local_contrast_does_the_same_in_shadow_and_in_light`, `a_cut_out_is_adjusted_against_itself_alone` |
| Dark parts are burned on a dark-burning material and bright parts on a light-burning one; the owner can overrule it; what is not covered is never burned | `burn::tests` |
| The tone curve asks for the burn that gives the mark; a curve from a dot gain has that dot gain | `burn::tests::the_tone_curve_asks_for_the_burn_that_gives_the_mark`, `a_curve_from_a_dot_gain_has_that_dot_gain` |
| **Dither: mean tone kept per region**, on flat patches, a step wedge and a photograph, for every method | `dither::tests::mean_tone_is_kept_in_every_patch`, `mean_tone_is_kept_in_every_step_of_a_wedge`, `mean_tone_is_kept_over_a_photograph` |
| Atkinson's tone, which by design is kept only in the middle, is what was measured | `dither::tests::atkinson_deepens_contrast_and_keeps_the_middle` |
| **Dither: strictly on or off**: no burn is never burned and full burn always is | `dither::tests::no_burn_is_never_burned_and_full_burn_always_is`, `values_that_are_not_tones_do_no_harm` |
| **Dither: the same for a given seed**, and a seed changes only the methods that use one | `dither::tests::the_same_seed_gives_the_same_dots` |
| **Dither: blue noise has no directional artifacts beyond the limit** (-9 dB of anisotropy; it measures -12, Bayer +9, a line screen +14) | `dither::tests::blue_noise_has_no_directional_artifacts_beyond_the_limit`, `the_measure_of_direction_tells_a_pattern_with_one_from_one_without` |
| Blue noise keeps its dots apart and its power out of slow changes | `dither::blue_noise::tests`, `dither::tests::blue_noise_keeps_its_power_out_of_the_slow_changes` |
| Error diffusion begins at the first row, and at once below a blank part; no dot strays into a blank part | `dither::diffusion::tests` |
| A halftone screen keeps tone, is measured on the piece, and is refused where the grid cannot draw it | `dither::halftone::tests`, `dither::tests::a_screen_is_as_fine_on_the_piece_at_any_line_interval` |
| A photo becomes dots on the machine grid; the dark is burned on a dark-burning material and the bright on a light-burning one | `pipeline::tests::a_photo_becomes_dots_on_the_machine_grid`, `a_material_that_burns_light_gets_the_photo_inverted` |
| Grayscale output is power by pixel; art that is already dots on the grid passes through dot for dot | `pipeline::tests::grayscale_output_is_power_by_pixel`, `art_that_is_already_dots_on_the_grid_passes_through_dot_for_dot` |
| A warp is applied in the one resample, and what it leaves blank is not burned | `pipeline::tests::a_warp_is_applied_in_the_same_step_and_its_blanks_are_not_burned` |
| The settings are a document, and a job's raster layer gives the target | `pipeline::tests::the_settings_are_a_document`, `a_target_comes_from_the_jobs_raster_layer` |
| The whole pipeline gives the same raster on every platform, for every method and for grayscale | `pipeline::tests::the_raster_is_the_same_on_every_platform` (pinned fingerprints, checked on Windows and Linux) |
| `photo convert` writes a raster that passes the export contract: the machine grid, one bit a pixel, the resolution recorded | `emberline-cli` `tests/photo.rs`, `a_photo_becomes_a_raster_for_the_laser` |
| The material decides the inversion and the owner can overrule it; every method makes a 1-bit raster; grayscale is 8 bits | `tests/photo.rs`, `the_material_decides_whether_the_photo_is_inverted`, `every_dither_method_makes_a_one_bit_raster`, `grayscale_output_is_eight_bits_of_power` |
| A job document decides the size, the interval and the material; a job for an object that is not flat exits 3 | `tests/photo.rs`, `a_job_document_decides_the_size_the_interval_and_the_material`, `a_job_for_an_object_that_is_not_flat_waits_for_geometry` |
| A picture already on the grid comes out dot for dot; a mask, a crop and a turn frame the photo | `tests/photo.rs`, `a_picture_already_on_the_grid_comes_out_dot_for_dot`, `a_mask_a_crop_and_a_turn_frame_the_photo` |
| Settings can be kept in a document, and an option overrides it; a preview is the adjusted picture at screen size | `tests/photo.rs`, `settings_can_be_kept_in_a_document`, `a_preview_is_the_adjusted_picture_at_screen_size` |
| What cannot be done is said plainly and nothing is written; the result is never written over the photo or the mask | `tests/photo.rs`, `what_cannot_be_done_is_said_plainly_and_nothing_is_written` |
| A 45-megapixel photo becomes dots within 15 s, or 45 s with every adjustment on; any dither alone within 10 s; memory within 9.5 bytes a pixel of the raster (measured: 0.5 s, 0.8 s, 0.5 s and 8.0 on the development PC) | `ember-photo` `tests/budget.rs`: `perf_a_45_megapixel_photo_is_dithered_within_its_budget` (release build), and the memory rule at a small size in every run |

#### What is left, and for when

Everything deliberately unfinished in this workstream. Nothing else is.

| What | Where | For |
|---|---|---|
| A photo for an object that is not flat cannot be made from the command line: `photo convert --job` exits 3 for a cylinder or a tapered tumbler. The pipeline takes any `Warp` and is tested with one; the warp for a tumbler is `ember-geom`'s | `crates/emberline-cli/src/commands/photo.rs`, `tests/photo.rs` | Phase 2, which joins the two |
| No progress is reported and nothing can be cancelled part of the way | `ember_photo::process` | Phase 2, when the app runs it off the interface's thread; a 45-megapixel job takes under a second here |
| ~~Automatic subject detection~~ | done: `ember_photo::subject` finds the subject in a box, or guesses one (decision 35; "Subject isolation", below) | |
| How xTool Studio engraves a greyscale PNG that must not be dithered again is not known (`docs/xtool-facts.md`, "Open") | `burn::power` makes the raster; nothing here depends on the answer | Phase 3, with a greyscale card |
| The defaults are reasoned, not proven on the laser: Jarvis-Judice-Ninke as the dither, a sharpening radius of 0.1 mm, a 3 mm radius for local contrast, 20 per cm at 45 degrees for a halftone | `Dither::default`, `tone::SHARPEN_RADIUS_MM`, `tone::LOCAL_CONTRAST_RADIUS_MM` | Phase 3, from the dither-method card and real jobs |
| Colour becomes grey by luminance alone; there is no mixing of channels | `Source::new` | only if real jobs ask for it |

#### Choices made here, accepted

The owner accepted every choice this workstream put up for review (the
Phase 2 prompt): a photo reproduced in linear light, the Catmull-Rom
resample, sizes in millimetres on the piece, error diffusion walked back
and forth from 32 rows above every top edge, the plain threshold as a tenth
method, Atkinson as it is, and every thread the machine has. Decision 24 in
`docs/decisions.md` records them; nothing of this workstream is open.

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

**Done:** the "done when" condition is met. Cylinder, taper and fit checks
pass the hand-computed cases of `docs/geometry.md`, and the warp returns to
where it started far within a tenth of a pixel.

- [x] `docs/geometry.md`: the derivation, with five worked examples that
      the tests check figure for figure.
- [x] Flat placement and the margin check (`flat::FlatSetup::check`).
- [x] The rotary plan (`rotary::RotarySetup::plan`): wrap as a share and an
      angle against a limit, the handle zone, taper compensation for chuck
      and roller, tilt in the chuck and on rollers (measured or not), the
      drift of the focus against the laser's depth of focus, and the file's
      size and turn.
- [x] `warp::RotaryWarp`, the crate's implementation of
      `ember_core::warp::Warp`. A flat job uses `Identity`.
- [x] Warping vector artwork through any warp (`vector::warp_art`).
- [x] The fit check (`fit::FitSetup::check`), with the rotary's stack
      heights as inputs, and the level of the riser's base plate to use.
- [x] The rotary mode advisor (`advisor::advise`). Spheres and rings are
      named and no more.
- [x] `emberline-cli geom`: `flat`, `rotary`, `warp`, `fit`, `advise`,
      replacing the stub.
- [x] What xTool documents about the rotary, the riser's levels, the cone
      in the chuck and depth of focus, in `docs/xtool-facts.md`.

#### How to test it

```
cargo test -p ember-geom
cargo test -p emberline-cli --test geom

cargo run -p emberline-cli -- geom rotary --top-diameter-mm 88 --bottom-diameter-mm 70 \
    --taper-height-mm 150 --mode chuck --width-mm 80 --height-mm 100 \
    --offset-from-top-mm 25 --top right
cargo run -p emberline-cli -- geom fit --top-diameter-mm 88 --bottom-diameter-mm 70 \
    --taper-height-mm 150 --mode chuck
cargo run -p emberline-cli -- geom advise --diameter-mm 88 --handle
cargo run -p emberline-cli -- geom flat --width-mm 200 --height-mm 100 --margin-mm 5
cargo run -p emberline-cli -- export calibration -o out/cal
cargo run -p emberline-cli -- geom warp out/cal/square-100mm.svg -o out/on-tumbler.svg \
    --top-diameter-mm 88 --bottom-diameter-mm 70 --taper-height-mm 150 --mode chuck \
    --offset-from-top-mm 10 --top right
```

#### Testing checklist

| Feature | Proved by |
|---|---|
| A cylinder's wrap, its limit and its handle zone are the hand-computed figures (worked example 1) | `ember-geom` `wrap::tests`; `rotary::tests::a_cylinder_in_the_chuck_is_only_turned`, `a_wide_design_is_warned_of_and_one_that_meets_itself_is_refused`, `a_design_that_reaches_the_handle_is_refused` |
| A cone's side, half-angle and diameters are the hand-computed figures (examples 2 and 3) | `surface::tests` |
| The taper's compensation in the chuck: rows, reference, scales, the file's size (examples 2 and 3) | `rotary::tests::the_tumbler_in_the_chuck`, `the_cup_whose_figures_are_exact`; `warp::tests` |
| Tilt in the chuck, on a flat surface and on measured rollers, and how to level it (example 4) | `support::tests`; `rotary::tests::the_tumbler_on_unmeasured_rollers`, `the_tumbler_on_measured_rollers`, `a_levelled_tumbler_has_no_tilt_and_keeps_its_focus` |
| The drift of the focus is held against xTool's published depth of focus | `rotary::tests::the_tumbler_in_the_chuck`, `a_shorter_design_keeps_its_focus`, `the_depth_of_focus_is_the_published_one_unless_given` |
| Roller mode on a taper is compensated at the drive's diameter, and says that this is an estimate | `rotary::tests::the_tumbler_on_unmeasured_rollers`, `a_levelled_tumbler_on_rollers_is_driven_at_its_wide_end` |
| Forward warp then inverse returns the original within a tenth of a pixel | `warp::tests::the_two_directions_undo_each_other` (a millionth of a millionth of a millimetre); `tests/checkerboard.rs`, `forward_then_inverse_returns_the_board` (every edge of the fixture to a fiftieth of a pixel) |
| The warp agrees with the machine, not only with itself | `tests/machine.rs`: a separate model in three dimensions of what the design means and what the rotary does, 40 setups |
| A cylinder's warp is a turn to the last bit; not turned, the identity | `warp::tests::a_cylinder_is_only_turned`; `turn::tests` |
| Warped vector artwork stays within its tolerance of the true curve, on any warp | `tests/vector.rs`, `warped_paths_stay_within_the_tolerance_of_where_the_warp_puts_them` |
| A turn moves the points and adds none; the identity gives the artwork back | `tests/vector.rs`, `a_turn_moves_every_point_and_adds_none`, `the_identity_gives_the_artwork_back` |
| Smooth joins stay smooth, holes stay holes, closed stays closed | `tests/vector.rs` |
| Warped artwork is valid, stays on its page, and passes the export contract | `tests/vector.rs`, `artwork_a_hair_outside_its_page_is_still_valid_when_warped`, `the_warped_artwork_is_a_valid_file` |
| The board warped as paths is the board warped as pixels | `tests/checkerboard.rs` |
| Flat placement and margins (section 12) | `flat::tests` |
| The fit check gives the hand-computed levels (example 5), and gives back xTool's chuck table from the derived axis height | `fit::tests` |
| The advisor follows the table of section 14, from the profile's ranges | `advisor::tests` |
| A setup that makes no sense lists every problem; sphere and ring modes are unsupported | `rotary::tests::a_setup_that_makes_no_sense_is_invalid_and_every_problem_is_listed`, `the_sphere_and_ring_modes_are_not_built` |
| Setup and report JSON shapes are stable | `rotary::tests`, `flat::tests`, `fit::tests`, `advisor::tests` |
| `geom` works end to end, as text and JSON; a problem prints the report and exits 2; nothing is written over an input | `emberline-cli` `tests/geom.rs` |

#### Not built, and assumed

Everything of this workstream that is deliberately unfinished or rests on an
assumption.

| What | Where | Until |
|---|---|---|
| Sphere and ring: the advisor names the modes; a setup or a fit check for one is refused as unsupported | `advisor`, `rotary::RotarySetup::validate`, `fit` | after version 1 (the owner, 2026-12-08) |
| The canvas's Y is taken to be the turning of the rotary, unmirrored; inferred from xTool's documents | `rotary::AXIS_CONFIRMED` is `false`; every rotary report says so | the test engraving of `docs/geometry.md`, section 15 |
| On rollers a tapered object is taken to be driven at the root-mean-square diameter of its ends, or at its wide end once levelled | `rotary`, with a warning in the report | a measurement; the chuck is exact |
| The riser's levels, the table of level by diameter and the depth of focus are xTool's published figures; the chuck's axis height (71.4 mm) is derived from them | `fit::Levels::xtool_s1_riser`, `fit::XTOOL_RA2_PRO_CHUCK_AXIS_MM`, `rotary::published_depth_of_focus` | the owner's measurements, given as inputs |
| The rollers' diameter and spacing are not known; tilt on rollers is reported as its least possible value, and the fit check goes by xTool's table of diameters | `rotary`, `fit` | measured and given as inputs |
| A design is placed with its rows on circles round the tumbler; laying it on as a sticker is not offered | `docs/geometry.md`, section 5 | only if asked for |
| `geom` takes the object from options, not from a job file | `commands/geom.rs` | nothing more: `job export` takes it from the draft (Phase 2) |

#### For the owner

1. **One test engraving settles which way the file lies on the rotary.**
   `docs/geometry.md`, section 15: a small "F" on a scrap cylinder, from a
   file made with `--top right`. Until then every rotary report carries a
   note that the arrangement is inferred.
2. **xTool publishes the riser's levels**, so brief section 10's question 1
   has an answer to go on with (`docs/xtool-facts.md`, "The riser's four
   levels"). Measuring is still worth doing; the figures are inputs.
3. **A tapered tumbler belongs in the chuck.** On rollers the width of the
   engraving depends on where the object grips them, which nothing can
   compute. The advisor says so.
4. **Un-levelled, a tall design on a tumbler drifts out of focus**: 6 mm
   over 100 mm on an 88 to 70 mm tumbler in the chuck. Levelling in the
   chuck needs the L-shaped module, which is in xTool's separate accessory
   kit for the RA2 Pro.

#### For Phase 2

- **The machine profile** (decision 7): what has to be measured is listed in
  `docs/geometry.md`, section 15. The shapes are `fit::Levels`,
  `fit::Stack`, `support::RollerCradle` and a depth of focus per module;
  they are inputs here because `ember-core` is frozen.
- **A photo on a tumbler**: build the warp with `RotarySetup::plan` and hand
  `plan.warp()` to `ember-photo`. `RotarySetup` is a document
  (`emberline.rotary-setup`), which `geom rotary --save-setup` writes.
- **The job sheet** should print `report.reference` (the diameter to type
  into Studio) and which end the top of the design points to.

### Workstream 4 — text (`ws-text`, `ember-text`)

Done when straight, arced and batch names export as valid path-only SVG.

Starts from: `VectorArt`, `Contour::quad_to` for font curves; `libm` for
text on arcs and circles; `io::write_art` for the SVG (paths only, at most
eight layers) and `ember_export::svg::inspect` to hold "valid path-only SVG"
in tests. Font file parsing is plumbing and may use a third-party crate;
ask first, as for any dependency. Choose and bundle SIL OFL fonts and record
each licence.

**Status: done.** Straight, arced and batch names export as valid path-only
SVG, in every bundled font, through the engine and through the command line.

#### Done

- [x] **Bundled fonts**: seven families under the SIL Open Font License 1.1,
      approved by the owner on 2026-12-09, each with its licence text and
      pinned by SHA-256 (`crates/ember-text/fonts/README.md`).
- [x] **Fonts**: any TrueType or OpenType file (a collection too) or a
      bundled font; names, metrics, the weight of a variable font; glyph
      outlines as closed cubic contours in Emberline's convention. Font
      file parsing is `ttf-parser` (approved 2026-12-09; decision 15).
- [x] **Kerning** from the positioning table or the old `kern` table.
- [x] **Setting a line**: a missing character is an error that names it;
      plain fallbacks for curly quotes, no-break spaces and dashes, reported;
      scripts that need shaping refused by name.
- [x] **Straight text**: several lines, aligned; letter and word spacing;
      size by capital height, font size (mm or points), or width and height
      limits.
- [x] **Arced and circular text**: over the top or under the bottom of a
      circle, upright letters or the whole line bent; a joined-up script is
      bent so that its joins hold; top and bottom texts in one ring.
- [x] **Monograms**: traditional (first, LAST, middle) or as typed, with an
      optional ring; initials from a whole name.
- [x] **Batch names**: from a list, all or nothing; each fitted to one width
      (as large as fits, or one size for all), straight or on an arc; a file
      per name, all one size with the baseline in one place, and/or one
      sheet in a grid; safe file names in the list's order.
- [x] **`emberline-cli text`**: `line`, `arc`, `circle`, `monogram`,
      `batch`, `fonts`. Everything is made, and every output checked against
      every input, before the first file is written. `--font-file` reads a
      font file in the subcommand itself, since the shared file layer has no
      reader for one (approved by the owner on 2026-12-09).

#### How to test it

```
cargo test -p ember-text
cargo test -p emberline-cli --test text

cargo run -p emberline-cli -- text fonts
cargo run -p emberline-cli -- text line "The Smiths" "Est. 2015" --font baskerville --cap-height-mm 8 -o out/smiths.svg
cargo run -p emberline-cli -- text arc "Happy Birthday" --font pacifico --radius-mm 40 --cap-height-mm 7 -o out/arc.svg
cargo run -p emberline-cli -- text circle --top "Forever & Always" --bottom "Est. 2015" --diameter-mm 80 --cap-height-mm 5 --font cinzel -o out/circle.svg
cargo run -p emberline-cli -- text monogram "Jeffrey Robert Gruber" --from-name --font cinzel --ring --width-mm 50 -o out/monogram.svg
cargo run -p emberline-cli -- text batch Ada "Grace Hopper" "Zoë O'Brien" --width-mm 60 --output-dir out/names --sheet out/names-sheet.svg --columns 2
cargo run -p emberline-cli -- export check out/names-sheet.svg
```

#### Testing checklist

| Feature | Proved by |
|---|---|
| Straight, arced, circular, batch and monogram lettering in all seven fonts is valid path-only SVG of the stated size | `ember-text` `tests/contract.rs` |
| The same, through the real program and `export check` | `emberline-cli` `tests/text.rs`, `straight_text_is_written_as_a_valid_path_only_svg` to `names_can_be_set_on_an_arc` |
| The same text gives the same file every time | `tests/contract.rs`, `the_same_text_gives_the_same_file_every_time`; `straight::tests::setting_the_same_text_twice_gives_the_same_lettering` |
| Each bundled font is the file recorded, under the OFL, and has the letters names are made of | `bundled::tests` |
| Outlines are closed, y down, holes the other way round, quadratics raised exactly | `font::tests` |
| A damaged font file never brings the program down; one that is not a font is refused plainly | `font::tests::a_damaged_font_never_brings_the_program_down`, `what_is_not_a_font_is_refused_in_plain_words`; `tests/text.rs`, `a_font_file_that_is_not_a_font_or_not_there_is_a_failure_that_names_it` |
| Kerning is read by pairs and by classes, from either table, in the specification's order | `shape::tests`, `kern::tests`, `bundled::tests::the_fonts_own_kerning_is_read` |
| A missing character is an error that names it; plain fallbacks are reported; unshaped scripts are refused by name | `shape::tests`; `tests/text.rs`, `a_character_the_font_lacks_is_refused_and_nothing_is_written`, `a_replaced_character_and_an_oversize_page_are_noted` |
| Sizes, spacing, alignment and line height land where sums done by hand say | `straight::tests`, `lettering::tests` (a font built in code, `src/testfont.rs`) |
| Arcs: letters stand and lean where they should, either side, any line on the circle; joined scripts stay joined when bent | `arc::tests` |
| A circle's two texts share a size and leave a gap; a circle too small is refused | `arc::tests::two_texts_have_one_size_and_must_leave_a_gap`, `a_circle_too_small_for_the_letters_is_refused` |
| Monograms: traditional order and emphasis, levels, spacing, a ring clear of the letters | `monogram::tests` |
| Batches: each fit, height limits, one page size and one baseline, alignment, sheets, all or nothing with every failure named | `batch::tests` |
| Batch file names keep the list's order and are safe on every system | `batch::tests::file_names_keep_the_order_and_are_safe_everywhere` |
| Nothing read is written over; a sheet may not take a name's file; a failure writes nothing | `tests/text.rs`, `nothing_that_is_read_is_written_over`, `a_sheet_may_not_take_the_name_of_a_names_file`, `a_character_the_font_lacks_is_refused_and_nothing_is_written` |
| A font file sets exactly as the bundled font it is | `tests/text.rs`, `a_font_file_sets_the_same_as_the_bundled_font_it_is` |
| `text fonts` lists, describes and prints licences; every action has help | `tests/text.rs`, `the_fonts_are_listed_described_and_their_licences_printed`, `text_has_help_for_itself_and_for_each_action` |

#### Not done, and why

- ~~**Overlapping outlines are not welded into one.**~~ Done (issue #15):
  the owner's trial showed Studio cutting a hole where two letters cross,
  so the SVG writer now welds every filled layer ("Welding overlapping
  outlines", below; decision 28). Lettering may still overlap in memory.
- **No shaping**: no ligatures, no right-to-left text, no scripts whose
  letters join or stack. They are refused by name, never set wrongly.
- ~~**No reading of installed fonts by name**~~: done on 2026-12-11, outside
  the engine: `emberline-fonts` searches the system's font folders, and
  `--font` and the app take an installed font by name (decision 32).

#### For the owner

1. ~~**Overlaps in Studio.**~~ Answered on 2026-12-10: Studio cuts a hole
   where letters cross (`docs/xtool-facts.md`), so they are now welded.
2. ~~`docs/decisions.md`, decision 15, gains a row for `ttf-parser`.~~
   Done: the row is there.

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

Built on `ws-sim`; awaits the owner's review.

#### Done

- [x] **What Studio's own material test covers**, looked up before any card
      was designed and recorded in `docs/xtool-facts.md`, "Studio's own
      material test is a grid of power against speed". Emberline builds no
      such grid; its cards cover what the grid does not.
- [x] **The burn preview** (`ember_sim::preview`): a predicted picture of a
      raster for the laser, dithered or in power, and of vector artwork,
      filled or scored, for light-burning and dark-burning materials alike.
      Dots are drawn at the real spot size, exposure adds up where passes
      overlap, and the material saturates; the result is exact, not
      sampled, at any zoom. With a tone curve from the logbook the preview
      is held to what was measured. Also here: two outputs side by side at
      one scale, and a preview redrawn as it sits on an object that is not
      flat.
- [x] **The cards' own lettering** (`ember_sim::lettering`): a small
      single-line alphabet of capitals, digits and label punctuation, drawn
      here, as centre lines to score, outlines to fill (marching squares on
      the distance to the strokes) and pixels for a raster; and an ordered
      screen (`screen`) that puts on exactly the share of dots asked for.
- [x] **The four calibration cards** (`ember_sim::card`), each printing its
      own labels and coming with the steps to follow: the grey ramp in dots
      or in power, with a ticket saying where each patch is and what it
      holds; the dither methods, one target picture dithered by
      `ember-photo`'s own pipeline each way; the line intervals, one file
      per interval around the spot; and text, lines and gaps, filled or
      scored. None repeats Studio's power-by-speed grid.
- [x] **Reading a grey ramp back** (`ember_sim::readback`): from a photo,
      cropped to the card or with its four corners given, measured against
      the bare material and the solid mark beside every patch so that
      uneven light cancels, made to rise by isotonic regression; or from
      the first and last patches told apart by eye. Either way the result
      is the material's tone curve and dot-gain value, and from a photo its
      two colours too.
- [x] **The logbook** (`ember_sim::logbook`): one JSON document per
      material, laser module and kind of burn, named for the three, with
      its photo beside it; a job's layer starts from an entry with its
      settings marked proven.
- [x] **`emberline-cli sim`**: `preview` (the actual PNG or SVG; `--area`
      close in; `--rotary` on the object, through `ember-geom`'s warp),
      `compare`, `card ramp|dither|intervals|legibility`, `read`, and
      `logbook record|show|apply`. A tone curve is used only for the kind of
      raster and the line interval it was measured at.

The "done when" of brief section 8 is met: the preview renders both burn
types, the cards generate, and a ramp read back yields a tone curve
(`a_burned_ramp_read_back_yields_the_tone_curve_the_preview_predicts` runs
all three from the command line).

#### Not done

- ~~The logbook cannot be listed.~~ Done in Phase 2: `sim logbook list`.
- `sim logbook record` takes no date unless `--date` is given; the app is
  to supply the day.
- A photo of the burned card is measured as the camera made it: a phone
  shapes tones to please the eye, and nothing in the photo says how. The
  reading warns when the photo is clipped; Phase 3 will show whether
  readings from a phone are good enough or a correction is needed.

#### Next

- The owner's review, then Phase 2: the app's preview and calibration
  screens call these commands; burn the cards (Phase 3).

#### How to test it

```
cargo test -p ember-sim
cargo test -p emberline-cli --test sim
cargo test --release -p ember-sim --test budget -- --ignored    # the preview's budget
```

By hand, a card from end to end (the preview stands in for the photo of a
burned card):

```
emberline-cli sim card ramp -o card --note "WOOD 60% 150 MM/S"
emberline-cli sim preview card/ramp-dots-125.png -o burned.png --material wood
emberline-cli sim read burned.png --ticket card/ramp-dots-125.json -o reading.json
emberline-cli sim logbook record --logbook logbook --material wood --power 60 --speed 150 --reading reading.json --photo burned.png
emberline-cli job example -o job.json
emberline-cli sim logbook apply job.json --logbook logbook -o started.json
```

#### Testing checklist

| Feature | Proved by |
|---|---|
| The preview is the model's definition added up, at any zoom and any spot | `preview::tests::the_exposure_is_the_models_definition_added_up` (a second calculation that shares only the definition) |
| Dots looked up in a table give exactly what working them out gives | `preview::tests::looking_dots_up_gives_exactly_what_working_them_out_does` |
| Nothing is lost between pixels: the marks add up to the same at every scale, and a part of the picture is the same made alone | `the_marks_add_up_to_the_same_at_every_scale`, `a_part_of_the_picture_is_the_same_made_alone` |
| At the interval that matches the spot tone is kept; finer, the same dots come out darker; coarser, a solid area is striped | `at_an_interval_that_matches_the_spot_tone_is_kept`, `at_a_finer_interval_the_same_share_of_dots_comes_out_darker`, `at_a_coarser_interval_a_solid_area_is_striped` |
| Detail finer than the spot is lost along a pass | `detail_finer_than_the_spot_is_lost_along_a_pass_and_kept_across` |
| Light-burning and dark-burning materials are drawn the right way round, each built-in material with a look of its own | `light_burning_and_dark_burning_materials_are_drawn_the_right_way_round`, `every_material_has_a_look_that_burns_its_way` |
| Colours are mixed in linear light | `colours_are_mixed_in_linear_light` |
| A raster that varies power marks in proportion until passes overlap | `a_raster_that_varies_power_marks_in_proportion_until_passes_overlap` |
| A tone curve is what the preview of a whole job shows; a picture corrected with the curve previews as the picture; close in, the dots stay | `a_tone_curve_is_what_the_preview_of_a_whole_job_shows`, `a_picture_corrected_with_the_curve_previews_as_the_picture`, `close_in_a_tone_curve_keeps_the_dots_and_the_measured_mean`; `preview::tone::tests` |
| Vector artwork: a filled shape marks its own area, a hole stays a hole, layers mark as strongly as they are given, a scored line is as wide as the spot | `preview::tests::artwork`, `preview::art::tests` |
| Two outputs are compared over the same area at the same scale | `two_outputs_are_compared_over_the_same_area_at_the_same_scale` |
| A preview is redrawn as it sits on the object, through any warp | `a_preview_is_redrawn_as_it_sits_on_the_object`, `a_warp_that_points_nowhere_leaves_the_object_bare` |
| A 45-megapixel raster previews at screen size within 4 s at the matched interval, 15 s at the finest, 20 s in power | `crates/ember-sim/tests/budget.rs` (release build) |
| Every glyph of the cards' lettering is drawn as written and stays in its box; its outline is the ink of a round pen, with holes the other way and nothing overlapping, and fills validly | `lettering::tests` |
| The ordered screen puts on exactly the share asked for, its dots apart | `screen::tests` |
| The grey ramp holds exactly what its ticket says, is marked at its corners, is the same every time, and refuses by field what cannot be made | `card::ramp::tests` |
| The dither card's target is one panel on the grid with bars down to single lines; panels are set side by side with their names, and panels that cannot share a card are refused | `card::dither::tests`; through the photo pipeline, `the_dither_card_dithers_through_the_photo_pipeline` (command line) |
| The interval card has a strip per interval, all one size, offered intervals either side of the spot | `card::intervals::tests` |
| The legibility card is valid artwork, its bars and slots the widths they are labelled, its scored form open lines | `card::legibility::tests` |
| A photo of a burned ramp gives back the material's curve: cropped, at an angle in uneven light, upside down; what cannot be read is refused and what is doubtful is said | `readback::tests` |
| Patches counted by eye make a curve, for the card's own patches | `two_patches_counted_by_eye_make_a_curve`, `a_reading_by_eye_belongs_to_the_card` |
| A logbook entry is filed under what it is the entry of, is a document of stable shape, lists every problem, and starts a job's layer with proven settings | `logbook::tests` |
| From the command line, a ramp written, previewed and read back gives no dot gain at the matched interval and clear dot gain at a finer one, also from a photo with the card in it | `a_burned_ramp_read_back_yields_the_tone_curve_the_preview_predicts` (`crates/emberline-cli/tests/sim.rs`) |
| From the command line, light and dark burns are drawn the right way round, for a raster and an SVG; a part is shown close in | `the_preview_draws_light_and_dark_burns_the_right_way_round` |
| A tone curve is used only for its own interval, from a reading, a job or the logbook | `the_preview_is_held_to_a_measured_tone_curve_for_its_own_interval`, `the_logbook_records_shows_and_starts_a_job` |
| Two rasters are compared side by side; a preview is redrawn on a tumbler, and a file for another design is refused | `two_rasters_are_compared_side_by_side`, `a_preview_is_redrawn_as_it_sits_on_a_tumbler` |
| Every card is written from the command line; the logbook records, shows and starts a job, and refuses what it cannot record; no input is written over | the rest of `crates/emberline-cli/tests/sim.rs` |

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
      speed and notes). The screen shows the cards the engine offers, which
      leave power and speed to Studio's own material test (`docs/xtool-facts.md`).
- [x] **The logbook.** Entries by material, each with its settings, tone
      curve and dot gain, notes and a photo of the result; written and
      changed in an editor that puts the engine's problems beside each
      field and lets a setting stay empty; deleted only when confirmed; its
      folder shown, with the way to change it in Settings. A job on a
      material in it starts from its entry.

How to test what is committed: `npm run build` and `npm test` in `app/`,
`cargo test -p emberline-app`, and `npm run smoke` on Windows. To walk the
screens, `npm run tauri dev`. (Until Phase 2 the stand-in answered with
sample files; Phase 2 moved it to `app/tests/double`, where it answers the
interface's tests only. The rows below that named its tests now name what
proves the same of the engine.)

| Feature | Proved by |
|---|---|
| Every command the interface calls is answered by the Rust side, and is described in the document | `app/tests/engine.test.ts`, `commands.test.ts`; `every_documented_command_is_answered` in `app/src-tauri/src/lib.rs` |
| Nothing of the test double is in the shipped interface | `engine.test.ts`, "the shipped interface" |
| A command that takes a while is given a task and a progress channel, and is told to stop when called off | `engine.test.ts`, "a command the Rust side answers" |
| Line intervals are offered as whole lines per cm from 10 to 300, and any other is refused with the nearest | `the_choices_are_the_engines` in `app/src-tauri/src/reference.rs`; `LineInterval`'s tests in `ember-core` |
| The do-not-laser check answers as the engine does; a match warns and stops nothing | `a_name_on_the_list_warns` in `reference.rs`; `ember_core::safety`'s tests |
| A picture that is not sRGB is noted when opened and in the job | `ember-import`'s and `ember-job`'s tests; shown by `job.test.tsx`, "the source" |
| The test double's lists, profile, materials and do-not-laser list are the engine's own | `the_doubles_data_is_the_engines` in `app/src-tauri/src/lib.rs` |
| The window goes where the sidebar says, opens on the checklist the first time, says what it could not read of what it keeps, and says why it could not start | `app/tests/app.test.tsx`, "the window" |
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

The two stubs this workstream left (every command answered by the stand-in,
and no system file dialog) were replaced in Phase 2.

---

## Phase 2 — integration

After the six pull requests are merged: finish `ember-export` (the job sheet,
and exporting a whole job in one step; the SVG and PNG writers exist), replace
every mocked command with the real engine, add end-to-end golden jobs (one
per source type for each of the five material families version 1 requires),
produce a Windows installer, and write `docs/first-burn.md`.

Work is on the branch `phase-2`, one commit and push per item.

### Built

- [x] **The owner's acceptance of workstream 2's choices** is decision 24;
      the stale rows of "Stubs and placeholders" and of the command line's
      README are cleared.
- [x] **The logbook is listed**: `io::list_folder` lists the files of one
      kind in a folder, `LogbookEntry::check_file_name` holds an entry to
      the file it is in, and `emberline-cli sim logbook list --logbook
      FOLDER` lists every entry. An entry that cannot be read is named and
      left out; the rest are listed all the same.
- [x] **`ember-export` is finished (brief 4.7)**: the job sheet is a PDF
      written in-house (`sheet::write`, read back by `sheet::inspect`),
      with the thumbnail, size, placement, object and rotary facts, every
      warning, the settings to enter with where each came from (proven,
      untested, typed in, not known), the steps in Studio and the files.
- [x] **A whole job in one step: `ember-job`** (decision 25). The draft
      (`emberline.draft`, the interface's `JobDraft`), its check
      (`JobReport`, every rule of the stand-in, from the engine), the
      artwork from each crate, the four preview stages, the trace's
      inspection, and the export: the artwork at full size redrawn for the
      object, the job sheet and the steps for Studio. From the command
      line: `job new`, `job report`, `job preview`, `job export`;
      `export check` reads a job sheet back; `io.rs` has
      `write_sheet`, `read_sheet` and `read_made`.
- [x] **Golden jobs**: twenty, one for each kind of source on each of the
      five families, under `testdata/golden/ember-job/`, written by
      `cargo golden` and held by `crates/ember-job/tests/golden.rs`
      (`testdata/README.md`).

#### How to test it

```
cargo test -p ember-job
cargo golden --check
emberline-cli job report testdata/golden/ember-job/powder-coat/photo/draft.json
emberline-cli job export testdata/golden/ember-job/wood/clip-art/draft.json -o out
emberline-cli export check "out/wood clip-art - job sheet.pdf"
```

Open the sheet: one page, the thumbnail at the top right, the settings
table with every value "not known" (there is no logbook), and the steps.

- [x] **The app runs on the engine.** Every command in
      `docs/app-commands.md` is written in `app/src-tauri`
      (`reference`, `job`, `calibration`, `logbook`, `tasks`), each
      calling the engine crates, a job through `ember-job` as on the
      command line. What the app keeps is in its data folder as documents
      (the profile, the preferences, the owner's materials); the logbook is
      the folder the owner chooses, in the command line's format, listed
      afresh each time. Long commands run off the main thread, report
      progress and stop when called off. The system's file dialogs come
      from Tauri's dialog plugin, opened from the Rust side, with no
      permission given to the page (decisions 15 and 17). The stand-in is
      gone from the app: it is `app/tests/double`, answering the
      interface's tests through Tauri's `mockIPC`, its lists and data held
      to the engine's by a test. The CI rule for the app names every crate
      it is built from.

- [x] **A Windows installer** (decision 26): `npm run installer` in
      `app/` makes `Emberline_<version>_x64-setup.exe`, NSIS, for the
      user who runs it, with no administrator rights. It reaches nothing
      on the network: it checks for the WebView2 runtime as Microsoft
      documents and stops if it is missing, instead of downloading it.
      The third-party notices (`npm run notices`, checked in CI) install
      beside the app.
- [x] **`docs/first-burn.md`**: the steps for Phase 3 on the real laser,
      from the 100 mm square calibration import through the material test,
      the cards and their reading back, to one real job for each family
      and the rotary's first engraving; each with the app's way and the
      command line's, and where to write down what is found. Every command
      it quotes was run as written. Writing it found two slips, now fixed:
      the command line's import instructions had lost "If it is not so"
      before what to do when the SVG's size is wrong, and the ramp read
      back in the app offered to save a curve without the power and speed
      it was burned at, which the engine refuses; it now asks for them,
      and the logbook's editor no longer calls them "Not set".

#### How to test the app on the engine

```
cargo test -p emberline-app
cd app && npm test && npm run smoke
npm run tauri dev
```

In the app: start a photo job from any PNG, JPEG or HEIC, choose Wood, go through
Adjust and Preview to Export, and write the files to a folder: a PNG and a
job sheet appear. In the workshop, write the grey ramp card, read it back by
eye, and keep the curve: the logbook lists it, and the folder chosen in
Settings holds its file.

### Testing checklist

| What | Where |
|---|---|
| A folder is listed by kind, in the order of its names, without folders or files beginning with a full stop | `io::tests::a_folder_is_listed_by_kind_in_the_order_of_its_names` |
| An entry read back must be valid and in the file named for it | `logbook::tests::an_entry_read_back_must_be_in_the_file_named_for_it` |
| The logbook is listed from the command line, as text and JSON; an unreadable entry is named and left out; an empty folder says so | `the_logbook_records_shows_and_starts_a_job` in `crates/emberline-cli/tests/sim.rs` |
| The job sheet says what to set and where each value came from; the same sheet is the same bytes; a thumbnail is embedded and a long sheet runs onto more pages; characters the fonts lack become `?`; what is not a sheet is refused | `sheet::tests` in `ember-export` |
| A photo crop survives a quarter turn; the brush keeps and drops; text is the width asked for in every layout; a batch sets every name in one slot; each thin place is found on its own | `art::tests` in `ember-job` |
| Previews are sampled with clear beyond the page and averaged when reduced; a view too large or empty is refused | `render::tests` in `ember-job` |
| A photo, clip art, a drawing and text go from a draft to their files, flat and on a tumbler; a draft that is not ready is reported and not exported | `crates/ember-job/tests/whole.rs` |
| The twenty golden jobs come out as kept | `crates/ember-job/tests/golden.rs`; `cargo golden --check` |
| `job new`, `report`, `preview` and `export` from the command line; `export check` reads the sheet back | `a_draft_is_started_reported_previewed_and_exported`, `a_draft_that_is_not_ready_is_reported_and_not_exported` in `crates/emberline-cli/tests/job.rs` |
| The calibration cards and the import check's files come from `ember_job::calibration`, for the app and `export calibration` alike | `calibration::tests` in `ember-job`; `export`'s tests in the command line |
| Every command the interface calls is answered by the engine, and is in `docs/app-commands.md` | `every_documented_command_is_answered` in `app/src-tauri/src/lib.rs`; `app/tests/commands.test.ts` |
| A fresh installation assumes nothing; what is saved is read back on the next start; a preference out of range is refused by field | `kept::tests` in `app/src-tauri` |
| A picture is opened, traced, checked and exported, once, and nothing is written over unasked; a file that is not a picture is refused in the reader's words; the fonts are the bundled ones | `job::tests` in `app/src-tauri` |
| A card is written a file for each operation and not written over unasked; the import check writes its four files and says what to look for | `calibration::tests` in `app/src-tauri` |
| A logbook entry is saved, refused while power, speed or passes are missing, refused a second time for the same material, module and operation, given a photo, moved photo and all, listed and deleted | `logbook::tests` in `app/src-tauri` |
| The lists, the profile's report and the do-not-laser check are the engine's | `reference::tests` in `app/src-tauri` |
| The test double's data is the engine's own | `the_doubles_data_is_the_engines` in `lib.rs` |
| What the app could not read of what it keeps is said above the screen, and it starts all the same | `app/tests/app.test.tsx`, "the window" |
| Nothing of the test double is in the shipped interface, and only `engine.ts` invokes | `app/tests/engine.test.ts` |
| The page is given none of the dialog plugin's commands, nor the file plugin's | `npm run smoke`, "The dialogs"; `capabilities_grant_core_defaults_and_window_handling_only` |
| In the real app, on the engine: a picture opened, the Adjust step drawn, two dither methods side by side, the export plan listed, a calibration card drawn, and every guard holding | `npm run smoke` |
| The installer fetches nothing, checks for the WebView2 runtime by Microsoft's keys, installs for the user alone, and carries the notices | `the_installer_fetches_nothing_and_carries_the_notices` in `lib.rs` |
| The notices list every font, crate and npm package the Windows build is made from, with their licence texts | `npm run notices -- --check` (CI, Windows) |
| The command line's import instructions say what to do if a file is not so | `export`'s tests in `crates/emberline-cli/src/commands/export.rs` |
| A ramp read back is kept in the logbook only with the power and speed it was burned at, and the engine's refusal is shown beside the field; the logbook's editor shows the same | `app/tests/calibration.test.tsx`, "reads two steps picked by eye"; `app/tests/logbook.test.tsx`, "asks for what was burned" |
| The installer installs the app and the notices, the app starts, and the uninstaller leaves nothing | by hand, decision 26: `Emberline_0.1.0_x64-setup.exe /S /D=<folder>`, start it, then `uninstall.exe /S` |

Carried forward from Phase 0.5:

- ~~Widen the `APP=` line~~ and ~~show the engine's do-not-laser warning
  and colour-profile note~~: done with the app on the engine. A reduced-size
  read is in "Stubs and placeholders".
- What the owner finds with the calibration files goes into
  `docs/xtool-facts.md`, and `docs/first-burn.md` starts from it.

Carried forward from Phase 0:

- Widen nothing in the app's permissions, content security policy or web
  view arguments without the tests in `app/src-tauri/src/lib.rs` being
  changed on purpose. When Tauri is upgraded, compare `browser_arguments`
  there with wry's defaults (decision 17).
- ~~Ship third-party notices with the installer~~: done (decision 26).
- Add the measured clearances and rotary stack heights to the machine profile
  once ember-geom has settled what must be measured (decision 7).

## The theme picker (issue #12)

The owner asked on 2026-12-10 for a choice of theme, with a new neutral
default in ember orange and Aurora kept. Decision 27 has the whole of it.
It was built on the branch `theme-picker` and is merged (PR #14).

### Done

- [x] **A mockup first**: the real app's Adjust, Preview, Calibration and
      Settings screens in the proposed theme and in Aurora, light and dark,
      shot from the smoke build with the proposed tokens laid over it. The
      owner chose the orange and the greys from it (A, Ember `#f97316`;
      1, zinc).
- [x] **Ember**, the default, and **Aurora**, in `app/src/styles/theme.css`;
      every colour still written there and nowhere else.
- [x] **The picker** in Settings, Appearance: *Theme* (Ember, Aurora) and
      *Light or dark* (System, Light, Dark), each remembered between runs.
      A light or dark chosen before there were themes is kept.
- [x] **WCAG AA in every theme and mode**, checked pair by pair. Five of
      Aurora's light values and four of Ember's first ones were deepened
      to pass, and the chips' tint went from 16 % to 10 % (both allowed by
      the owner); `docs/aurora-theme.md` lists Aurora's changes.
- [x] **An Ember icon**, chosen by the owner from three candidates (C,
      the glowing ember). The app's icon files are made from it; the title
      bar shows the icon of the theme in use.
- [x] CLAUDE.md, decisions 13 and 27, the brief and `docs/aurora-theme.md`
      say so.

### How to test it

```sh
cd app
npm test                                    # tokens, theme and Settings tests
npm run smoke -- --screenshots <folder>     # Windows: every theme, light and dark, in the real app
```

By hand: `npm run tauri dev` in `app/`, open Settings and switch the theme
and the mode; close and reopen the app, and both are as they were left.

### Testing checklist

| What | Tested by |
|---|---|
| There are two themes, Ember and Aurora, each light and dark, and no accent to choose | `app/tests/tokens.test.ts` "has the themes…", `theme.test.ts` |
| Each theme's two dark rules are the same, and every theme defines the same tokens | `tokens.test.ts` "gives the same dark…", "defines the same tokens…" |
| Ember is the default, with the values the owner chose; Aurora is Marklet's but for the five deepened | `tokens.test.ts` "is the Ember palette…", "is the Aurora palette" |
| Every pair of colours that carries text meets WCAG AA in every theme and mode, and the check would notice one that does not | `tokens.test.ts` "meets WCAG AA in …", "would notice text that falls short" |
| Every token a stylesheet uses is defined by every theme | `tokens.test.ts` "defines every token the stylesheets use" |
| The theme and the mode are set, remembered and read back apart; an old stored mode is kept; only the mode reaches the native window | `app/tests/theme.test.ts` |
| Settings offers both choices, starts on Ember and System, and switches and remembers each without touching the other | `app/tests/app.test.tsx` "the look, in Settings" |
| Each theme's icon is drawn in that theme's colours only | `tokens.test.ts` "draws each theme's icon…" |
| The real app starts in Ember, and shows each theme's colours and icon in light and dark | `app/tests/smoke/launch.mjs`, "The look" |

## Welding overlapping outlines (issue #15)

The owner found in Studio that a crossing of two outlines is engraved as a
hole (`docs/xtool-facts.md`, "Overlapping outlines cut holes"). Every filled
layer is now welded when its SVG is written. Decision 28 has the whole of
it. It was built on the branch `weld-overlaps` and is merged (PR #17);
this is shared code (`ember-export`, `ember-fixtures`), done by one session
alone.

### Done

- [x] **The weld**, `ember_export::weld`, written here from published
      methods: iterated snap rounding (Hobby 1999; Halperin and Packer
      2002), a planar map with every face's winding number (de Berg et al.
      2008), and the union's boundary (Martínez, Rueda and Feito 2009).
      Exact integer arithmetic on the file's grid; no new dependency.
- [x] **Applied by default**: `svg::write` welds every filled layer, so
      every SVG Emberline writes, from any crate, the app and the command
      line, has no overlaps and fills the same by either rule.
- [x] **Curves**: a layer with nothing covered twice is untouched, and in a
      welded layer an outline nothing comes near keeps its curves. Outlines
      that overlap are flattened within 0.002 mm, a fifteenth of the
      infrared spot, because cutting cubics where they cross has no exact
      answer (decision 28).
- [x] **The fixtures' rasterizer fills by either rule**
      (`ember_fixtures::render::FillRule`, `fill_layer`), so tests can see
      what Studio would.
- [x] Tests that counted paths now count welded ones, and ten golden SVGs
      changed: before, the text jobs had 3.4 mm² of overlap each that Studio
      would have cut out, and the drawings had specks (decision 28).
- [x] Decision 28, CLAUDE.md ("Vectors"), the `ember-export` README,
      `docs/shared-types.md` and `docs/xtool-facts.md` say so.

### How to test it

```sh
cargo test -p ember-export weld                  # the weld's own tests
cargo test -p ember-export --test contract       # every filled layer, both rules
cargo test --release -p ember-export -- --ignored perf_weld
cargo run -p emberline-cli -- text monogram ABC --letter-spacing -0.3 --cap-height-mm 20 -o tight.svg
```

By hand: open `tight.svg` in Studio. The letters overlap, and each is filled
right through where they cross; before this change the crossings were
holes.

### Testing checklist

| What | Tested by |
|---|---|
| A layer with nothing covered twice comes out exactly as it went in | `weld::tests::a_layer_with_nothing_covered_twice_is_left_exactly_as_it_was` |
| Overlapping shapes become one exact outline; the same shape twice, or one lying on another, is drawn once | `weld::tests::two_overlapping_squares_become_one_outline`, `the_same_shape_twice_is_drawn_once`, `a_shape_lying_on_another_disappears_into_it` |
| Holes: one survives a bar across its outline, is cut in two by a bar across it, goes with its own outline, and stays a hole of its own where it touches the outline, or another hole, at a point; no contour touches itself | `weld::tests::a_hole_survives_a_bar_across_its_outline`, `a_bar_right_across_a_hole_cuts_it_in_two`, `holes_go_with_the_outline_they_are_cut_from`, `a_hole_that_touches_its_outline_at_a_point_stays_a_hole`, `holes_that_touch_at_a_point_stay_two_holes` |
| A star drawn in one stroke keeps its middle; shapes touching at a corner stay two | `weld::tests::a_star_drawn_in_one_stroke_keeps_its_middle`, `outlines_that_touch_at_a_corner_stay_two` |
| Curves nothing comes near are kept; overlapping circles are flattened within the tolerance | `weld::tests::curves_that_nothing_comes_near_are_kept`, `overlapping_circles_are_flattened_within_the_tolerance` |
| Paths keep their order; scored layers are never changed | `weld::tests::paths_come_out_in_the_order_they_went_in`, `scored_layers_are_never_changed` |
| Random crowded layers come out well formed, with nothing covered twice, and fill as before by both rules | `weld::tests::a_welded_layer_has_nothing_covered_twice_and_fills_as_before` |
| Welding twice changes nothing; the same artwork is welded the same every time | `weld::tests::welding_twice_changes_nothing`, `the_same_artwork_is_welded_the_same_every_time` |
| Artwork too far from its page corner, or invalid, is refused by name, a vast curve before it is flattened | `weld::tests::artwork_too_far_from_its_page_corner_is_refused`, `invalid_artwork_is_refused` |
| The exact tests, the grid, the snap rounding and the planar map each do what they rely on; crossing edges are refused as a fault | `weld::exact::tests`, `weld::grid::tests`, `weld::snap::tests`, `weld::arrangement::tests` |
| The SVG writer welds: overlapping shapes are written as one | `svg::tests::overlapping_shapes_are_written_as_one` |
| Every filled layer of every exported file fills the same by the even-odd and the non-zero rule, and as the artwork did | `ember-export` `tests/contract.rs`, `every_filled_layer_fills_the_same_by_either_rule_and_as_the_artwork_did` |
| The fixtures' rasterizer fills by either rule, and a layer as one shape | `render::tests::by_the_even_odd_rule_an_overlap_is_a_hole`, `a_layer_is_filled_as_one_shape` |
| Lettering in every bundled font is written with nothing covered twice | `ember-text` `tests/contract.rs`, `straight_text_in_every_bundled_font_is_a_valid_path_only_svg` |
| A warped badge whose parts overlap is written welded, and fills as drawn | `ember-geom` `tests/vector.rs`, `the_warped_artwork_is_a_valid_file` |
| 600 overlapping shapes weld within 3 s in a release build (0.2 s measured) | `weld::tests::perf_weld_a_crowded_layer` |

### For the owner

1. ~~**Check in Studio** with the monogram above.~~ Done on 2026-12-10:
   the letters are filled right through where they cross.
2. ~~**A follow-up in `ember-trace`.**~~ Done: the curve fitter no longer
   leaves loops at sharp corners (workstream 1, "No loops at sharp
   corners").

## The owner's requests of 2026-12-11

Five items of "Stubs and placeholders" the owner approved, in this order,
each committed and pushed with its tests on the branch `owner-requests`.
Items 1 to 4 go in one pull request; item 5, reading HEIC, went in a pull
request of its own, from the branch `heic`, once the owner had chosen its
decoder.

### Done

- [x] **1. A web view that ends is brought back** (decision 29). The shell
      listens for WebView2's `ProcessFailed` through `webview2-com`
      (allowed by the owner): when the browser process ends, the window is
      closed and made again by the function that made it, with the same
      guards; when the page's own process ends, the page is loaded again.
      The page then says the window was started again and that a job that
      was open is gone. Three restarts within a minute are the last; then
      a message box says so and the app closes. The three COM calls need
      `unsafe`, allowed in two blocks of `webview.rs` alone; the shell's
      lints are written out, with `unsafe_code = "deny"`, and held to the
      workspace's.
      The interface's tests had stopped reading `docs/app-commands.md`
      whenever it was edited: Vite checks an import's address with its
      `?raw` still on, which an allowance for one file never matches, and
      only its cache had hidden that. `tests/commands.test.ts` now reads the
      document from the disk, and Vite is allowed nothing outside `app/`.
- [x] **2. A picture dropped on the window is opened** (decision 30). Tauri
      hears the drop on the Rust side (`app/src-tauri/src/dropped.rs`),
      which judges it by its first bytes: one PNG or JPEG goes to the page,
      which opens it with `source_open` as if it had been chosen; anything
      else is refused in a sentence, the reader's own for a file of another
      kind. A drop takes the owner to the job's first step, and waits there
      for a kind of source that starts from a picture if the job has none.
      While files are held over the window, it says a picture can be
      dropped. The page also refuses any drop that reaches it, as a
      backstop. The smoke test drops real files on the window from the
      system (`tests/smoke/drop.ps1`, which moves the mouse for a moment
      and puts it back).
- [x] **3. The calibration card is found in a photo** (decision 31).
      `ember_trace::marks` finds a card by its four corner squares, the
      top-left one larger, reusing the page finder's hull, corners,
      projection and edge measurement: marks are pixels darker (or
      lighter) than the mean round them by a share of it, tried at three
      depths; squares of marks are matched four at a time, the map from
      the card fixed by their middles and checked against the card's own
      solid and bare places; each side is then measured along the outer
      edges of its two squares to a fraction of a pixel. However the card
      is turned in the photo, its larger square's corner comes first, so
      the read-back never has to turn it. `ember_job::calibration` finds
      the grey ramp from its ticket and reads it within given corners;
      `emberline-cli sim read --find-card` does both. In the app the photo
      stays open, the card's corners are shown on it, the larger handle on
      the larger square, and any can be dragged before it is read; a card
      that is not found starts from corners a little inside the photo's.
      The trace workspace's corner handles are now the same component.
      The photographed fixtures: `paper::photograph_over` lays the
      material on any desk, and `paper::busy_desk` draws one of wood
      grain and scattered dark and light shapes.
- [x] **4. The fonts installed on the computer are offered** (decision 32).
      A new crate, `emberline-fonts`, outside the engine and with no
      dependency, searches the system's font folders (on Windows the
      `Fonts` folder and the per-person one under `LOCALAPPDATA`; the
      usual ones on a Mac and on Linux) and reads every file through
      `ember-text`'s parser into a catalogue, `ember_text::installed`:
      each face of a collection is offered, a variable font once, at the
      regular weight; a bitmap, Type 1 or web font, or a file the parser
      refuses, is listed with the reason. A draft records an installed font
      by its family and style (`{"family": …, "style": …}`) where a bundled
      one is still its id, so older drafts read as they were; the job is
      handed the computer's fonts (`Inputs::fonts`), and where the font is
      missing the check says so on `text.font`, naming it, and nothing is
      exported. In the app the bundled fonts are listed first, the
      installed ones after, the search runs away from the window's thread
      the first time it is wanted (2.8 s here from a cold disk, 0.16 s
      after), a font missing on this computer shows as "(not on this
      computer)" with the engine's problem under it, and the files that
      cannot be used can be opened out. On the command line `text fonts
      --installed` lists them, and `--font` takes an installed font's
      name when it is not a bundled one's.
- [x] **5. iPhone photos (HEIC) are read** (decision 33). Three options
      were compared and the owner chose `heic-rs`, a decoder in Rust with
      no dependencies of its own, in `ember-import`. A HEIC is told by its
      brands, read in one picture or in tiles, at 8 bits or 10 (which come
      out as 16), with alpha; its turns and mirrors are applied in the
      reader's one pass, in the file's order, and reported as an Exif
      orientation, while its Exif tag is not applied a second time; a crop
      is applied by the decoder. Only the photo is read, not the thumbnail,
      depth map or gain map. An ICC profile or the `nclx` code points give
      the colour profile, so an iPhone's photo gets the Display P3 note its
      JPEGs get. `ember_import::format_of` tells a file's kind from its
      first bytes, and the drop now judges files with it. The fixtures
      write HEIC themselves, the pictures in HEVC's PCM mode
      (`ember_fixtures::heic`, `hevc`), checked against Windows' own
      decoder; `testdata/fixtures/phone/photo.heic` is kept as written and
      checked byte for byte. The command line, the file dialog, the drop
      and the page's words all name HEIC; the page says an iPhone's photo
      was stood up "as the file asks". A 12-megapixel iPhone photo opens in
      0.18 s and 2.03 times its size in memory.

### How to test it

```
cargo test -p emberline-app webview     # what is done for each kind of process, and the limit
cargo test -p emberline-app lints       # the lints, and where unsafe is allowed
cargo test -p emberline-app drop        # what a drop opens and what it refuses
cargo test -p ember-trace marks         # the card found, every way
cargo test -p ember-job photographed    # the grey ramp found and read
cargo test -p emberline-cli --test sim  # sim read --find-card
cargo test --release -p ember-trace --test card -- --ignored   # 12 megapixels within 3 s, twice
cargo test -p ember-text installed      # the catalogue: collections, variable fonts, refusals
cargo test -p emberline-fonts           # the folders, the search, a font read when used
cargo test -p ember-job fonts           # a draft's font, set where installed and named where not
cargo test -p emberline-cli installed   # text fonts --installed, --font by name, a job's missing font
cargo run -p emberline-cli -- text fonts --installed   # this computer's own fonts
cargo test -p ember-import heic         # every kind of HEIC, the turns, colour, damage, fingerprints
cargo test -p ember-fixtures heic       # the HEIC writer, and the HEVC beneath it
cargo test -p emberline-cli --test import   # import of an iPhone's HEIC
cargo test --release -p ember-import --test budget_heic -- --ignored   # 12 megapixels within 2 s
cargo run -p emberline-cli -- import testdata/fixtures/phone/photo.heic
cd app && npm test && npm run smoke     # the notice, the drop; the real app, crashed twice on purpose and dropped on
```

By hand: drag a PNG or a JPEG from Explorer onto the window on any screen
(the job opens with it), then a text file, two files and a folder (each is
refused in a sentence). Open a few of your own iPhone photos, dropped and
through "Choose a picture…": one taken upright, one on its side, a portrait
with depth, and an HDR one if the phone takes them; each should open the
right way up, say "HEIC" and "Stood upright, as the file asks" where it
was turned, and look as it does on the phone. Write the grey ramp, burn
it, photograph it on the desk at an angle and choose the photo under
Calibration: the
corners should sit on the card's, the filled handle on the larger square.
Start a text job and open the font list: the bundled fonts, then this
computer's (Segoe Script, Bahnschrift as a variable font, each face of
Cambria's collection); set a name in one and export it. Then run
`emberline-cli job report` on a draft naming a font this computer lacks.

### Testing checklist

| What | Tested by |
|---|---|
| The browser process ending makes a new window, the page's own a reload, any other nothing; each kind is WebView2's number for it | `webview::tests::the_browser_ending_makes_a_new_window_and_the_page_ending_a_reload`, `what_webview2_recovers_by_itself_is_left_to_it_and_not_counted`, `each_kind_of_process_is_named_as_webview2_numbers_it`, `the_numbers_are_webview2s_own` |
| Three restarts within a minute are the last, and the app gives up once, whatever ends after; restarts a minute apart go on; giving up says why | `webview::tests::three_restarts_within_a_minute_are_the_last`, `restarts_a_minute_apart_go_on_for_as_long_as_needed`, `giving_up_says_why_plainly` |
| The shell's lints are the workspace's but for `unsafe_code`, which is allowed in the two blocks of the Windows listener alone | `lib.rs` `the_lints_are_the_workspaces_but_for_the_one_about_unsafe_code`, `unsafe_code_is_allowed_for_webview2_alone` |
| `app_info` counts the restarts; the page says the window was started again and the job was lost, with the count past one | `lib.rs` `app_info_reports_the_engine`; `app/tests/app.test.tsx`, "says when the window was started again…" |
| In the real app: the page's process ended is loaded again, the browser's ended makes the window again in the same process, with the proxy that leads nowhere, and the new window still refuses to leave and closes the app | `app/tests/smoke/launch.mjs`, "A web view that ends" |
| A navigation refusal that ends the web view (decision 17) is met by the window coming back, and the attempt is made again in it | `launch.mjs`, "No way out", the last two checks |
| A drop is judged by its first bytes: a PNG, a JPEG or a HEIC opens by its path whatever its name, exactly the files the reader reads; another kind is refused in the reader's words, a large one from its first bytes; one file at a time, no folders, a missing file named | `dropped::tests` (all seven) |
| The window keeps Tauri's own handling of drops, so the web view is handed none, and listens for them | `lib.rs` `a_drop_on_the_window_is_heard_here_and_never_by_the_web_view` |
| The page opens a dropped picture in a job that starts from one; takes the owner to the job from any screen; keeps the picture until a kind that starts from a picture is chosen; shows a refusal; says files can be dropped while they are held over it; does not listen in a plain browser | `app/tests/job.test.tsx`, "a picture dropped on the window" |
| The page itself takes any file dragged over it and loads nothing, from its first moment | `app/tests/stay.test.ts`, "a file dropped on the page" |
| In the real app, files dropped from the system: an HTML page is refused by name and nothing is loaded or asked for; the notice shows while it is held; a PNG is opened by the engine | `launch.mjs`, "No way out", the four checks after the window |
| A marked card is found to a fraction of a pixel nearly square on, and within a pixel or so at an angle, steeply slanted, in light that falls off to a third, turned a quarter, a half, three quarters and an eighth, on three busy desks, cut flush on a darker desk and on a material that burns light; nothing is found on a busy desk alone, with a corner square off the photo, or for a card that cannot be looked for | `ember-trace` `marks::tests` |
| A 12-megapixel phone photo of a card is searched within 3 s: on a busy desk (0.05 s here), and on a cloth of dark squares in the card's own proportions (0.19 s) | `ember-trace` `tests/card.rs`, `perf_a_card_in_a_phone_photo_is_found_within_its_budget`, `perf_a_card_on_a_cloth_of_squares_like_its_own_is_found_within_its_budget` |
| The real grey ramp, burned and photographed at an angle, in uneven light, upside down, on end and on busy desks, is found within a pixel and reads as its true corners read it, never upside down; a photo without it finds nothing; only the grey ramp is looked for | `ember-job` `calibration::tests::photographed` |
| `sim read --find-card` finds a card cut flush on a grey desk within a pixel, reads it as the given corners do, says where in words and under `--json`; no card is refused naming `--corners`; finding and giving corners together is refused | `emberline-cli` `tests/sim.rs`, `a_burned_ramp_read_back_yields_the_tone_curve_the_preview_predicts` |
| The app finds the card when the photo is chosen and shows its corners, the first larger; reads within them only when asked; a dragged corner is read where it was left, and finding again puts it back; the photo stays open until another is chosen or the screen is left; no card found asks for the corners by hand | `app/tests/calibration.test.tsx`, "reading a ramp back" |
| A font file offers its family and style; a collection each of its faces; a variable font once, at the regular weight, and is set there; a file that does not read is listed with the reason, and bitmap, Type 1 and web fonts by their names; the same font twice is offered once; a font is found by its full name or its family | `ember-text` `installed::tests` |
| A collection is put together from single fonts for the tests | `ember-fixtures` `font_files::tests` |
| The folders are searched to depth, a folder given twice once; what is not a font is passed over; a file too large is refused; a font's file is read when it is first used, and once; each kind of computer has its folders | `emberline-fonts` (all five) |
| A draft's font is a bundled id or an installed font's family and style, in JSON; an installed font is set where it is installed, and where it is not the font is named and the person told what to do | `ember-job` `fonts::tests` |
| A job in an installed font is checked, exported and set as a batch sheet where the font is; elsewhere the check names the font on `text.font` and nothing is made | `ember-job` `tests/whole.rs`, `a_job_in_an_installed_font_is_set_where_the_font_is_and_named_where_it_is_not` |
| `text fonts --installed` lists the installed fonts, a collection's second face by its number, and the files refused with the reason, in words and in JSON; a computer with none says so; `--font` sets and describes an installed font by name; a name neither bundled nor installed says where to look | `emberline-cli` `tests/text.rs`, `the_fonts_installed_on_the_computer_are_listed_with_what_cannot_be_used`, `text_is_set_in_an_installed_font_by_its_name` |
| A draft naming an installed font reports ready and exports where it is installed, and names it, exporting nothing, where it is not | `emberline-cli` `tests/job.rs`, `a_draft_set_in_an_installed_font_says_so_where_the_font_is_missing` |
| A HEIC is read in one picture or tiles, at 8 bits and 10 (as 16, white at the top), with alpha, with no colour stated; a crop shows only what it keeps | `ember-import` `tests::heics_of_every_kind_are_read`, `ten_bits_are_read_as_sixteen`, `a_heic_that_crops_shows_only_what_it_keeps` |
| Every turn and mirror, and orders that matter, give the picture written and report the orientation that turns the stored one into it, all eight met; an iPhone's photo is turned once, though its Exif tag says the same, and its thumbnail, depth and gain map are left alone | `ember-import` `tests::every_turn_and_mirror_is_applied_in_order_and_reported`, `an_iphone_photo_is_stood_up_once_and_the_rest_of_the_file_is_left_alone` |
| An ICC profile wins over the code points; the code points alone are read; none, and "unspecified", are none; a profile on a grid is found | `ember-import` `tests::what_a_heic_says_of_its_colour_is_reported` |
| A HEIC cut short, damaged at random, with an essential property not known, or claiming an enormous size is refused plainly, never a crash | `ember-import` `tests::a_damaged_heic_is_refused_plainly`, `damaged_files_are_read_or_refused_and_never_crash`, `a_heic_with_a_property_that_cannot_be_acted_on_is_refused`, `a_heic_that_claims_an_enormous_size_is_refused_before_it_is_opened` |
| A decoded HEIC is the same bytes on every platform | `ember-import` `tests::a_decoded_heic_is_the_same_bytes_everywhere` |
| A file's kind is told from its first bytes; AVIF and other media are not taken for HEIC, and are named | `ember-import` `tests::the_kind_of_a_file_is_told_from_its_first_bytes`, `a_file_that_is_neither_is_named_for_what_it_is` |
| A 12-megapixel iPhone HEIC opens within 2 s and 2.5 times its size; a small one within the memory budget in every run | `ember-import` `tests/budget_heic.rs` |
| The writer's files: the HEVC bitstream and its arithmetic coder, the container's boxes, turns undone, tiles, alpha, colour | `ember-fixtures` `hevc::tests`, `heic::tests` |
| A file kept as a camera writes it is written and checked byte for byte, and listed in the manifest | `ember-fixtures` `store::tests` |
| `import` reads an iPhone's HEIC upright, says the file asked for the turn, notes Display P3, and reports `heic` under `--json`; AVIF is refused by name, a HEIC cut short as damaged | `emberline-cli` `tests/import.rs`, `an_iphone_photo_is_read_upright`, `a_file_that_is_not_a_picture_is_a_failure_that_says_what_it_is` |
| The page names HEIC, opens an iPhone's photo and says the file asked for the turn; a raw file is refused in the reader's words | `app/tests/job.test.tsx`, "opens an iPhone's own photo…", "shows the reader's refusal…" |
| In the real app, an iPhone's HEIC dropped from the system opens upright | `launch.mjs`, "No way out", "an iPhone's HEIC dropped on the window is opened upright" |
| `fonts_list` gives the bundled fonts first, then the installed ones with what a draft records of each, and the refused files | `emberline-app` `job::tests::the_bundled_fonts_come_first_then_the_installed_ones` |
| The text workspace lists bundled and installed fonts apart, records an installed one by family and style and a bundled one by id, says an installed one may not be elsewhere, lists the files that cannot be used; a font missing here is shown as such with the engine's problem, until another is chosen | `app/tests/adjust.test.tsx`, "the text workspace" |

## A Studio project file (`.xcs`)

Approved by the owner on 2026-12-11 (decision 34). The proposal is
[`docs/xcs-proposal.md`](docs/xcs-proposal.md); the facts it rests on are in
[`docs/xtool-facts.md`](docs/xtool-facts.md), "Studio's project files (.xcs
and .xs)".

### Done

- The research and the proposal (pull request #23). No code.

### Next

1. **The owner** saves samples A to G on his Studio
   (`xcs-proposal.md` section 8) and says where they are.
2. The session checks them for a PC name, a serial number and account
   details (section 8, "The check before they are kept"), then commits them
   under `testdata/xtool/` and moves what they show in `xtool-facts.md` from
   inferred to checked.
3. The writer for flat jobs on the blue module, with its read-back, contract
   test, golden files and `job export --xcs`, then the infrared module, then
   the rotary, each gated on its samples (`xcs-proposal.md` section 10).
   Each step adds its lines to a testing checklist here, with the owner's
   check of section 5.

## Subject isolation (brief 4.2)

Asked for by the owner on 2026-12-11, on the branch `subject-isolation`:
the subject of a photo, a person, a pet or an object, separated from its
background so that only it is engraved. It runs on the computer, with no
network, nothing downloaded and no learned model; decision 35 has the
method, the papers it is written from, and what changed where.

### Done

- [x] **The engine** (`ember_photo::subject`): a graph-cut segmentation
      seeded by a box (GrabCut), a first guess where no box is given, the
      border cut again at the mask's size, and a soft edge that keeps
      strands of hair in part. Marks of what to keep and what to remove
      are never overruled. Where nothing can be told apart, nothing is
      found, and it says so.
- [x] **Scenes with a known subject** (`ember_fixtures::subject`): a figure
      in front of crowded shelves, a portrait with strands of hair, and a
      tan dog on a carpet of nearly its own colour, each with its true
      mask and a score of a found mask against it. Three are kept as
      fixtures under `testdata/fixtures/subject/`.
- [x] **Part of the job** (`ember_job::subject`): the found subject is
      `photo.subject` in the draft, mask and all, and is saved with it.
      The brush's strokes are laid over it. A subject looked for and not
      found is a problem the check reports, and nothing is exported.
- [x] **The command line**: `photo convert|preview --isolate`, with
      `--isolate-box` and `--isolate-mask`; `job subject`, which finds a
      draft's subject, in a box or by guessing, or forgets it; and
      `job preview --stage subject`.
- [x] **The app**: the photo workspace finds the subject, shows it over
      the original with the rest shaded, takes a box drawn round it, and
      has it looked for again after each stroke of the keep and leave-out
      brushes. One new command, `subject_find`.

### How to test it

```text
cargo test -p ember-photo subject
cargo test -p ember-photo --release --test subject_budget -- --ignored
cargo test -p ember-job subject
cargo test -p emberline-cli --test photo isolate
cargo test -p emberline-cli --test job subject
cargo test -p emberline-app subject
```

and in `app/`, `npm test` and `npm run smoke`, which finds the subject
of `subject/portrait.png` in the running app.

By hand, on the three kept pictures (pass a box as left,top,width,height
in the photo's pixels):

```text
emberline-cli photo preview testdata/fixtures/subject/portrait.png --isolate --isolate-mask mask.png -o out.png
emberline-cli photo preview testdata/fixtures/subject/figure.png --isolate --isolate-box 90,35,215,450 --isolate-mask mask.png -o out.png
emberline-cli photo preview testdata/fixtures/subject/pale-dog.png --isolate --isolate-box 125,85,300,255 --isolate-mask mask.png -o out.png
```

The first is found without help. The second, left to the guess, gives
part of the figure; with the box, the whole figure and a book of the
shirt's colour beside it. The third gives nothing without a box, and says
so; with one, the dog in outline. In the app, the same pictures: Adjust,
"Find the subject", "Draw a box round it", then the brushes.

### Testing checklist

| What | Tested by |
|---|---|
| A figure in front of crowded shelves is kept whole inside a box (over 99%), with under 4.5% of the background | `ember-photo` `subject::tests::a_figure_is_cut_from_a_busy_background_inside_a_box` |
| Strokes of the brush put right what the box left wrong: one to six strokes to over 97.5% overlap | `subject::tests::strokes_of_the_brush_put_right_what_the_box_left_wrong` |
| Strands of hair are kept, and the gaps between them are not (hair-like fine edges) | `subject::tests::strands_of_hair_are_kept_and_the_gaps_between_them_are_not` |
| A subject nearly the colour of its background is found in a box (low contrast) | `subject::tests::a_subject_nearly_the_colour_of_its_background_is_found_in_a_box` |
| With no box, a portrait is found whole, down to the bottom of the picture; on the two hard scenes the guess is a start or nothing, never the surroundings | `subject::tests::a_portrait_is_found_with_no_box_at_all`, `a_guess_on_a_hard_picture_is_a_start_or_nothing`, `a_picture_with_nothing_in_it_has_no_subject` |
| A box drawn just short of the picture's bottom does not cost a portrait its jacket; only what is under such a box teaches nothing | `subject::tests::a_box_drawn_just_short_of_the_pictures_bottom_does_not_cost_the_subject_its_colours`, `only_what_is_under_a_box_that_stops_near_the_pictures_bottom_teaches_nothing` |
| Marks are kept exactly, and a mark outside the box makes the box larger; a box that is none is refused; a found box handed back is the same box | `subject::tests::marks_are_kept_exactly_and_a_mark_outside_the_box_makes_the_box_larger`, `a_box_that_is_no_box_is_refused`, `a_box_that_was_found_is_the_same_box_when_handed_back` |
| Every layout of picture is taken; what is already clear is background; the mask is the picture's shape, at most 1024 on its longer side | `subject::tests::every_layout_of_picture_is_taken_and_a_small_one_has_a_mask_its_own_size`, `what_is_already_clear_in_the_picture_is_background`, `the_mask_is_the_longest_side_allowed_and_the_pictures_shape` |
| The mask is the same on any number of threads | `subject::tests::the_mask_is_the_same_on_any_number_of_threads` |
| The parts: the minimum cut against every way to divide a small grid, the mixtures, the reduced picture, the summed areas, the soft edge, the guess, the cut | the tests in `subject/maxflow.rs`, `mixture.rs`, `small.rs`, `area.rs`, `edge.rs`, `guess.rs`, `cut.rs` |
| A 12-megapixel photo's subject is found within 10 s and 160 MB (0.23 s and 97 MB here); a small one within its memory in every run | `ember-photo` `tests/subject_budget.rs`, `perf_the_subject_of_a_12_megapixel_photo_is_found_within_its_budget`, `finding_a_subject_holds_no_more_than_its_two_small_pictures_and_a_graph` |
| The scenes are the same every time, their subjects inside their boxes, and a mask is scored against the truth | `ember-fixtures` `subject::tests` |
| The kept fixtures of a subject say where it is | `ember-fixtures` `catalog::tests::artwork_fixtures_match_their_truth_in_size_and_are_valid`, `tests/committed.rs` |
| A subject is found and kept as the draft keeps it; the found mask with the brush laid over it is what is engraved; the brush tells the search what is subject; nothing found is empty until something is brushed in; a mask that does not read says where | `ember-job` `subject::tests` |
| A photo's subject is found, kept with the job, shown alone and engraved alone; one not found, or that does not read, is a problem and nothing is exported | `ember-job` `tests/whole.rs`, `a_photos_subject_is_found_kept_with_the_job_and_engraved_alone`, `a_subject_that_was_not_found_or_does_not_read_is_a_problem_and_nothing_is_exported` |
| `photo --isolate` engraves the subject alone and writes what it found; says what it cannot do and writes nothing; the box is four numbers | `emberline-cli` `tests/photo.rs`, `isolate_engraves_the_subject_alone_and_writes_what_it_found`, `isolate_says_what_it_cannot_do_and_writes_nothing`; `commands::photo::tests` |
| `job subject` finds a draft's subject, keeps it, shows it and forgets it | `emberline-cli` `tests/job.rs`, `a_photo_drafts_subject_is_found_kept_shown_and_forgotten` |
| `subject_find` answers for an open picture, its answer is what the check and the `subject` stage take, a found box handed back finds the same, and a box off the picture or a picture not open is refused | `emberline-app` `job::tests::a_photos_subject_is_found_goes_into_the_draft_and_is_shown` |
| The photo workspace has the engine find the subject, keeps it in the draft and shows it over the original; looks inside a box drawn round it; has it looked for again when the brush changes; says where none is found and why a search failed | `app/tests/adjust.test.tsx`, "the photo workspace" |
| The commands document, the interface and the test double name the same commands, `subject_find` among the long ones | `app/tests/commands.test.ts`; `emberline-app` `every_documented_command_is_answered` |
| In the real app, a portrait's subject is found with no help and in a box drawn with the mouse, and is drawn alone over the shaded original | `app/tests/smoke/launch.mjs`, "A job" |

### For the owner

1. **Try it on real photographs.** Everything above is measured on drawn
   scenes. A real portrait against a wall should be found without help; a
   person in a room, or a pet on a carpet of its own colour, will need the
   box, and often the brush. If that is too much work on the photos you
   mean to engrave, say so: the next step would be a learned model, which
   decision 35 says the price of, and which needs your leave.
2. **The fixture catalog is shared** and gained a family, `subject/`.

## Web spike (research, branch `web-spike`)

Could the engine run in a browser, as WebAssembly, beside the desktop app?
A research spike, not a feature: [`docs/web-spike.md`](docs/web-spike.md)
has the findings, the measurements and a recommendation (build it later).
Everything it built is in `spikes/web/`, its own Cargo workspace, which no
CI job runs and nothing ships; [`spikes/web/README.md`](spikes/web/README.md)
says how to build and run it. The spike changed no existing code.

### Done

- [x] The spike and its findings.
- [x] A CI job, `wasm`, that builds the nine engine crates for
      `wasm32-unknown-unknown` whenever an engine crate or anything shared
      changes, and is folded into "CI result" (asked for by the owner on
      2026-12-11; decision 36). A build only: it runs nothing in a browser
      and compares no bytes.

### How to test it

In Git Bash, from the repository's root:

```bash
rustup target add wasm32-unknown-unknown
bash .github/scripts/changed-areas.sh --self-test
cargo build --target wasm32-unknown-unknown $(bash .github/scripts/changed-areas.sh --wasm-packages)
```

### Testing checklist

| What | Where |
|---|---|
| An engine crate or anything shared runs the wasm job; the command line, the fixture generator, `emberline-fonts`, the test data, the app, the spike and the documents do not | `changed-areas.sh --self-test` |
| The job builds the crates the wasm rule names, and fails, naming the line, if the build compiled a workspace crate the rule does not name; every crate on the line exists | `changed-areas.sh --self-test`, `--wasm-built` examples |
| "CI result" fails when the wasm job was wanted and did not succeed, or ran when it was not wanted | `.github/workflows/ci.yml`, the `result` job |

### Not done

- Checking a golden job's bytes in WebAssembly in CI. The spike found them
  equal by hand (`spikes/web/bench/`); doing it in CI needs the page or a
  WebAssembly runner, which was not asked for.

## Phase 3 — the real-world loop (needs the laser)

Calibration import in Studio, burn the cards, read them back, one real job
per material family, and fix what the real world disagrees with.
[`docs/first-burn.md`](docs/first-burn.md) has the steps, in order.

## Phase 4 — later

macOS build and signing, more machine profiles. (Automatic subject
isolation, which the brief lists here, is built: "Subject isolation",
above. Direct Studio project output was listed here; it is approved and has
a section of its own above.)

With the macOS build: a smoke test there, and the measurements of decision 17
(does the web view send a navigation's request before asking the app, and
does it make calls of its own?), with whatever they call for.
