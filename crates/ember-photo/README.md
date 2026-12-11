# ember-photo

Continuous tone to laser dots (brief section 4.2): a photo in, the raster the
laser engraves out.

**Status: built** in Phase 1 by workstream 2 (branch `ws-photo`). What is
left for later phases is listed in `PLAN.md` under workstream 2.

## The pipeline

```text
picture ──▶ Source ──▶ the one resample ──▶ tone ──▶ burn ──▶ dither, or power
            linear      frame, warp,         on the   inversion,
            light       machine grid         grid     tone curve
```

| Step | Module | What it does |
|---|---|---|
| The picture in linear light | `source` | Crosses from the file's sRGB values through `Picture::luminance`. The picture's alpha channel, and a mask laid over it by hand, become its *coverage*: what is not covered is never engraved. |
| The frame | `frame` | Turn, crop and fit. It only says where each point of the design page falls in the picture. |
| **The one resample** | `resample` | Puts the picture on the machine grid: `interval.grid_size(warp.output_size())` pixels at exactly the line interval, each sampled at `warp.design_point` of its centre. Cropping, turning, sizing and the correction for a tumbler all happen here, once. |
| Tone | `tone` | Exposure, local contrast, contrast and sharpening, in linear light, on the machine grid. Sizes are millimetres on the piece. |
| Burn | `burn` | Luminance to mark (`BurnResult::mark_for_luminance`, with the owner's override of the inversion), then mark to burn (`ToneCurve::burn_for`): dot-gain compensation. |
| Dither | `dither` | Burn to dots, by any of ten methods; or `burn::power` for grayscale output. |
| All of it | `pipeline` | `process` in one call, `preview` for the screen, `Settings` as a document. |

```rust
use ember_core::geometry::Size;
use ember_core::job::Operation;
use ember_core::material::BurnResult;
use ember_core::raster::{Picture, Raster};
use ember_core::units::LineInterval;
use ember_core::warp::Identity;
use ember_photo::{Settings, Source, Target, process};

// A picture as `ember-import` reads it; here, a small grey ramp.
let picture = Picture::Gray8(Raster::from_fn(400, 300, |x, _| (x * 255 / 399) as u8)?);
let source = Source::new(&picture);

// What the job says: 125 lines per cm, dithered, on wood, no tone curve yet.
let target = Target {
    interval: LineInterval::offered(125)?,
    operation: Operation::DitherEngrave,
    burn_result: BurnResult::Dark,
    tone_curve: None,
};

// A flat job 40 mm wide: the warp is the identity.
let warp = Identity::new(Size::new(40.0, 30.0));
let raster = process(&source, &Settings::default(), &warp, &target)?;

assert_eq!((raster.size().width, raster.size().height), (500, 375));
assert_eq!(raster.pitch, target.interval);
# Ok::<(), ember_core::Error>(())
```

## What is exact about the resample

- The grid is the machine grid, snapped only by `LineInterval::grid_size`.
- A picture that is already on the grid passes through bit for bit.
- A flat tone stays exactly that tone at any size, turn or warp, and a
  steady ramp stays a steady ramp when enlarged or reduced by a whole number.
- A warp that changes nothing gives what `Identity` gives, bit for bit.
- Where the warp or the frame shows no part of the picture, the pixel is
  blank and is never burned.

The picture is weighed by the Catmull-Rom cubic kernel, stretched at every
pixel to that pixel's footprint in the picture, which is measured from the
warp and the frame. `resample`'s own documentation says why.

## The dither methods

| Method | Family |
|---|---|
| Floyd-Steinberg, Jarvis-Judice-Ninke, Stucki, Atkinson, Sierra | error diffusion, each kernel from its published table, walked back and forth, started 32 rows above every top edge |
| Bayer | ordered, matrix of side 2, 4, 8 or 16 |
| Blue noise | a 256 x 256 threshold mask made by the void-and-cluster method (Ulichney, 1993) |
| Halftone lines, halftone dots | a screen at a chosen angle and fineness, laid out on the piece in millimetres |
| Threshold | none: for art that is already black and white |

Every method: a pixel asked for no burn is never burned and one asked for
full burn always is; the same input and seed give the same dots on every
platform and on any number of threads; and the share of pixels burned over a
region is the burn asked for there, within a tolerance the tests measure
(Atkinson, which by design passes on only three quarters of the error, keeps
tone only in the middle of the scale).

## Interfaces

- In: an `ember_core::raster::Picture`; a `Warp` (`Identity` for a flat job);
  and from the job its raster layer's `line_interval_mm`, `operation` and
  `tone_curve`, and its material's `burn_result` (`Target::from_job`).
- Out: `ember_core::raster::BurnRaster`: `true` or 255 is laser on, and the
  pitch is the line interval.
- The photo's own settings are `Settings`, a JSON document
  (`emberline.photo-settings`): `frame`, `tone`, `inversion`, `dither`.
- Nothing here opens or writes a file, and nothing prints.

## The subject alone

`subject::isolate` separates the subject of a photo, a person, a pet or an
object, from what is behind it, and returns a mask for `Source::with_mask`:
what the mask leaves out is never burned. It is given the picture and,
optionally, a box round the subject and marks of what to keep and what to
remove; with no box it guesses one.

```rust
use ember_core::raster::{Picture, RgbImage};
use ember_photo::Source;
use ember_photo::subject::{Hints, Region, isolate};

# fn main() -> ember_core::Result<()> {
// A dark square in the middle of a light picture.
let picture = Picture::Rgb8(RgbImage::from_fn(96, 96, |x, y| {
    if (32..64).contains(&x) && (32..64).contains(&y) { [40, 30, 20] } else { [200, 210, 220] }
})?);
let hints = Hints {
    region: Some(Region { x: 0.2, y: 0.2, width: 0.6, height: 0.6 }),
    marks: None,
};
let found = isolate(&picture, &hints)?;
assert_eq!(found.mask[(48, 48)], 255);
assert_eq!(found.mask[(8, 8)], 0);
let source = Source::new(&picture).with_mask(&found.coverage());
# let _ = source;
# Ok(())
# }
```

No model was trained for it and nothing is downloaded: it is published
methods written here from their papers, and it tells subject from background
by colour and by where the picture changes, not by knowing what a person is.

| Step | Module | From |
|---|---|---|
| A first guess, when no box is given | `subject::guess` | Wei, Wen, Zhu and Sun, "Geodesic Saliency Using Background Priors", 2012; Zhu, Liang, Wei and Sun, "Saliency Optimization from Robust Background Detection", 2014; Perazzi, Krähenbühl, Pritch and Hornung, "Saliency Filters", 2012; Cheng, Zhang, Mitra, Huang and Hu, "Global Contrast Based Salient Region Detection", 2011; Otsu, "A Threshold Selection Method from Gray-Level Histograms", 1979 |
| The cut, by turns with learning each side's colours | `subject::cut`, `subject::mixture` | Rother, Kolmogorov and Blake, "GrabCut: Interactive Foreground Extraction using Iterated Graph Cuts", 2004; Orchard and Bouman, "Color Quantization of Images", 1991 |
| The minimum cut | `subject::maxflow` | Boykov and Kolmogorov, "An Experimental Comparison of Min-Cut/Max-Flow Algorithms for Energy Minimization in Vision", 2004 |
| The border cut again at the mask's size | `subject::cut` | Lombaert, Sun, Grady and Xu, "A Multilevel Banded Graph Cuts Method for Fast Image Segmentation", 2005 |
| The soft edge, and fine strands | `subject::edge`, `subject::area` | He, Sun and Tang, "Guided Image Filtering", 2010; Crow, "Summed-Area Tables for Texture Mapping", 1984 |

The cut is made on the picture reduced to 512 pixels on its longer side and
the mask is at most 1024, so a 12-megapixel photo takes a quarter of a second
on the development PC (`tests/subject_budget.rs` holds it to 10 s and
160 MB). What to expect of it, measured on pictures with a known subject, is
in the module's own notes: a subject against a plain background is found
without help; in front of a crowded background, or one of its own colour, it
needs the box, and sometimes strokes of the brush.

Three such pictures are kept as fixtures to try it on,
`testdata/fixtures/subject/portrait.png`, `figure.png` and `pale-dog.png`:
left to itself the engine finds the first whole, part of the second, and
nothing in the third. With a box round the subject it finds the second
whole, with a book of the shirt's colour beside it, and the third in
outline, the gaps between the dog's legs filled in; strokes of the brush
are for those.

## Not in scope

Decoding image files (`ember-import`), writing PNG (`ember-export`), working
out the warp for an object (`ember-geom`), the burn preview and the
calibration cards (`ember-sim`), and anything with a user interface.

## From the command line

```text
emberline-cli photo convert photo.jpg -o photo.png --width 100 --material wood
emberline-cli photo convert photo.jpg -o photo.png --job job.json --settings look.json
emberline-cli photo preview photo.jpg -o preview.png --width 100 --sharpen 1
emberline-cli photo convert photo.jpg -o photo.png --width 100 --material wood --isolate
emberline-cli photo convert photo.jpg -o photo.png --width 100 --material wood --isolate --isolate-box 420,180,900,1400 --isolate-mask subject.png
emberline-cli photo methods
emberline-cli photo settings -o look.json
```

## Tests

`cargo test -p ember-photo` runs the property tests of brief section 7 and
the rest. The performance budget is `tests/budget.rs`: a 45-megapixel photo
to a 45-megapixel raster, run in a release build with
`cargo test --release -p ember-photo --test budget -- --ignored --nocapture`.

`pipeline::tests::the_raster_is_the_same_on_every_platform` pins the
fingerprint of the raster for every method. If the pipeline is changed on
purpose, that test fails and prints the new fingerprints to put in its
table; say in the commit why they changed.
