# Web spike

A research spike: Emberline's engine compiled to WebAssembly and run in a
browser. What it found is in [`docs/web-spike.md`](../../docs/web-spike.md).
Nothing here is part of Emberline. It is a Cargo workspace of its own,
outside the repository's workspace, and `.github/scripts/changed-areas.sh`
runs no CI job for a change under `spikes/`.

## What is here

| Path | What it is |
|---|---|
| `runner/` | The one path through the engine that both the wasm module and the native benchmark take: what `emberline-cli job new` and `job export` do, from bytes to bytes. |
| `engine/` | The wasm module (`wasm-bindgen`), which the page's worker loads. |
| `tools/` | `make-photos`, the 12 and 45 MP test photos from `ember-fixtures` as PNG, JPEG and HEIC; `native-bench`, the same job run natively. |
| `page/` | The page (`index.html`), its worker, its service worker, the measurement page (`bench.html`) and a probe of what the browser offers (`features.html`). |
| `serve.mjs` | A static server for this computer only, sending the headers a real host would be asked to send. |
| `bench/` | The drivers: `run.mjs` (Chrome and WebKit, through Playwright), `firefox.mjs` (Mozilla's Firefox, unpacked), `native.ps1` (the command line and `native-bench`), `check.mjs` (offline, drop, downloads and network checks); and `results/`. |

## Running it

On Windows, from this folder. The Rust toolchain is the repository's
(`rust-toolchain.toml` applies here too).

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
./build.ps1                                     # the wasm module, its bindings, the tools
./target/release/make-photos.exe photos         # the test photos, about 160 MB
node serve.mjs                                  # then open http://127.0.0.1:8137/page/
```

The measurements, after `cargo build --release -p emberline-cli` at the
repository's root:

```powershell
cd bench
npm ci
npx playwright install webkit                   # Chrome is the installed one
node run.mjs chrome webkit
node firefox.mjs                                # needs ../firefox/unpacked (below)
./native.ps1
node check.mjs chrome webkit
```

Playwright's own Firefox build would not start on the development PC (a
side-by-side error loading `mozglue`), so Firefox is Mozilla's release,
unpacked from its installer with 7-Zip into `firefox/unpacked` without
being installed, and driven by `firefox.mjs` without Playwright.

## What the spike added

Only here, never to the repository's crates or the app:

| Dependency | Where | Why |
|---|---|---|
| `wasm-bindgen` 0.2.130 | `engine` | the bridge between Rust compiled to WebAssembly and JavaScript |
| `console_error_panic_hook` 0.1.7 | `engine` | a panic in the browser's console with its message |
| `wasm-bindgen-cli` 0.2.130 | installed with `cargo install` | writes the JavaScript side of the bindings |
| `playwright` 1.66.0 | `bench/` | drives Chrome and WebKit for the measurements |

`Cargo.lock` began as a copy of the repository's, so the engine is built
from exactly the versions it is tested with.
