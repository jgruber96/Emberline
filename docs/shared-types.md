# The shared types

Everything in `crates/ember-core`: the vocabulary the six Phase 1 workstreams,
the command line and the app agree on. Once Phase 1 starts, changes to it go
through the owner, so this is the document to review first.

The rustdoc is the full reference (`cargo doc --no-deps --open`); this is the
map. Reasons are in [`decisions.md`](decisions.md).

To see the two main documents as files:

```
cargo run -p emberline-cli -- profile show --json
cargo run -p emberline-cli -- job example
```

## At a glance

| Module | Types | In one line |
|---|---|---|
| `units` | `Mm`, `Px`, `LineInterval` | lengths, and the one place sizes are snapped to the machine grid |
| `geometry` | `Size`, `PixelSize` | a width and height, in millimetres or whole pixels |
| `machine` | `MachineProfile`, `LaserModule`, `SpotSize`, `SpotOrientation`, `LaserKind`, `Riser`, `Rotary`, `RotaryRange`, `RotaryMode`, `Unconfirmed` | the laser and its accessories, as editable data |
| `material` | `Material`, `MaterialFamily`, `BurnResult` | what is engraved, and whether a burn comes out light or dark |
| `settings` | `LaserSettings`, `Setting<T>`, `SettingOrigin` | power, speed and passes, each optional and each with its origin |
| `tone` | `ToneCurve` | a material's measured response, burn to mark |
| `object` | `ObjectShape` | flat, cylinder or tapered tumbler |
| `job` | `Job`, `JobLayer`, `Operation`, `SourceKind` | what is being engraved, on what, with which module, on which grid |
| `raster` | `Raster<P>`, `GrayImage`, `RgbImage`, `RgbaImage`, `BitImage`, `BurnRaster`, `BurnPixels` | pixel grids, and the raster that goes to the machine |
| `vector` | `VectorArt`, `VectorLayer`, `Path`, `Contour`, `Segment`, `Point`, `Bounds` | paths in millimetres |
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
  `kind`).
- **Validation** lists every problem at once, each addressed by field, such
  as `layers[0].settings.power_percent.value`.

## Units and the grid

```rust
let interval = LineInterval::from_mm(0.08)?;        // or from_lines_per_cm(125.0), from_dpi(317.5)
let grid = interval.grid_size(Size::new(100.0, 62.5))?;   // 1250 x 781 px
let engraved = interval.physical_size(grid);              // 100 x 62.48 mm
```

- `Mm` and `Px` are `f64` newtypes with arithmetic; `Px` may be fractional.
- `LineInterval` is always finite and positive (checked on construction and
  on reading JSON). It is the spacing of scan lines *and* the pixel pitch of
  the output raster.
- `pixel_count` rounds to the nearest line and refuses a length shorter than
  half a line. This is the only rounding to the grid anywhere.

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
- `LaserModule::spot_matched_interval()` is the effective spot height, 0.08
  mm: a neutral starting interval, not a recommendation.
- `is_class_1()` is `false` with the open riser, so the first-run checklist
  can say so and mention safety glasses.
- `unconfirmed()` lists the open figures: working area, riser height limit,
  and the blue module's spot orientation.
- `validate()` lists every problem; `from_json(text)` and `read(path)` parse
  and validate in one step.

Not in the profile yet: clearance at each base plate position and the rotary
stack heights (brief section 10). The fit check takes them as inputs.

## Material and burn result

```rust
pub enum BurnResult { Light, Dark }
burn.mark_for_luminance(l)   // Dark: 1 - l.  Light: l.
burn.inverts_photo()         // true for Light
```

`MaterialFamily` has the six rows of the brief's table. `typical_burn_result`
is `Light` for powder coat and for slate, stone and glass; `Dark` for wood
and leather; `None` for acrylic and for metal and plastic, where it varies.
`Material::builtin()` is powder coat, wood, slate, stone, glass, leather and
black acrylic. A `Material` has an id, a name, a family, a burn result, the
kinds of laser that mark it, and notes. It has no power or speed.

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
    pub line_interval_mm: Option<LineInterval>,   // required except for score
    pub settings: LaserSettings,
    pub tone_curve: Option<ToneCurve>,            // raster layers only
}
```

A job is the context every crate shares. It holds no pixels, no paths and no
algorithm parameters. A photo job has one raster layer; a multi-tone trace
has one filled layer per grey level. `Job::validate(&profile)` checks that it
is complete and consistent; whether it physically fits is ember-geom's check.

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
`reversed`, `flatten(tolerance)` to a polyline, `segment_count`, and
`VectorArt::validate`. Layers line up by position with the job's layers.

## Errors

```rust
pub enum Error {
    Invalid { what, problems },     // the input; every problem listed
    Io { path, source },            // always with the path
    Format { what, detail },        // the data that was read
    Unsupported { what },           // this build cannot do it
    Other { context, source },      // a dependency's error, wrapped
}
```

## What each workstream takes from here

| Workstream | Reads | Produces |
|---|---|---|
| Trace | rasters, `LaserModule::effective_spot` | `VectorArt` |
| Photo | rasters, `LineInterval`, `BurnResult`, `ToneCurve` | `BurnRaster` |
| Geometry | `ObjectShape`, `MachineProfile`, `VectorArt`, rasters | warped artwork, reports |
| Text | — | `VectorArt` |
| Preview and calibration | `BurnRaster`, `VectorArt`, `Material` | `RgbImage`, `ToneCurve`, cards |
| App | `Job`, `MachineProfile`, `Material`, `Error` as JSON | — |
