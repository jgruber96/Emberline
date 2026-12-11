# The shared types

The vocabulary the six Phase 1 workstreams, the command line and the app
agree on, and the shared code around it. Once Phase 1 starts, changes to any
of it go through the owner, so this is the document to review first.

| Shared code | What it is |
|---|---|
| `crates/ember-core` | the types: everything below up to "Reading image files" |
| `crates/ember-import` | reads a PNG, a JPEG or a HEIC into a `Picture` |
| `crates/ember-export` | writes `VectorArt` as SVG and `BurnRaster` as PNG, and reads both back |
| `crates/emberline-cli/src/io.rs` | the one place the command line reads and writes files |

The rustdoc is the full reference (`cargo doc --no-deps --open`); this is the
map. Reasons are in [`decisions.md`](decisions.md).

To see the two main documents as files, and the two kinds of output:

```
cargo run -p emberline-cli -- profile show --json
cargo run -p emberline-cli -- job example
cargo run -p emberline-cli -- export calibration -o out/calibration
cargo run -p emberline-cli -- export check out/calibration/square-100mm.svg
```

## What Phase 0.5 changed

Phase 0's types were approved as they stood (decision 3). Phase 0.5 added to
them, and changed the behaviour of four things that were already there.

**Added to `ember-core`:**

