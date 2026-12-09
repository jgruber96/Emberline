# Emberline

A desktop app that turns any photo, drawing, logo or name into a file that
engraves well on the first try. Emberline prepares the artwork; xTool Studio
still runs the laser.

By DarkstarDEV. Windows first, macOS (Apple Silicon) second.

## Status

Phase 0, the foundation, is built: the workspace, the shared types, the
command-line skeleton, the test fixtures, CI and an empty app shell. So is
Phase 0.5, the shared plumbing: reading PNG and JPEG files, writing the SVG
and PNG that xTool Studio opens, the do-not-laser list, and the warp that
geometry and photo share. The engine itself (tracing, photo conversion,
geometry, text, preview, the job sheet) comes in Phase 1 and 2.
[`PLAN.md`](PLAN.md) has the detail.

## Where things are

- [`docs/brief.md`](docs/brief.md) — what Emberline is, the machine it
  targets, features, architecture, testing and the build plan.
- [`docs/kickoff-prompts.md`](docs/kickoff-prompts.md) — the prompts for each
  Claude Code session.
- [`docs/shared-types.md`](docs/shared-types.md) — the types every part of
  the engine shares.
- [`docs/decisions.md`](docs/decisions.md) — why it is built the way it is.
- [`docs/xtool-facts.md`](docs/xtool-facts.md) — what Emberline relies on
  about xTool's software and machine, with sources.
- [`docs/do-not-laser.md`](docs/do-not-laser.md) — materials not to laser,
  and what each source says.
- [`CLAUDE.md`](CLAUDE.md) — the working rules.

```
crates/   the engine, as small Rust crates, and the command line over it
app/      the desktop app: Tauri 2, React and TypeScript
testdata/ generated test images and their manifest
docs/     the brief, decisions and notes
```

## Try it

You need Rust (the pinned version installs itself), Node 24, and on Windows
the Visual Studio C++ build tools and the WebView2 runtime.

```
cargo test
cargo run -p emberline-cli -- --help
cargo run -p emberline-cli -- profile show
cargo run -p emberline-cli -- import testdata/fixtures/ramps/photo.png
cargo run -p emberline-cli -- export calibration -o out/calibration
cargo run -p emberline-cli -- materials check "white vinyl sticker"

cd app
npm ci
npm run tauri dev
```

## Working rules

- One feature branch per workstream, merged to `main` by pull request.
- Every feature ships with tests.
- The shipped app makes no network calls.
