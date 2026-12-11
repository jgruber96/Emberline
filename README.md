<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
    <img alt="Emberline: photos, drawings, logos and names, ready to engrave on the first try." src="docs/assets/banner-light.svg" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/jgruber96/Emberline/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/jgruber96/Emberline/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <img alt="Windows" src="https://img.shields.io/badge/Windows-x64-f97316">
  <img alt="macOS" src="https://img.shields.io/badge/macOS-planned-71717a">
  <img alt="Offline" src="https://img.shields.io/badge/network-none-b63d0b">
</p>

**Emberline** is a desktop app that prepares artwork for laser engraving. Give
it a photo, a hand drawing, a logo or a name. It turns that into files that
come out right on the material and the object you are engraving, and it shows
you the burn before the laser ever fires. **xTool Studio still runs the
laser**; Emberline gets the file right first.

It is built for an xTool S1 with the RA2 Pro rotary and the infrared module,
and every machine figure it uses can be edited.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/pipeline-dark.svg">
    <img alt="Open, set up, adjust, preview, export; then open the files in xTool Studio." src="docs/assets/pipeline-light.svg" width="100%">
  </picture>
</p>

## What it does

| | |
|---|---|
| 🖋️ **Trace drawings and logos** | Clean outlines or single-stroke centerlines from a photo of paper: uneven light flattened, the page's perspective corrected, specks too small to burn cleaned up. |
| 🖼️ **Photos that engrave well** | Dithering written for the laser's own line spacing, so Studio never resamples. Tone curves measured from your material, not guessed. |
| ✂️ **Isolate the subject** | Pick out the person, pet or object and drop the background. Draw a box, touch it up with a brush; it all runs on your computer. |
| 🔤 **Names and text** | Straight, arced and circular text, monograms, and batch names from a list: one file per name, or one sheet of them all. Bundled fonts or your own. |
| 🥤 **Tumblers and cylinders** | Wrap math for straight and tapered tumblers on the rollers or the chuck, so the design comes out undistorted, with fit and focus checks. |
| 🔥 **See the burn first** | A preview of how the piece will actually look: light marks on powder coat and slate, dark on wood and leather, at the real spot size. |
| 🎯 **Calibrate once, reuse forever** | Burn a test card, photograph it, and Emberline reads it back into a logbook of what works on each material. |
| ⚠️ **Do-not-laser warnings** | Materials such as PVC and vinyl are flagged wherever a material is named, with sources. |

## Private by design

Emberline makes **no network calls**: no accounts, no analytics, no
uploads. Your photos never leave your computer. Five separate guards keep the
app off the network, and every one is tested.

## Download

Emberline is in its first real-world testing (see [Status](#status)), so
there is no release yet. To try it on Windows:

1. Open **[Actions → Windows installer](https://github.com/jgruber96/Emberline/actions/workflows/installer.yml)**
   and pick the latest successful run.
2. Download **emberline-windows-installer** under *Artifacts* (you need to be
   signed in to GitHub), unzip it, and run the installer.

The installer is not signed yet, so Windows SmartScreen will warn the first
time: choose **More info**, then **Run anyway**. It installs for your user
only, with no admin rights.

## Status

| Phase | |
|---|---|
| Engine: tracing, photos, geometry, text, preview, calibration | ✅ Done |
| Desktop app, job sheet and Windows installer | ✅ Done |
| iPhone photos (HEIC), subject isolation, your own fonts, drag and drop | ✅ Done |
| **First burns on the real laser** | 🔄 Next |
| Ready-made xTool Studio project files (`.xcs`) | 📝 Planned |
| macOS | 📝 Planned |
| A web version | 💭 Researched; [later](docs/web-spike.md) |

[`PLAN.md`](PLAN.md) has the detail.

## Build from source

You need Rust (the pinned version installs itself), Node 24, and on Windows
the Visual Studio C++ build tools and the WebView2 runtime.

```sh
cargo test                                   # the engine's tests
cargo run -p emberline-cli -- --help         # the command line

cd app
npm ci
npm run tauri dev                            # the desktop app
npm run installer                            # a Windows installer
```

Everything the app does is also on the command line, `emberline-cli`, for
scripting and testing.

## Under the hood

- **Engine:** Rust, as a set of small crates with no platform code. The
  algorithms (tracing, dithering, warping, graph-cut isolation, the burn
  preview) are written here from their published papers.
- **App:** [Tauri 2](https://tauri.app), React and TypeScript, in two themes,
  each light and dark.
- **Reproducible:** the same job gives the same bytes on Windows, macOS and
  Linux, and CI checks it. The engine also builds for the browser.

| Read more | |
|---|---|
| [`docs/brief.md`](docs/brief.md) | What Emberline is, the machine it targets, and the build plan |
| [`docs/decisions.md`](docs/decisions.md) | Why it is built the way it is |
| [`docs/xtool-facts.md`](docs/xtool-facts.md) | What it relies on about xTool Studio and the S1, with sources |
| [`docs/first-burn.md`](docs/first-burn.md) | The first burns, step by step |
| [`docs/do-not-laser.md`](docs/do-not-laser.md) | Materials not to laser, and what each source says |
| [`CLAUDE.md`](CLAUDE.md) | The working rules for development |

## Credits

Made by **DarkstarDEV**. Built with [Claude Code](https://claude.com/claude-code).

Emberline is an independent project. It is not made, endorsed or supported
by xTool; "xTool", "xTool Studio" and "S1" are xTool's names for its own
products, used here only to say what Emberline works with.

All rights reserved. The bundled fonts are under the SIL Open Font License,
and third-party notices ship with the app.
