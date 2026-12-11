# Emberline — working rules for Claude Code

Emberline is a desktop app that turns a photo, drawing, logo or name into a
file that engraves well on the first try. It prepares artwork; xTool Studio
runs the laser. Read [`docs/brief.md`](docs/brief.md) in full before doing
anything: it is the specification. This file is the short list of rules and
conventions to work by. [`PLAN.md`](PLAN.md) says what is done and what is
next.

## The owner's rules (brief section 9)

1. **One feature branch per workstream.** Open a pull request to `main`; the
   owner merges. Never push to `main` directly.
2. **Keep `PLAN.md` current:** what is done, what is next, how to test it.
3. **Every feature ships with tests** and a line in the testing checklist in
   `PLAN.md`.
4. **Facts about xTool Studio or the S1 are looked up, not remembered.** When
   a file-format behaviour, layer handling or settings range matters, find it
   in xTool's current support documentation and record the source in
   [`docs/xtool-facts.md`](docs/xtool-facts.md) before code depends on it.
   That file also lists what is assumed and not yet sourced.
5. **Ask before adding any dependency** outside the plumbing categories of
   brief section 6: image decoding and encoding, font file parsing, PDF
   writing, argument parsing, JSON (`serde`, `serde_json`) and
   cross-platform maths (`libm`). Decision 15 in `docs/decisions.md` lists
   every dependency in use and why.
6. **No network calls in the shipped app. No analytics.**

## The quality bar

- Think the design through before writing code. Quality matters more than
  speed here.
- Run the full test suite before every commit (commands below).
- Never weaken or skip a test to make it pass. If a test is wrong, say why in
  the commit that changes it.
- Leave no stub or TODO without listing it in `PLAN.md`. `todo!()`,
  `unimplemented!()` and `dbg!()` fail the lint; a stub is an explicit error
  (`Error::unsupported`) that is listed.
- Before opening a pull request, review your own diff as a strict reviewer
  would, and fix what you find.

## Rules that come from the rest of the brief

- **The algorithms are written here** (section 6). Tracing, dithering, warping
  and the preview are the point of the project. Do not copy code from GPL
  projects, potrace in particular; implementing a published algorithm from
  its paper is fine, and say which paper.
- **Engine crates have no UI and no platform code.** They build and test on
  Windows, macOS and Linux, and they do not print.
- **The command line is a product.** Every engine feature is reachable from
  `emberline-cli`; that is what makes headless testing possible.
- **The interface holds no logic.** It calls the engine through Tauri
  commands and never reimplements anything.
- **Never ship an invented power or speed** (section 5). A built-in starting
  point comes from xTool's published settings, with the source beside the
  value; where nothing is published the field stays empty. `LaserSettings`
  makes this the only thing that can be expressed.
- **No third-party artwork in the repository** (section 7). Test images are
  drawn by `ember-fixtures`.
