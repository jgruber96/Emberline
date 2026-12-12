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

## Why Emberline

Getting artwork ready for a diode laser is mostly guesswork. Trace the image
somewhere, guess a size, guess whether to invert it, guess the settings, burn
a tumbler, and find out. A photo that looks great on screen comes out muddy
on wood. A logo traced with an online tool comes out with holes where shapes
overlap. A design wrapped round a tapered tumbler comes out stretched at the
wide end. Each failed burn costs material, time and, on a tumbler, money.

Emberline started from exactly that: a one-off job turning a drawing into a
file for a tumbler, which took far more trial and error than it should have.
It replaces the guessing with four things:

1. **Conversion that knows the laser and the material.** It knows the
   laser's spot size and line spacing, and whether the material burns light
   (powder coat, slate) or dark (wood, leather).
2. **Geometry that knows the object.** It handles flat stock, straight
   cylinders and tapered tumblers, on the rollers or in the chuck.
3. **A preview of the burn** before any material is used.
4. **A logbook of what worked,** so every job after the first on a material
   starts from your own proven settings.

## Who it's for

- **Owners of an xTool diode laser,** the S1 in particular, who engrave
  photos, logos and names and want them to come out right the first time.
- **Makers who personalize tumblers, boards and gifts,** where batch names,
  tapered cups and repeatable results matter, and a ruined blank costs money.
- **Anyone tired of the guess-and-burn loop** who would rather see the
  result on screen first.

It is built and tested for an xTool S1 (20 W blue diode, 2 W infrared
module, RA2 Pro rotary). The machine profile is data you can edit, so other
xTool machines may work, but only the S1 is tested.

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

## A walk through a job

<!-- Screenshots: taken from the real app by the "Screenshots" workflow
     (.github/workflows/screenshots.yml), on Emberline's own generated
     sample pictures. -->

**1. Open a picture and set the job up.** Choose a photo, a drawing, a logo
or a name, then the material and the object. Here, a portrait on wood.

<p align="center"><img alt="The Adjust step of a photo job: a portrait, ready to adjust for wood." src="docs/assets/screenshots/job-adjust.png" width="88%"></p>

**2. Pick out the subject.** Emberline guesses the subject on its own. Draw a
box round it to help, and brush in anything it missed. The background is
shaded and won't be engraved.

<p align="center"><img alt="Subject isolation: the portrait's subject found in a box drawn round it, with the background shaded." src="docs/assets/screenshots/job-subject-box.png" width="88%"></p>

**3. Preview the burn.** See how it will actually look on the material, at
the laser's real spot size. Compare two dithering methods side by side.

<p align="center"><img alt="The Preview step, with two dither methods side by side." src="docs/assets/screenshots/job-compare.png" width="88%"></p>

**4. Export.** Emberline writes the files for xTool Studio (an SVG for
vectors, a PNG for photos) and a job sheet with the size, placement and
settings to use.

**Calibrate once per material.** Burn a calibration card at the settings
Studio's material test found, photograph it, and Emberline reads it back. It
finds the card in the photo even at an angle, and records the result in your
logbook.

<p align="center"><img alt="The calibration card for wood." src="docs/assets/screenshots/calibration.png" width="88%"></p>

**Your machine, your way.** Every machine figure lives in an editable
profile, and the app comes in two themes, each light and dark: Ember is the
default, Aurora the other. Here are the Settings in Ember dark and Aurora
light.

<p align="center">
  <img alt="Settings, with the S1's machine profile, in the Ember theme, dark." src="docs/assets/screenshots/shell-ember-dark.png" width="44%">
  <img alt="Settings, with the S1's machine profile, in the Aurora theme, light." src="docs/assets/screenshots/shell-aurora-light.png" width="44%">
</p>

<sub>The pictures in these screenshots are Emberline's own generated test
images: no real photos are kept in the repository.</sub>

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

## FAQ

<details>
<summary><b>Does Emberline replace xTool Studio?</b></summary>

No. Studio still connects to the laser, holds the settings and runs the job.
Emberline prepares the artwork so the files you open in Studio are right
first time: the right size, the right way round, the right tones for the
material, with no overlaps that Studio would turn into holes.
</details>

<details>
<summary><b>Does it tell me what power and speed to use?</b></summary>

Not by guessing. Emberline never invents a power or speed, because a wrong
one wastes material or starts a fire. Find your settings with Studio's own
Material Test Array, then burn Emberline's calibration card at them. From
then on, your logbook holds what worked on each material, and new jobs start
from it.
</details>

<details>
<summary><b>Which lasers does it work with?</b></summary>

It is built and tested for the xTool S1, with the 20 W blue diode, the 2 W
infrared module and the RA2 Pro rotary. Every machine figure (working area,
spot size, rotary ranges) is in an editable profile, so other xTool machines
may work, but only the S1 has been tested.
</details>

<details>
<summary><b>What files can it open, and what does it make?</b></summary>

It opens PNG, JPEG and iPhone photos (HEIC), and you can drop them on the
window. It makes an SVG for vector work, a PNG sized exactly to the laser's
line spacing for photos, and a PDF job sheet. Ready-made Studio project files
(`.xcs`) are planned.
</details>

<details>
<summary><b>Will it work on tumblers?</b></summary>

Yes. Enter the cup's diameters and height, and Emberline corrects the design
for a straight or tapered tumbler, on the rollers or in the chuck. It reports
the wrap, the tilt and the focus error, and checks the cup fits under the
laser.
</details>

<details>
<summary><b>Does it upload my photos?</b></summary>

No. Emberline makes no network calls at all: no accounts, no analytics, no
updates checked online. Everything happens on your computer, and five tested
guards keep it that way.
</details>

<details>
<summary><b>Is there AI in it?</b></summary>

No learned models. Tracing, dithering, the tumbler geometry, the burn preview
and subject isolation are classical algorithms, each written for Emberline
from its published paper and named in
[`docs/decisions.md`](docs/decisions.md). The code was written with Claude
Code, under the rules in [`CLAUDE.md`](CLAUDE.md).
</details>

<details>
<summary><b>Can I use my own fonts?</b></summary>

Yes. Emberline bundles seven open-licensed fonts, which give the same result
on any computer, and also offers the fonts installed on yours. A job that
uses an installed font says so plainly if you open it on a computer without
that font.
</details>

<details>
<summary><b>Is there a Mac version, or a web version?</b></summary>

A Mac version is planned. A web version was researched: the engine runs in
a browser unchanged and gives identical results, but the app around it would
need real work ([`docs/web-spike.md`](docs/web-spike.md)). It is on hold
until after the first real-world testing.
</details>

<details>
<summary><b>Is it free? Can I use the code?</b></summary>

You can download and use the app. The code is public to read, but all rights
are reserved: there is no open-source licence yet.
</details>

<details>
<summary><b>Is it safe to laser anything?</b></summary>

No, and Emberline says so. Some materials, PVC and vinyl above all, give off
toxic gas when lasered. Emberline warns wherever a material on its
do-not-laser list is named, with the sources behind each entry
([`docs/do-not-laser.md`](docs/do-not-laser.md)). It warns; it does not
check your material for you.
</details>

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