| Addition | Section below |
|---|---|
| `LineInterval::offered`, `all_offered`, `offered_lines_per_cm`, `is_offered`, `nearest_offered`, `check_offered`, and the constant `OFFERED_LINES_PER_CM` | Units and the grid |
| `raster::Picture` (a file's pixels in any of eight layouts) and `LinearImage` | Pictures |
| `color::srgb16_to_linear`, `color::luminance16` | The tone chain |
| `warp::Warp` and `warp::Identity` | The warp |
| `safety`: `DO_NOT_LASER`, `SOURCES`, `check`, `Material::do_not_laser` | The do-not-laser list |

**Changed in `ember-core`:**

| What | Before | Now |
|---|---|---|
| `Job::validate` | accepted any line interval | refuses a layer whose interval is not a whole number of lines per cm from 10 to 300, and names the nearest that is |
| `LaserModule::spot_matched_interval` | the effective spot height exactly | the offered interval nearest to it: still 125 lines per cm for 0.08 mm; 167 for 0.06 mm; 300 for the infrared module's 0.03 mm |
| `VectorArt::validate` | forgave a path a millionth of a millimetre outside its page | forgives a thousandth, so that artwork survives the four decimals of an SVG |
| How a `LineInterval` prints | `0.06666666666666667 mm (150 lines/cm)` | `0.06667 mm (150 lines/cm)` |

No type lost a field, no JSON shape changed, and `Job::example()` still
describes the same job (its interval is now built with `offered(125)`, which
is the same 0.08 mm).

**New shared crates:** `ember-import`, and the part of `ember-export` that
was brought forward. **New rule for everyone:** the standard library's
`sin`, `cos`, `powf` and their kin are refused by `cargo clippy` in favour
of `libm` (decision 10).

## At a glance

| Module | Types | In one line |
|---|---|---|
| `units` | `Mm`, `Px`, `LineInterval` | lengths, the one place sizes are snapped to the machine grid, and the intervals Emberline offers |
| `geometry` | `Size`, `PixelSize` | a width and height, in millimetres or whole pixels |
| `machine` | `MachineProfile`, `LaserModule`, `SpotSize`, `SpotOrientation`, `LaserKind`, `Riser`, `Rotary`, `RotaryRange`, `RotaryMode`, `Unconfirmed` | the laser and its accessories, as editable data |
| `material` | `Material`, `MaterialFamily`, `BurnResult` | what is engraved, and whether a burn comes out light or dark |
| `safety` | `DoNotLaser`, `Source`, `DO_NOT_LASER`, `SOURCES`, `check` | materials not to laser, why, and who says so |
| `settings` | `LaserSettings`, `Setting<T>`, `SettingOrigin` | power, speed and passes, each optional and each with its origin |
| `tone` | `ToneCurve` | a material's measured response, burn to mark |
| `color` | `srgb_to_linear`, `srgb16_to_linear`, `linear_to_srgb`, `luminance`, `luminance16` | between the values in an image file and linear light |
| `object` | `ObjectShape` | flat, cylinder or tapered tumbler |
| `job` | `Job`, `JobLayer`, `Operation`, `SourceKind` | what is being engraved, on what, with which module, on which grid |
| `raster` | `Raster<P>`, `GrayImage`, `RgbImage`, `RgbaImage`, `BitImage`, `LinearImage`, `Picture`, `BurnRaster`, `BurnPixels` | pixel grids, a picture as read from a file, and the raster that goes to the machine |
| `vector` | `VectorArt`, `VectorLayer`, `Path`, `Contour`, `Segment`, `Point`, `Bounds` | paths in millimetres |
| `warp` | `Warp`, `Identity` | where the design goes on an object that is not flat |
| `json` | `Document` | the wrapper files are stored in |
| `error` | `Error`, `ErrorKind`, `Problem`, `Problems`, `Result` | one error type; validation that lists every problem |
| `id` | `ModuleId`, `MaterialId` | keys that survive a rename |

Also `APP_NAME` (the product's display name, written once) and
`ENGINE_VERSION`.

## Conventions

- **Units.** Millimetres. `Mm` wraps scalars at API boundaries; path
  coordinates are bare `f64` millimetres.
- **Axes.** `x` right, `y` down, origin top-left, for rasters and vectors.
- **JSON.** `snake_case`; the unit is in the key (`_mm`, `_mm_per_s`,
  `_percent`, `_w`, `_nm`); unknown keys are an error; enumerations are
  lower-case strings, and those with data are objects with a tag (`shape`,
  `kind`). A number read back is bit for bit the number written.
- **Validation** lists every problem at once, each addressed by field, such
  as `layers[0].settings.power_percent.value`.
- **Layers are paired by name.** A layer of vector artwork and the job layer
  that holds its settings have the same name, so a name is used once.
- **The same result on every platform.** Use `libm` for trigonometry,
  powers, exponentials and logarithms; `cargo clippy` refuses the standard
  library's.
- **Engine crates never open or write a file.** They take and return the
  types here; the command line and the app do the reading and writing, with
  `ember-import` and `ember-export`.

## Units and the grid

```rust
let interval = LineInterval::offered(125)?;               // 0.08 mm: 125 lines per cm
let grid = interval.grid_size(Size::new(100.0, 62.5))?;   // 1250 x 781 px
let engraved = interval.physical_size(grid);              // 100 x 62.48 mm
```

- `Mm` and `Px` are `f64` newtypes with arithmetic; `Px` may be fractional.
- `LineInterval` is always finite and positive (checked on construction and
  on reading JSON). It is the spacing of scan lines *and* the pixel pitch of
  the output raster.
- `pixel_count` rounds to the nearest line and refuses a length shorter than
  half a line. This is the only rounding to the grid anywhere.

### The intervals Emberline offers

Only whole numbers of lines per cm, from 10 to 300 (decision 20). The type
still holds any spacing, and `from_mm`, `from_lines_per_cm` and `from_dpi`
still build one; these say which are offered:

```rust
LineInterval::OFFERED_LINES_PER_CM          // 10..=300
LineInterval::offered(125)?                 // exactly 125 lines per cm; an error outside the range
LineInterval::all_offered()                 // all 291, coarsest first
interval.offered_lines_per_cm()             // Some(125), or None if it is not offered
interval.is_offered()
interval.nearest_offered()                  // 0.06 mm -> 167 lines per cm
interval.check_offered()?                   // an error that says which is nearest
```

- Anything that lets a person choose an interval builds it with `offered`
  or lists `all_offered`. Anything handed one checks it with
  `check_offered`.
- `Job::validate` is where the rule is enforced: a layer with any other
  interval is a problem at `layers[n].line_interval_mm`.
- An interval a few last bits away from a whole number, as 25.4 divided by
  254 DPI is from 0.1 mm, counts as that number and **is that number
  exactly**: `from_mm`, which every constructor and JSON go through, makes
  it so. Two offered intervals that print alike are equal and give the same
  grid.
- An interval prints to five decimals (`0.06667 mm (150 lines/cm)`), which
  is not enough to type it back. In a job file write it in full, as 10
  divided by the lines per cm (`0.06666666666666667`); a refusal names the
  nearest offered interval that way.
- Every offered interval is a whole number of pixels per metre, which is
  what a PNG can record. `ember-export` refuses to write a raster whose
  pitch is not.

## The machine profile

`MachineProfile::xtool_s1()` (also `Default`) is brief section 2, value for
value; a test pins each one.

| Brief | Field | Value |
|---|---|---|
| xTool S1, enclosed | `name`, `enclosed` | `"xTool S1"`, `true` |
| Working area | `working_area_mm`, `working_area_confirmed` | 498 x 319, `false` |
| Top speed | `top_speed_mm_per_s` | 600 |
| 42 mm without the riser | `max_object_height_mm` | 42 |
| Main module | `modules[0]` | id `blue-20w`, `blue_diode`, 20 W, spot 0.08 x 0.06, orientation `unconfirmed`, no wavelength (the brief gives none) |
| Second module | `modules[1]` | id `ir-2w`, `infrared`, 2 W, 1064 nm, spot 0.03 x 0.03 |
| Riser base | `riser` | 106 mm tall, 4 base plate positions, `opens_enclosure: true`, max object height 133.5 with `max_object_height_confirmed: false` |
| RA2 Pro | `rotary.modes` | roller 3–198, chuck 0–100, sphere 25–100, ring 11–70 mm |
| Control software | `control_software` | `"xTool Studio"` |

Behaviour that follows from the data:

- `LaserModule::effective_spot()` is 0.08 x 0.08 mm for the blue module until
  its orientation is confirmed, as the brief instructs; then 0.08 x 0.06 or
  0.06 x 0.08.
- `LaserModule::spot_matched_interval()` is the offered interval nearest to
  the effective spot height: 0.08 mm (125 lines per cm) for the blue module
  as it stands, and 300 lines per cm for the infrared module, whose 0.03 mm
  would be 333.33. A neutral starting interval, not a recommendation.
- `is_class_1()` is `false` with the open riser, so the first-run checklist
  can say so and mention safety glasses.
- `unconfirmed()` lists the open figures: working area, riser height limit,
  and the blue module's spot orientation.
- `validate()` lists every problem; `from_json(text)` and `read(path)` parse
  and validate in one step.

Not in the profile yet: clearance at each base plate position and the rotary
stack heights (brief section 10). The fit check takes them as inputs.

The rotary's sphere and ring modes are in the profile because the RA2 Pro
has them. Version 1 builds no shape, fit check or warp for a sphere or a
ring (decision 16).

## Material and burn result

```rust
pub enum BurnResult { Light, Dark }
burn.mark_for_luminance(l)   // Dark: 1 - l.  Light: l.
burn.luminance_for_mark(m)   // the other way; of 0, the untouched material
burn.inverts_photo()         // true for Light
```

`MaterialFamily` has the six rows of the brief's table. `typical_burn_result`
is `Light` for powder coat and for slate, stone and glass; `Dark` for wood
and leather; `None` for acrylic and for metal and plastic, where it varies.
`Material::builtin()` is powder coat, wood, slate, stone, glass, leather and
black acrylic. A `Material` has an id, a name, a family, a burn result, the
kinds of laser that mark it, and notes. It has no power or speed.

Version 1 is held to a finished job on five of the six families: powder
coat, wood, slate, stone and glass, leather and acrylic (decision 16).

## The do-not-laser list

```rust
let matches = safety::check("White vinyl sticker sheet");   // or material.do_not_laser()
matches[0].id        // "pvc"
matches[0].name      // what the material is called
matches[0].danger    // what goes wrong, as the sources state it
matches[0].note      // where sources disagree, or when it is fine after all; may be empty
matches[0].sources() // the published pages that say so: publisher, title, url, dated
```

- `safety::DO_NOT_LASER` is the list, fifteen kinds of material with PVC and
  vinyl first; `safety::SOURCES` are the fourteen pages it rests on, and
  [`do-not-laser.md`](do-not-laser.md) sets out what each says.
- A name matches an entry when it contains one of the entry's names as a
  whole word or phrase, compared leniently: capitals, punctuation, accents
  and full-width letters make no difference, a plural matches its singular,
  and a longer name matches as one word or several ("P.V.C.", "vinyls" and
  "fibre glass" all match). `DoNotLaser::matches` has the rules.
- **It warns; it does not refuse.** Nothing in `ember-core` rejects a job
  because of it. Show the warning wherever a material is named: the command
  line does in `materials check`, `materials do-not-laser` and `job check`.
- **A name that matches nothing has not been cleared.** The list is not a
  list of what is safe, and says so wherever it is shown.
- `DoNotLaser` and `Source` serialize, for `--json` and for the app.

## Settings

```rust
pub struct LaserSettings {
    pub power_percent: Option<Setting<f64>>,
    pub speed_mm_per_s: Option<Setting<f64>>,
    pub passes: Option<Setting<u32>>,
}
pub enum SettingOrigin { Logbook, Published { source: String }, Manual }
```

Absent means unknown. `Logbook` is the only proven origin; `Published` must
name its source. There is no way to write a built-in guess.

## The tone chain

| Name | Meaning | 0 | 1 |
|---|---|---|---|
| luminance | the picture | black | white |
| mark | the material | untouched | fully marked |
| burn | what the laser is asked for | off | every dot, or full power |

luminance → mark is `BurnResult::mark_for_luminance`. mark → burn is
`ToneCurve::burn_for`. In the output, black means laser on.

All three are in **linear light**, as brief 4.2 requires of the tone pipeline:
luminance is the picture's light after its file's transfer curve is undone,
and mark is how far the material's reflectance has moved from untouched
towards fully marked. On that scale an ideal material, with no dot gain, has
the identity curve.

`ToneCurve` is a piecewise-linear curve from `(0, 0)` to `(1, 1)`, burn
strictly increasing and mark never decreasing, stored as `[burn, mark]`
pairs. `response(burn)` is the mark that results; `burn_for(mark)` is the
smallest burn that reaches it; `dot_gain()` is `response(0.5) - 0.5`.

Image files are not in linear light. `color` is the one crossing:

```rust
color::srgb_to_linear(128)        // 0.2158…: an 8-bit file value to linear light
color::srgb16_to_linear(32896)    // the same value from a 16-bit file
color::linear_to_srgb(0.2158)     // 128: and back, to the nearest code
color::luminance([r, g, b])       // linear luminance of an sRGB pixel, BT.709 weights
color::luminance16([r, g, b])     // the same for 16-bit values
```

Every code survives the round trip, a grey pixel has the luminance of its
value exactly, an 8-bit value and the 16-bit value that stands for the same
level give the same result, and the results are the same on every platform
(the curve's power is computed without the system's maths library). Anything
that reads a picture or shows one goes through these, or through
`Picture::luminance`, which is built on them.

## The job

```rust
pub struct Job {
    pub name: String,
    pub source: SourceKind,           // photo | clip_art | text | drawing
    pub material: Material,           // a copy, so the job stands alone
    pub module: ModuleId,             // looked up in the machine profile
    pub object: ObjectShape,          // flat | cylinder | tapered
    pub rotary_mode: Option<RotaryMode>,   // required unless the object is flat
    pub design_size_mm: Size,         // as engraved, on the object's surface
    pub layers: Vec<JobLayer>,        // at least one
}
pub struct JobLayer {
    pub name: String,
    pub operation: Operation,         // dither_engrave | grayscale_engrave | fill_engrave | score
    pub line_interval_mm: Option<LineInterval>,   // required except for score; one of the offered
    pub settings: LaserSettings,
    pub tone_curve: Option<ToneCurve>,            // raster layers only
}
```

A job is the context every crate shares. It holds no pixels, no paths and no
algorithm parameters. A photo job has one raster layer; a multi-tone trace
has one filled layer per grey level.

`Job::validate(&profile)` checks that the description is complete and
consistent: the module is one the machine has and of a kind that marks the
material (`Material::lasers`); the rotary mode agrees with the object and is
one the machine has; every layer has what its operation needs; every line
interval is one Emberline offers; every setting is within range. Whether the
object physically fits is ember-geom's check, and the do-not-laser list is a
warning beside validation, not part of it.

## The object

```rust
pub enum ObjectShape {
    Flat,
    Cylinder { diameter_mm: Mm },
    Tapered { top_diameter_mm: Mm, bottom_diameter_mm: Mm, height_mm: Mm },
}
```

In JSON the tag is `shape`. `validate()` asks that every dimension be finite
and greater than zero; a taper of zero (equal diameters) is allowed.
`cylinder_from_circumference`, `is_flat`, `needs_rotary`, `max_diameter` and
`label` are the helpers. The handle zone and the placement of the design on
the object are ember-geom's. There is no sphere and no ring in version 1.

## Rasters

`Raster<P>` is a row-major grid that is never empty. `BurnRaster` is the one
with fixed meaning:

```rust
pub struct BurnRaster { pub pixels: BurnPixels, pub pitch: LineInterval }
pub enum BurnPixels {
    Dithered(BitImage),     // true fires the laser
    Grayscale(GrayImage),   // 0 off … 255 full power
}
```

It is in burn terms, not picture terms: inversion and tone correction are
already applied. `physical_size()` is its pixel size times its pitch.

## Pictures

A `Picture` is an image as it was read from a file: its pixels in whichever
of eight layouts the file had, the right way up.

```rust
pub enum Picture {
    Gray8(GrayImage),             GrayAlpha8(Raster<[u8; 2]>),
    Rgb8(RgbImage),               Rgba8(RgbaImage),
    Gray16(Raster<u16>),          GrayAlpha16(Raster<[u16; 2]>),
    Rgb16(Raster<[u16; 3]>),      Rgba16(Raster<[u16; 4]>),
}
pub type LinearImage = Raster<f32>;   // linear light, 0 to 1

picture.luminance()           // LinearImage: "the picture" of the tone chain
picture.alpha()               // Option<LinearImage>: 0 clear to 1 opaque
picture.luminance_over(bg)    // the picture laid over a plain background, mixed in linear light
picture.to_rgba8()            // for the screen, or for a preview file
picture.size(), bit_depth(), is_color(), has_alpha(), is_opaque(), label()
```

- The values are sRGB-encoded, as in the file, whatever colour profile the
  file declared (decision 18). Alpha is straight, not premultiplied.
- `luminance()` leaves alpha out. `luminance_over(background)` is what an
  engraving wants: with `burn.luminance_for_mark(0.0)` as the background, a
  clear pixel means "leave the material alone" on light-burning and
  dark-burning materials alike.
- Trace and photo take a `Picture`, or the rasters inside it, and choose for
  themselves what to do with colour and alpha beyond these.
- `From` is implemented for each of the eight rasters.

## Vectors

```rust
pub struct VectorArt { pub size_mm: Size, pub layers: Vec<VectorLayer> }
pub struct VectorLayer { pub name: String, pub operation: Operation, pub paths: Vec<Path> }
pub struct Path { pub contours: Vec<Contour> }     // one shape: outline and holes
pub struct Contour { pub start: Point, pub segments: Vec<Segment>, pub closed: bool }
pub enum Segment { Line { to }, Cubic { ctrl1, ctrl2, to } }
```

Filled layers use the non-zero winding rule. What the types can do
themselves: build (`line_to`, `cubic_to`, `quad_to`, `close`), `map_points`,
exact `bounds`, exact `signed_area` (positive is clockwise as drawn),
`reversed`, `flatten(tolerance)` to a polyline, and `segment_count`.

A vector layer is paired with the job layer of the same name, which holds its
settings; the job may also have raster layers that no artwork knows of.

`VectorArt::validate` asks for a positive page size; layers with a name, each
used once, and a vector operation; finite coordinates; no empty contours;
closed contours in filled layers; and nothing drawn more than a thousandth
of a millimetre outside the page. The last is what catches artwork left in
the wrong unit, such as a trace still in pixels.

An SVG holds at most eight layers that have artwork, because xTool Studio
has eight layer colours: `ember-export` refuses a ninth.

Artwork may overlap itself; the SVG writer welds each filled layer, so the
file has no overlaps and reads the same by Studio's even-odd fill
(`ember_export::weld`, decision 28).

## The warp

A design for a tapered tumbler has to be redrawn so that it engraves
undistorted. `warp::Warp` is the shape of that correction, so that the crate
that works one out (geometry) and the crates that apply one (photo, and
whatever warps vectors) need not know each other (decision 21).

```rust
pub trait Warp {
    fn design_size(&self) -> Size;                  // the artwork as it should look on the object
    fn output_size(&self) -> Size;                  // the raster or SVG the machine is given
    fn design_point(&self, output: Point) -> Point; // which point of the design lands here
    fn output_point(&self, design: Point) -> Point; // the inverse: where this point is drawn
    fn is_identity(&self) -> bool { false }
}
pub struct Identity { .. }                          // Identity::new(size): a flat job
```

- **Two pages, both in millimetres**, origin top-left: the *design* and the
  *output*. On a flat job they are the same.
- **A raster** is made by asking `design_point` for the centre of each
  output pixel and sampling the picture there. That is the photo pipeline's
  one resample, so a photo is warped and put on the machine grid in a single
  step. The raster has `interval.grid_size(warp.output_size())` pixels.
- **Vector artwork** goes the other way, point by point, through
  `output_point`.
- The two functions undo each other to well within a tenth of a pixel.
  Where the output page is wider than the warped design, `design_point`
  returns a point outside the design page, and that part of the output is
  left blank.
- Both functions answer for any point, on the page or off it, and never
  panic. Treat a `design_point` that is not within the design page, one
  that is not finite included, as blank.
- Take one as `&dyn Warp`, or as `W: Warp + ?Sized` where a call per pixel
  should cost nothing. `&W` and `Box<W>` are warps too. Every warp is
  `Send + Sync`, so rows can be resampled on several threads.
- An implementation gives the same result on every platform: `libm`, not the
  standard library's maths.

## Errors

```rust
pub enum Error {
    Invalid { what, problems },     // the input is wrong; the problems are listed
    Io { path, source },            // always with the path
    Format { what, detail },        // a file that is not the kind expected
    Unsupported { what },           // this build cannot do it
    Other { context, source },      // a dependency's error, wrapped
}
```

Reading a document (`json::from_json` and `json::read_file`, which
`MachineProfile::from_json`, `MachineProfile::read` and `Job::from_json` are
built on) can fail two ways:

| The text is | Error | Says |
|---|---|---|
| not JSON, another kind of document, or another version | `Format` | what it is instead |
| the right document, but its contents do not read: a missing or unknown key, a value of the wrong type or out of range | `Invalid` | the first such problem, with line and column |

A document that reads may still be inconsistent, and finding that is the
type's `validate`, which lists every problem by field as `Invalid`. **Who
calls it differs.** `MachineProfile::from_json` and `read` validate before
they return. `Job::from_json` does not, because a job is checked against a
machine: call `Job::validate(&profile)` on what it returns. `json::from_json`
and `read_file` never validate.

An image file that cannot be read, whether it is another kind of file, a
damaged one or a kind of JPEG that is not supported, is `Format`, worded for
the person who chose it. So is an SVG or a PNG that is not one Emberline
wrote, when one of those was expected.

The command line turns `Invalid` into exit status 2 and the other failures
into 1.

## Reading image files: `ember-import`

```rust
let image = ember_import::read("photo.jpg")?;     // or decode(&bytes)
image.picture                                     // a Picture, upright
image.info.format                                 // Png | Jpeg
image.info.orientation                            // what the file's orientation tag said, now applied
image.info.color_profile                          // None | Srgb | Other { name }
image.info.color_profile.warning()                // Some(sentence) when the file is not sRGB
```

- PNG in every form, JPEG as cameras and phones write it, and HEIC as an
  iPhone writes it (decision 33). The kind of file is told from its
  contents, never from its name.
- Colour profiles are reported, not converted: every file's values are read
  as sRGB (decision 18).
- A damaged file, another format (AVIF and WebP among them) and a picture
  that would take more than a gibibyte to open are refused with a plain
  reason.
- A 45-megapixel JPEG opens within 4 seconds and 2.1 times its opened size
  in memory; a test holds it to that.

Its README has the rest.

## Writing files: `ember-export`

```rust
use ember_export::{png, svg};

svg::write_file("name.svg", &art)?;               // VectorArt -> SVG   (svg::write gives the text)
png::write_burn_file("photo.png", &raster)?;      // BurnRaster -> PNG  (png::write_burn gives the bytes)
png::write_picture_file("preview.png", &picture)?;// any Picture -> an ordinary PNG

let art = svg::read_file("name.svg")?;            // and back, for the next step or the preview
let raster = png::read_burn_file("photo.png")?;

svg::inspect_file("name.svg")?;                   // holds a file to the export contract,
png::inspect_file("photo.png")?;                  // and says what is in it
```

- **SVG:** millimetres on the root, a matching viewBox, paths only, four
  decimals, one colour per layer carried as the colour of the line
  (`svg::LAYER_COLORS`).
- **PNG for the laser:** exact pixel size, one bit a pixel for dithered and
  eight for power-modulated, black for laser on, the resolution recorded.
- The readers take Emberline's own two files and nothing else.
- `calibration::square`, `layer_swatches` and `raster_square` make the test
  files for trying Studio's import.
- `save(path, bytes)` writes a file whole or not at all.

Its README has the rest; the job sheet is Phase 2's.

## The command line's file layer

Every subcommand reads its inputs and writes its outputs through
`crates/emberline-cli/src/io.rs` (decision 23):

| To read | Call | To write | Call |
|---|---|---|---|
| a photo, drawing or logo | `io::read_picture(path, context)` | vector artwork | `io::write_art(path, &art)` |
| vector artwork Emberline wrote | `io::read_art(path)` | a raster for the laser | `io::write_burn(path, &raster)` |
| a raster for the laser Emberline wrote | `io::read_burn(path)` | a preview or other picture | `io::write_picture(path, &picture)` |
| either of those two | `io::read_export(path)` | a JSON document | `io::write_document(path, &value)` |
| a job, a profile, any JSON document | `io::read_document(path)` | | |
| a list of names, any plain text | `io::read_text(path)` | | |

Each writer returns a `Written` (the path and what the file holds);
`io::report(&written, context)` prints the list, as lines of text or as a
`wrote` array under `--json`. `read_picture` tells the person, through
`Context::note`, when a file's colour profile is not sRGB.

Looked after for every subcommand:

- **No input is overwritten.** Whatever was read through `io`, the
  `--profile` file included, no writer will write onto.
  `io::keep_apart(input, output)` reports the slip before the work is done.
- **A failure part of the way** through writing several files tells the
  person which were written. Write them in turn with `?`.
- **Print text for a person with `context::print_text`**, which keeps a
  name taken from a file from sending the terminal an escape sequence.

## What each workstream takes from here

| Workstream | Reads | Produces |
|---|---|---|
| Trace | a `Picture` (`io::read_picture`), `color`, `LaserModule::effective_spot` | `VectorArt` (`io::write_art`) |
| Photo | a `Picture`, a `Warp`, offered `LineInterval`s, `BurnResult`, `ToneCurve` | `BurnRaster` (`io::write_burn`), previews (`io::write_picture`) |
| Geometry | `ObjectShape`, `MachineProfile`, `VectorArt` (`io::read_art`) | implementations of `Warp`, warped `VectorArt`, reports |
| Text | — | `VectorArt` (`io::write_art`) |
| Preview and calibration | `BurnRaster` (`io::read_burn`), `VectorArt` (`io::read_art`), a `Picture` of a burned card, `Material`, `color` | previews as `Picture`, `ToneCurve`, cards as `BurnRaster` and `VectorArt` |
| App | `Job`, `MachineProfile`, `Material`, `safety`, `Error` as JSON | — |