- **Appearance: two themes, each light and dark.** On 2026-12-10 the owner
  asked for a theme picker (issue #12), reversing the 2026-12-08 decision
  that there would be no theme options. Ember, neutral greys with one ember
  orange, is the default, with colours the owner chose from a mockup.
  Aurora, copied from Marklet (`docs/aurora-theme.md`), is the other
  choice. Light or dark is a separate choice. There are no accent presets
  (decision 27). Never invent a colour, write none outside
  `app/src/styles/theme.css`, and keep text at WCAG AA in every theme and
  mode; `app/tests/tokens.test.ts` checks it.
- **The app is kept off the network by five guards, and each is tested**
  (decision 17 in `docs/decisions.md`). Do not loosen the content security
  policy, the capabilities, the page's or the app's navigation guard, or the
  web view's arguments to make something work. The interface never links or
  navigates to anything outside the app. If a feature seems to need the
  network, stop and ask.

## Commands

Run from the repository root. The Rust toolchain is pinned in
`rust-toolchain.toml` and installs itself on first use.

| What | Command |
|---|---|
| Format | `cargo fmt --all` (CI checks with `--check`) |
| Lint the engine | `cargo clippy --all-targets -- -D warnings` |
| Test the engine | `cargo test` |
| Performance budgets | `cargo test --release --lib --bins --tests -- --ignored` |
| Docs build clean | `cargo doc --no-deps` with `RUSTDOCFLAGS=-D warnings` |
| Engine builds for the browser | `rustup target add wasm32-unknown-unknown` once, then `bash .github/scripts/changed-areas.sh --wasm-packages` gives the crates for `cargo build --target wasm32-unknown-unknown` (decision 36) |
| Regenerate fixtures | `cargo fixtures` (verify with `cargo fixtures --check`) |
| Regenerate golden jobs | `cargo golden` (verify with `cargo golden --check`) |
| Run the command line | `cargo run -p emberline-cli -- --help` |
| App: install | `npm ci` in `app/` |
| App: types, build, tests | `npm run build` and `npm test` in `app/` |
| App: lint and test the shell | `cargo clippy -p emberline-app --all-targets -- -D warnings` and `cargo test -p emberline-app` |
| App: run it | `npm run tauri dev` in `app/` |
| App: smoke test (Windows) | `npm run smoke` in `app/` |
| App: third-party notices | `npm run notices` in `app/` (verify with `-- --check`) |
| App: Windows installer | `npm run installer` in `app/` |

Plain `cargo test`, `cargo clippy` and `cargo build` act on the engine, the
command line and the fixture generator. The Tauri shell is in the workspace
but outside its default members; reach it with `-p emberline-app`. "The full
test suite" is the engine tests for an engine workstream, plus the app rows
above for anyone who touches `app/`.

## Layout

```
crates/ember-core       shared types; everything else depends on it
crates/ember-import     shared: reads PNG, JPEG and HEIC files into pictures
crates/ember-export     shared: writes SVG and PNG, and reads them back;
                        the job sheet as a PDF
crates/ember-trace      } the engine, built in Phase 1: trace, photo,
crates/ember-photo      } geometry, text, preview and calibration;
crates/ember-geom       } each has a README stating its scope and
crates/ember-text       } interfaces
crates/ember-sim        }
crates/ember-job        a whole job: the draft, its check, previews and
                        export, for the app and the command line
crates/ember-fixtures   test support: draws the fixtures; never shipped
crates/emberline-fonts  the fonts installed on the computer, for the command
                        line and the app; not engine: it searches folders
crates/emberline-cli    the command line; one file per subcommand, and
                        src/io.rs, the one place files are read and written
app/                    Tauri 2 + React + TypeScript shell
testdata/fixtures       generated test images (do not edit by hand)
docs/                   the brief, decisions, shared types, xTool facts, theme
```

## Working in parallel without collisions

A Phase 1 workstream touches only:

- its own crate under `crates/`;
- its subcommand, `crates/emberline-cli/src/commands/<name>.rs`, and that
  subcommand's tests, `crates/emberline-cli/tests/<name>.rs` (replace the
  stub and its stub tests);
- its own section of `PLAN.md`;
- test data: golden files under `testdata/golden/<crate>/`, and fixtures it
  adds (see below);
- documents the brief asks it to write under `docs/`.

**The shared code is `ember-core`, `ember-import`, `ember-export` and the
command line's `src/io.rs`. If you need a change to any of it, stop and
describe it** instead of making it: six sessions build on it at once.

**No workstream writes a reader or a writer of its own** (decision 23). A
subcommand reads its inputs and writes its outputs through
`crates/emberline-cli/src/io.rs`, and nowhere else:

| To read | Call | To write | Call |
|---|---|---|---|
| a photo, drawing or logo (PNG, JPEG) | `io::read_picture` | vector artwork, as SVG | `io::write_art` |
| vector artwork Emberline wrote | `io::read_art` | a raster for the laser, as PNG | `io::write_burn` |
| a raster for the laser Emberline wrote | `io::read_burn` | a preview or other picture, as PNG | `io::write_picture` |
| a job, a profile, any JSON document | `io::read_document` | a JSON document | `io::write_document` |
| a list of names, any plain text | `io::read_text` | | |

Each writer returns what it wrote; hand the list to `io::report`, which
prints it as text or under `--json`. No writer will write onto a file that
was read; check `io::keep_apart(input, output)` first all the same, so the
slip is reported before the work is done. Print text for a person with
`context::print_text`, and say what they should know that is not the result
with `Context::note`. The `import` and `export` subcommands show all of it
in use. Engine crates never open or write a file: they take and return the
types in `ember-core`.

