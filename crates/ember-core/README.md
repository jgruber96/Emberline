# ember-core

The shared types of the Emberline engine: units and the machine grid, the
machine profile, materials, settings, the tone curve, the job, raster and
vector containers, the JSON document form and the error type. Since Phase
0.5 also: the line intervals Emberline offers, a picture as it is read from
a file, the warp, and the do-not-laser list.

Every other crate depends on this one. It has no UI, no platform code, and
no algorithms beyond what its types need. It reads and writes no image or
vector files: `ember-import` and `ember-export` do, and they are shared in
the same way.

- The map of the types: [`docs/shared-types.md`](../../docs/shared-types.md),
  which begins with what Phase 0.5 changed.
- The reasons: [`docs/decisions.md`](../../docs/decisions.md).
- The do-not-laser list's sources:
  [`docs/do-not-laser.md`](../../docs/do-not-laser.md). A test holds the
  list and that document together, so change them together.
- The full reference: `cargo doc -p ember-core --no-deps --open`.

| Module | What is in it |
|---|---|
| `units`, `geometry` | `Mm`, `Px`, `LineInterval` and the intervals offered; `Size`, `PixelSize` |
| `machine` | `MachineProfile`, seeded from brief section 2 |
| `material`, `safety` | `Material`, `BurnResult`; the do-not-laser list and its lookup |
| `settings` | power, speed and passes, each with its origin |
| `tone`, `color` | `ToneCurve`; the crossing between file values and linear light |
| `object`, `job` | `ObjectShape`; `Job` and its layers |
| `raster`, `vector` | `Raster`, `Picture`, `BurnRaster`; `VectorArt` and its paths |
| `warp` | `Warp`: where the design goes on an object that is not flat |
| `json`, `error`, `id` | the document wrapper; `Error` and `Problems`; keys |

**Changing this crate affects every workstream.** During Phase 1, describe the
change you need to the owner instead of making it.
