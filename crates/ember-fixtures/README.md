# ember-fixtures

Test support: draws Emberline's synthetic test images and knows the truth
about each one. It is never a dependency of shipped code.

The engine has to be provable without a laser and without third-party artwork
in the repository (brief section 7), so every test image comes from here.

## Two uses

**The committed fixtures.** `cargo fixtures` writes the catalog into
`testdata/fixtures`; `cargo fixtures --check` verifies it; `cargo fixtures
--list` describes it. See [`testdata/README.md`](../../testdata/README.md).

**A library for tests.** It is a dev-dependency of every engine crate.

```rust
use ember_fixtures::catalog;
use ember_fixtures::render::{rasterize, RasterizeOptions};

// A fixture and what is known about it.
let star = catalog::build("shapes/star")?;
let input = star.pixels.as_gray().unwrap();
let truth = star.truth.art.as_ref().unwrap();          // the exact star, in mm

// The round trip of brief section 7: trace, redraw, compare.
let traced: ember_core::vector::VectorArt = the_tracer_under_test(input);
let redrawn = rasterize(&traced, RasterizeOptions {
    pixels_per_mm: catalog::PIXELS_PER_MM,
    stroke_width_mm: 0.5,
})?;
```

| Module | What it gives a test |
|---|---|
| `catalog` | the committed fixtures by id, each with its `Truth` |
| `shapes` | circles, rectangles, stars, polygons, a blob, as exact `Contour`s |
| `font` | a small single-stroke font: text as pen strokes, the truth for centreline tracing |
| `render` | the reference rasterizer: fills with the non-zero rule, round-pen strokes; `fill_layer` fills a whole layer as one shape by either rule, even-odd being how xTool Studio fills |
| `ramps` | gradients, step wedges and patches with their values; `synthetic_photo` at any size |
| `paper` | a drawing "photographed": perspective, shadow, soft focus, noise |
| `subject` | photo-like scenes with a subject whose mask is known exactly, to score subject isolation against: a figure in front of crowded shelves, a portrait with strands of hair, a dog on a carpet of nearly its own colour |
| `rng`, `math` | repeatable random numbers, and sine and cosine that agree on every platform |
| `png_io` | read and write 8-bit grey and RGB PNG, for dumping a picture while debugging |
| `jpeg` | a JPEG file of any of these pictures, to test reading on: at a chosen quality (the block artifacts a tracer must cope with), with the colour subsampled or not, baseline or progressive, with restart markers, an orientation tag or an embedded colour profile |
| `heic` | a HEIC file of any of these pictures, as an iPhone writes it or otherwise: one picture or tiles, turned, mirrored or cropped, 8 or 10 bits, with alpha, a colour profile or `nclx` code points, Exif, a thumbnail, a depth map and a gain map. The pictures are coded in HEVC's PCM mode (`hevc.rs`), which stores the samples as they are |
| `alloc` | a counting allocator, for a test with a memory budget |

The JPEG and HEIC encoders are here because the repository holds no
third-party artwork: a test that needs a JPEG or a HEIC makes it from a
fixture. Every kind of HEIC the encoder writes was also opened by Windows'
own decoder when it was written (decision 33). It writes files;
reading them is `ember-import`, whose tests are what show the files are
sound. A test with a memory budget lives alone in its own file under
`tests/`, installs `alloc::Counting` as that program's allocator, and reads
the peak from it; `crates/ember-import/tests/budget.rs` is the pattern. The
counter is itself held to allocations of known size in `tests/alloc.rs`.

## Reproducible to the bit

A fixture must be identical on Windows, macOS and Linux, or CI could not
check the committed files. Nothing here uses the standard library's `sin`,
`cos`, `exp`, `ln` or `powf`, whose last bits vary by platform. Keep it that
way: use `rng::Rng` for randomness and `math::sin_cos` for rotation. The
workspace's `clippy.toml` refuses the standard functions outright.

## One `unsafe`

Everything that ships forbids `unsafe` code. An allocator cannot be written
without it, so this crate, which never ships, denies it instead and allows
the one implementation in `src/alloc.rs` by name. That is why its
`Cargo.toml` writes the workspace's lints out instead of inheriting them;
`tests/lints.rs` fails if the two drift apart, or if a second allowance
appears.

## Adding a fixture

During Phase 1, prefer building what a test needs inside that test from the
modules above: it needs no change here and no new committed file.

A fixture worth committing for everyone goes in `src/catalog.rs`: add an
entry to `ENTRIES` at the end of its family, write its build function, run
`cargo fixtures`, and commit the generator and the new image together. The
catalog is shared, so say so in the pull request.

A file a test must open as a camera writes it, not as a picture in a PNG,
goes in `ENCODED_FILES` in the same file: it is written as it is made and
checked byte for byte. `phone/photo.heic` is the one there now.
