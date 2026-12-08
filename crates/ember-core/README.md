# ember-core

The shared types of the Emberline engine: units and the machine grid, the
machine profile, materials, settings, the tone curve, the job, raster and
vector containers, the JSON document form and the error type.

Every other crate depends on this one and on nothing else of Emberline's. It
has no UI, no platform code, and no algorithms beyond what its types need.

- The map of the types: [`docs/shared-types.md`](../../docs/shared-types.md).
- The reasons: [`docs/decisions.md`](../../docs/decisions.md).
- The full reference: `cargo doc -p ember-core --no-deps --open`.

**Changing this crate affects every workstream.** During Phase 1, describe the
change you need to the owner instead of making it.
