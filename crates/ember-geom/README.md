# ember-geom

Geometry that is aware of the object: flat pieces, cylinders and tapered
tumblers (brief section 4.4).

**Status: built** in Phase 1 by workstream 3 (branch `ws-geom`).
[`docs/geometry.md`](../../docs/geometry.md) derives every sum here and works
five examples; the tests check the code against them figure for figure.

```rust
use ember_core::geometry::Size;
use ember_core::machine::{LaserKind, MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;
use ember_core::warp::Warp;
use ember_geom::rotary::RotarySetup;
use ember_geom::turn::{Side, Turn};

// A tumbler in the chuck, its top at the right-hand end of the rotary.
let mut setup = RotarySetup::new(
    ObjectShape::Tapered {
        top_diameter_mm: Mm::new(88.0),
        bottom_diameter_mm: Mm::new(70.0),
        height_mm: Mm::new(150.0),
    },
    RotaryMode::Chuck,
    Size::new(80.0, 100.0),
    Turn::for_top_toward(Side::Right),
);
setup.offset_from_top_mm = Some(Mm::new(25.0));

let plan = setup.plan(&MachineProfile::default(), LaserKind::BlueDiode)?;
let report = plan.report(); // wrap, taper, tilt, focus, what to type into Studio
let warp = plan.warp();     // an ember_core::warp::Warp, for the photo resample
assert!(report.is_ok());
assert!(warp.output_size().width.get() > 99.0);
# Ok::<(), ember_core::Error>(())
```

## What is here

| Module | What it does |
|---|---|
| `flat` | `FlatSetup::check`: a design on the bed, the room on each side, the margin check, the largest design that fits. A flat job's warp is `ember_core::warp::Identity` |
| `rotary` | `RotarySetup`, what a job leaves to this crate (where the design sits, which end of the rotary its top is at, how it is held), stored as a JSON document; and `RotarySetup::plan`, which gives the report and the warp |
| `wrap` | the wrap as a share of the way round and as an angle, against a limit (40 percent unless told otherwise); the handle zone |
| `surface` | the cone: its side, its half-angle, its radius at any distance down its side |
| `support` | the rollers as a cradle, and how far a tapered object tilts in the chuck, on rollers and on a flat surface |
| `warp` | `RotaryWarp`: the crate's implementation of `ember_core::warp::Warp` |
| `turn` | quarter turns of a page: how the file is laid along the rotary on the canvas |
| `vector` | `warp_art`: vector artwork redrawn through any `Warp`, within a tolerance |
| `fit` | `FitSetup::check`: whether the surface is within reach of the laser at each level of the riser's base plate, and which level to use |
| `advisor` | `advise`: roller, chuck, sphere or ring, from the object and the profile's ranges |
| `notice` | what a check has to say beyond its numbers: notes, warnings, and problems that stop a job |

Every report is plain data that serializes for `--json` and for the app.

## What the maths rests on

- **Chuck and rollers share one rule.** A distance on the canvas is true at
  one radius of the object and scaled by `r / Rref` everywhere else. In the
  chuck `Rref` is the diameter typed into Studio, which the plan chooses
  (under the middle of the design) and reports. On rollers it is wherever
  the object is driven, which for a taper is uncertain; the plan says so
  and the advisor prefers the chuck.
- **The file is turned.** The object lies along the canvas's X and the
  rotary turns the canvas's Y, so the output is the design turned a quarter
  towards the end the object's top is at. That arrangement is drawn from
  xTool's documents and one of its figures, not from a sentence that states
  it: `rotary::AXIS_CONFIRMED` is `false`, and every rotary report says so,
  until the test engraving of `docs/geometry.md`, section 15, has been
  made.
- **Published figures stand in for measurements, and say so.** The riser's
  levels, the table of level by diameter and the depth of focus are
  xTool's; the chuck's axis height is derived from its tables. Each is an
  input that a measurement replaces (`docs/xtool-facts.md`).

## Not in scope

The 3D view of the wrapped design (`ember-sim` and the app), resampling a
photo (`ember-photo` applies the warp this crate makes), reading and writing
files (`ember-import`, `ember-export`), and anything with a user interface.
Spheres and rings: the advisor names those modes, and no shape, fit check or
warp is built for them in version 1 (the owner, 2026-12-08).

## Interfaces

- In: `ember_core::object::ObjectShape`, the design size, the
  `MachineProfile` (working area, riser, rotary ranges), and vector artwork
  as `VectorArt`.
- Out: every correction as an implementation of `ember_core::warp::Warp`;
  warped `VectorArt`; and reports as plain data.
- From the command line: `emberline-cli geom flat`, `rotary`, `warp`, `fit`
  and `advise`.

## Rules

- The algorithms are written here; `libm` for trigonometry, so that results
  are the same on every platform.
- A figure in `docs/geometry.md` and its test change together.

## Done when

Cylinder, taper and fit checks pass hand-computed cases, and a forward warp
followed by its inverse returns the original within a tenth of a pixel (brief
section 7). Both hold: see the testing checklist in `PLAN.md`.
