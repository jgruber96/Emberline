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
| `render` | the reference rasterizer: fills with the non-zero rule, round-pen strokes |
| `ramps` | gradients, step wedges and patches with their values; `synthetic_photo` at any size |
| `paper` | a drawing "photographed": perspective, shadow, soft focus, noise |
| `rng`, `math` | repeatable random numbers, and sine and cosine that agree on every platform |
| `png_io` | read and write 8-bit grey and RGB PNG, for dumping a picture while debugging |

## Reproducible to the bit

A fixture must be identical on Windows, macOS and Linux, or CI could not
check the committed files. Nothing here uses the standard library's `sin`,
`cos`, `exp`, `ln` or `powf`, whose last bits vary by platform. Keep it that
way: use `rng::Rng` for randomness and `math::sin_cos` for rotation.

## Adding a fixture

During Phase 1, prefer building what a test needs inside that test from the
modules above: it needs no change here and no new committed file.

A fixture worth committing for everyone goes in `src/catalog.rs`: add an
entry to `ENTRIES` at the end of its family, write its build function, run
`cargo fixtures`, and commit the generator and the new image together. The
catalog is shared, so say so in the pull request.