Test images: build what a test needs from the `ember-fixtures` library inside
your own tests whenever you can; it is already a dev-dependency of every
engine crate, and that way no shared file is touched. You may add a fixture
to the committed set (`crates/ember-fixtures/README.md` says how). Another
workstream may do the same, so expect a small conflict in `catalog.rs` and
`manifest.json`: keep both entries, run `cargo fixtures`, and commit.

Dependencies you have been allowed to add go in your own crate's
`Cargo.toml`, not the root's. `Cargo.lock` will conflict when two branches
add dependencies; resolve it by taking `main`'s copy and running
`cargo check`, never by hand.

## Conventions set in Phase 0

`docs/shared-types.md` is the reference; `docs/decisions.md` has the reasons.

- **Units.** Physical quantities are millimetres: `Mm` for scalars at API
  boundaries, bare `f64` millimetres for path coordinates. Angles at
  boundaries are degrees.
- **Axes.** `x` right, `y` down, for rasters and vectors alike. A raster row
  is one laser scan line.
- **The machine grid.** A raster for the machine has a pixel pitch equal to
  its layer's line interval. Snap sizes to the grid only through
  `LineInterval::pixel_count` / `grid_size`; never resample a `BurnRaster`.
- **Line intervals.** Emberline offers whole numbers of lines per cm from 10
  to 300 only (decision 20). Build an interval a person may choose with
  `LineInterval::offered` or list `all_offered`; check one you are handed
  with `check_offered`. `Job::validate` refuses any other.
- **Tone.** Luminance (the picture), mark (the material) and burn (what the
  laser is asked for) are three things, all in linear light; see
  `ember_core::tone`. Inversion for light-burning materials happens only in
  `BurnResult::mark_for_luminance`. In a `BurnRaster`, `true` or 255 means
  laser on.
- **Image values.** An image file's values are sRGB, not linear light. A
  file arrives as an `ember_core::raster::Picture`, upright; cross to linear
  light only through `ember_core::color` or `Picture::luminance`, so that
  every crate crosses the same way.
- **The warp.** Artwork for an object that is not flat is redrawn through an
  `ember_core::warp::Warp`: geometry implements it, the photo resample and
  vector artwork take one, and a flat job uses `Identity` (decision 21).
- **Do not laser.** `ember_core::safety` holds the list; show its warning
  wherever a material is named. It warns, it does not refuse, and a name
  that matches nothing has not been cleared (decision 22).
- **Vectors.** Lines and cubic Béziers only; filled layers use the non-zero
  winding rule, with holes running the opposite way to their outline. A
  vector layer and the job layer that holds its settings are paired by name.
  Studio fills by the even-odd rule, so `svg::write` welds every filled
  layer and the file has no overlaps (decision 28); artwork may overlap,
  and nothing else needs to weld it.
- **JSON.** `snake_case` keys; a key ending in `_mm` holds millimetres;
  unknown keys are an error. Files use the wrapper in `ember_core::json`.
- **Errors.** Return `ember_core::Result`. Validation reports every problem
  at once, by field, through `Problems`. An I/O error always names its path.
  A file that is not the kind expected is `Error::Format`, and so is a
  picture, an SVG or a PNG that is damaged; a document (JSON) of the right
  kind with contents that do not read is `Error::Invalid`.
- **Reproducible output.** The same input must give the same bytes on
  Windows, macOS and Linux, or golden files cannot be checked in CI. The
  standard library's `sin`, `cos`, `exp`, `ln`, `powf` and friends differ in
  their last bits between platforms, so `cargo clippy` refuses them
  (`clippy.toml`) and names the `libm` function to use instead; add
  `libm = { workspace = true }` to your crate. See decision 10 in
  `docs/decisions.md`.
- **Performance budgets** are tests marked `#[ignore]` and named `perf_*`; CI
  runs them in a release build.
- **The product name** is written once in code, `ember_core::APP_NAME`.

## If the build misbehaves on this machine

`rustc` has twice crashed here mid-build with `STATUS_ACCESS_VIOLATION`. A
retry succeeds, but a crash can leave the incremental cache damaged, which
shows up as a link error about unresolved `anon.*.llvm.*` symbols. Fix:
`cargo clean -p <the crate that failed>`, then build again.

A release build has also failed here at the link step with `LNK1201` or
`LNK1104`, a file it could not write or open, with plenty of disk free.
Running the same command again has always succeeded.
